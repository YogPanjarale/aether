//! Constant evaluation (SPEC.md 3.2).
//!
//! A constant expression is made of literals, other constants, arithmetic,
//! comparison and boolean operators, `as` between numeric types, and the
//! packet constants `WIRE_SIZE` and `DATA_SIZE`. This module evaluates every
//! one in a program: `const` items, `comptime assert`, constants inside
//! types, enum discriminants, task headers and attribute values.
//!
//! Integer literals take the type their context expects (SPEC 5.1), and an
//! operation's operands must have the same type, so a constant's value comes
//! with its type.

use std::collections::HashMap;

use aether_diag::Diagnostic;
use aether_resolve::{DefId, DefKind, FileId, Program, Res, Resolution};
use aether_syntax::ast::{Attribute, BinOp, Expr, ExprKind, ItemKind, Release, SystemMember, TypeKind, UnOp};
use aether_syntax::units::QuantityKind;
use aether_syntax::{Number, Span};

use crate::lower::{ItemSig, Types, scalar};
use crate::ty::{Const, FloatTy, IntTy, Ty};

/// A constant's value. Quantities are in their base unit (SPEC 2.4):
/// seconds, volts, bytes, and so on.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Int(i128),
    Float(f64),
    Bool(bool),
    Char(char),
    Str(String),
    Quantity(f64, QuantityKind),
}

impl Value {
    /// A `Duration` in whole nanoseconds, rounded (SPEC 5.3).
    pub fn as_ns(&self) -> Option<i64> {
        match *self {
            Value::Quantity(s, QuantityKind::Duration) => Some((s * 1e9).round() as i64),
            _ => None,
        }
    }

    pub fn display(&self) -> String {
        match *self {
            Value::Int(v) => v.to_string(),
            Value::Float(f) => trim(f),
            Value::Bool(b) => b.to_string(),
            Value::Char(c) => format!("{c:?}"),
            Value::Str(ref s) => format!("{s:?}"),
            Value::Quantity(v, QuantityKind::Duration) => duration(v),
            Value::Quantity(v, k) => format!("{} {}", trim(v), base_symbol(k)),
        }
    }
}

/// Up to 3 decimals, trailing zeros trimmed (SPEC 9.4).
fn trim(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

/// The largest of ns, us, ms and s that gives at least 1 (SPEC 9.4).
pub fn duration(seconds: f64) -> String {
    if seconds == 0.0 {
        return "0".into();
    }
    let a = seconds.abs();
    let (v, unit) = if a >= 1.0 {
        (seconds, "s")
    } else if a >= 1e-3 {
        (seconds * 1e3, "ms")
    } else if a >= 1e-6 {
        (seconds * 1e6, "us")
    } else {
        (seconds * 1e9, "ns")
    };
    format!("{} {unit}", trim(v))
}

fn base_symbol(k: QuantityKind) -> &'static str {
    match k {
        QuantityKind::Duration => "s",
        QuantityKind::Hertz => "Hz",
        QuantityKind::Volt => "V",
        QuantityKind::Ampere => "A",
        QuantityKind::Watt => "W",
        QuantityKind::Celsius => "°C",
        QuantityKind::TempDelta => "K",
        QuantityKind::Meter => "m",
        QuantityKind::MeterPerSecond => "m/s",
        QuantityKind::Radian => "rad",
        QuantityKind::Bytes => "B",
    }
}

/// A task's header constants (SPEC 7.1), in nanoseconds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TaskConsts {
    pub period_ns: Option<i64>,
    pub min_interval_ns: Option<i64>,
    pub deadline_ns: Option<i64>,
    pub priority: Option<u8>,
    pub wcet_ns: Option<i64>,
}

/// A system's `@budget`, in bytes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Budget {
    pub stack: Option<u64>,
    pub pool: Option<u64>,
    pub static_: Option<u64>,
}

/// Every constant value in a program.
#[derive(Default)]
pub struct Values {
    pub consts: HashMap<DefId, (Value, Ty)>,
    /// Each enum's discriminants, in variant order.
    pub discriminants: HashMap<DefId, Vec<i128>>,
    /// Enums with `@repr(T)`.
    pub reprs: HashMap<DefId, IntTy>,
    /// Tasks, by file and the start of the task's name.
    pub tasks: HashMap<(FileId, u32), TaskConsts>,
    pub budgets: HashMap<DefId, Budget>,
    /// Packets with `@ccsds(apid = ...)`.
    pub apids: HashMap<DefId, u16>,
    /// Each packet's `DATA_SIZE` and `WIRE_SIZE`, when they can be computed.
    pub packet_sizes: HashMap<DefId, (u64, u64)>,
}

/// The full range of an integer type.
pub fn int_range(t: IntTy) -> (i128, i128) {
    match t {
        IntTy::I8 => (i8::MIN.into(), i8::MAX.into()),
        IntTy::I16 => (i16::MIN.into(), i16::MAX.into()),
        IntTy::I32 => (i32::MIN.into(), i32::MAX.into()),
        IntTy::I64 => (i64::MIN.into(), i64::MAX.into()),
        IntTy::U8 => (0, u8::MAX.into()),
        IntTy::U16 => (0, u16::MAX.into()),
        IntTy::U32 => (0, u32::MAX.into()),
        IntTy::U64 | IntTy::Size => (0, u64::MAX.into()),
    }
}

fn base_int(t: &Ty) -> Option<IntTy> {
    match t {
        Ty::Int(i) => Some(*i),
        Ty::Range { base, .. } => Some(*base),
        _ => None,
    }
}

/// Is `e` built only from number literals? Such an expression takes its
/// type from the other operand.
fn literal_like(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Number(_) => true,
        ExprKind::Paren(x) | ExprKind::Unary { expr: x, .. } => literal_like(x),
        ExprKind::Binary { lhs, rhs, .. } => literal_like(lhs) && literal_like(rhs),
        _ => false,
    }
}

/// Evaluates every constant in the program, fills in [`Types::consts`] and
/// replaces the constants inside types with their values.
pub fn evaluate(program: &Program, res: &Resolution, types: &mut Types) -> Vec<Diagnostic> {
    let mut ev = Eval {
        program,
        res,
        types,
        diags: Vec::new(),
        consts: HashMap::new(),
        pending: HashMap::new(),
        values: Values::default(),
    };
    ev.run();
    let Eval {
        mut diags,
        consts,
        pending,
        mut values,
        ..
    } = ev;
    for (id, state) in consts {
        if let ConstState::Done(Some(v)) = state {
            values.consts.insert(id, v);
        }
    }
    // Put the values into the types.
    let pending: HashMap<_, _> = pending
        .into_iter()
        .filter_map(|(k, v)| v.map(|v| (k, v)))
        .collect();
    let mut sub = Subst {
        program,
        values: &pending,
        diags: &mut diags,
    };
    for sig in types.items.values_mut() {
        sub.sig(sig);
    }
    for t in types.locals.values_mut() {
        sub.ty(t);
    }
    for (id, (_, ty)) in &values.consts {
        if let Some(ItemSig::Const(slot @ None)) = types.items.get_mut(id) {
            *slot = Some(ty.clone());
        }
    }
    types.consts = values;
    diags
}

enum ConstState {
    InProgress,
    Done(Option<(Value, Ty)>),
}

struct Eval<'a> {
    program: &'a Program,
    res: &'a Resolution,
    types: &'a Types,
    diags: Vec<Diagnostic>,
    consts: HashMap<DefId, ConstState>,
    /// Constants inside types, by file and span; `None` after an error.
    pending: HashMap<(FileId, u32, u32), Option<i128>>,
    values: Values,
}

impl Eval<'_> {
    fn error(&mut self, file: FileId, span: Span, code: &'static str, message: String, label: &str) -> usize {
        let diag = Diagnostic::error(message).with_code(code);
        self.diags
            .push(self.program.file(file).source.primary(diag, span, label));
        self.diags.len() - 1
    }

    fn add(&mut self, index: usize, f: impl FnOnce(Diagnostic) -> Diagnostic) {
        let d = std::mem::replace(&mut self.diags[index], Diagnostic::error(""));
        self.diags[index] = f(d);
    }

    fn show(&self, t: &Ty) -> String {
        t.display(self.res)
    }

    fn run(&mut self) {
        let program = self.program;
        for i in 0..self.res.defs.len() {
            let id = DefId(i as u32);
            if self.res.def(id).kind == DefKind::Const {
                self.const_item(id, None);
            }
        }
        let mut keys: Vec<_> = self.types.pending.keys().copied().collect();
        keys.sort();
        for key in keys {
            self.pending_value(key);
        }
        for (f, file) in program.files.iter().enumerate() {
            let fid = FileId(f as u32);
            for item in &file.ast.items {
                let res = self.res;
                let def = |span| res.def_at(fid, span);
                match &item.kind {
                    ItemKind::ComptimeAssert(e) => self.comptime_assert(fid, e),
                    ItemKind::Enum { name, variants } => {
                        if let Some(id) = def(name.span) {
                            self.enumeration(fid, id, &item.attrs, variants);
                        }
                    }
                    ItemKind::System { name, members } => {
                        if let Some(id) = def(name.span) {
                            self.budget(fid, id, &item.attrs);
                        }
                        for m in members {
                            if let SystemMember::Task(task) = m {
                                self.task(fid, task);
                            }
                        }
                    }
                    ItemKind::Packet { name, .. } => {
                        if let Some(id) = def(name.span) {
                            self.ccsds(fid, id, &item.attrs);
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    // ---- items -------------------------------------------------------------

    /// A `const` item's value. `used_at` is where it's referred to, for
    /// reporting a cycle.
    fn const_item(&mut self, id: DefId, used_at: Option<(FileId, Span)>) -> Option<(Value, Ty)> {
        match self.consts.get(&id) {
            Some(ConstState::Done(v)) => return v.clone(),
            Some(ConstState::InProgress) => {
                if let Some((file, span)) = used_at {
                    let name = self.res.def(id).name.clone();
                    self.error(
                        file,
                        span,
                        "E0116",
                        format!("the constant `{name}` refers to itself"),
                        "used inside its own definition",
                    );
                }
                self.consts.insert(id, ConstState::Done(None));
                return None;
            }
            None => {}
        }
        let path = self.res.def(id).item?;
        let ItemKind::Const { value, .. } = &self.program.file(path.file).ast.items[path.index].kind else {
            return None;
        };
        let declared = match self.types.items.get(&id) {
            Some(ItemSig::Const(t)) => t.clone(),
            _ => None,
        };
        self.consts.insert(id, ConstState::InProgress);
        let result = self
            .eval(path.file, value, declared.as_ref())
            .and_then(|v| match &declared {
                Some(t) => self.coerce(path.file, value.span, v, t),
                None => Some(v),
            });
        // A cycle found inside already stored `None`; keep it.
        if let Some(ConstState::InProgress) = self.consts.get(&id) {
            self.consts.insert(id, ConstState::Done(result.clone()));
        }
        match self.consts.get(&id) {
            Some(ConstState::Done(v)) => v.clone(),
            _ => None,
        }
    }

    /// A constant inside a type: evaluated once, as the type it must have.
    fn pending_value(&mut self, key: (FileId, u32, u32)) -> Option<i128> {
        if let Some(v) = self.pending.get(&key) {
            return *v;
        }
        self.pending.insert(key, None);
        let (expr, ty) = self.types.pending.get(&key)?;
        let v = self
            .eval(key.0, expr, Some(ty))
            .and_then(|v| self.coerce(key.0, expr.span, v, ty))
            .and_then(|(v, _)| match v {
                Value::Int(i) => Some(i),
                _ => None,
            });
        self.pending.insert(key, v);
        v
    }

    fn bound(&mut self, c: &Const) -> Option<i128> {
        match c {
            Const::Value(v) => Some(*v),
            Const::Expr { file, span, .. } => self.pending_value((*file, span.lo, span.hi)),
        }
    }

    fn comptime_assert(&mut self, file: FileId, e: &Expr) {
        let Some((v, t)) = self.eval(file, e, Some(&Ty::Bool)) else {
            return;
        };
        match v {
            Value::Bool(true) => {}
            Value::Bool(false) => {
                let i = self.error(
                    file,
                    e.span,
                    "E0130",
                    "`comptime assert` failed".into(),
                    "this is false",
                );
                // Show the two sides of a failed comparison.
                if let ExprKind::Binary { op, lhs, rhs } = &e.kind
                    && op.is_comparison()
                {
                    let before = self.diags.len();
                    let l = self.eval(file, lhs, None);
                    let r = self.eval(file, rhs, l.as_ref().map(|x| &x.1));
                    self.diags.truncate(before);
                    if let (Some((l, _)), Some((r, _))) = (l, r) {
                        self.add(i, |d| {
                            d.note(format!(
                                "it compares {} {} {}",
                                l.display(),
                                op.as_str(),
                                r.display()
                            ))
                        });
                    }
                }
            }
            _ => {
                let shown = self.show(&t);
                self.error(
                    file,
                    e.span,
                    "E0201",
                    format!("`comptime assert` needs a `Bool`, found `{shown}`"),
                    "not a condition",
                );
            }
        }
    }

    fn enumeration(
        &mut self,
        file: FileId,
        id: DefId,
        attrs: &[Attribute],
        variants: &[aether_syntax::ast::VariantDef],
    ) {
        let mut repr = None;
        if let Some(attr) = attrs.iter().find(|a| a.name.name == "repr") {
            let name = attr.args.first().and_then(|a| match &a.value.kind {
                ExprKind::Name(n) => Some(n),
                _ => None,
            });
            match name.and_then(|n| scalar(&n.name)) {
                Some(Ty::Int(t)) => repr = Some(t),
                _ => {
                    self.error(
                        file,
                        attr.span,
                        "E0201",
                        "`@repr` needs an integer type, such as `@repr(UInt8)`".into(),
                        "not an integer type",
                    );
                }
            }
            if repr.is_some()
                && let Some(v) = variants.iter().find(|v| !v.payload.is_empty())
            {
                self.error(
                    file,
                    v.name.span,
                    "E0190",
                    "`@repr` on an enum with payloads is not supported yet".into(),
                    "this variant has a payload",
                );
                repr = None;
            }
        }
        let ty = Ty::Int(repr.unwrap_or(IntTy::I32));
        let mut next: i128 = 0;
        let mut values = Vec::new();
        for v in variants {
            let value = match &v.value {
                Some(e) => match self
                    .eval(file, e, Some(&ty))
                    .and_then(|x| self.coerce(file, e.span, x, &ty))
                {
                    Some((Value::Int(i), _)) => i,
                    _ => next,
                },
                None => {
                    let (_, max) = int_range(repr.unwrap_or(IntTy::I32));
                    if next > max {
                        let i = self.error(
                            file,
                            v.name.span,
                            "E0102",
                            format!(
                                "the discriminant of `{}` is {next}, which doesn't fit `{}`",
                                v.name.name,
                                ty.display(self.res)
                            ),
                            "counted up from the previous variant",
                        );
                        self.add(i, |d| {
                            d.help("give it an explicit value, or use a wider `@repr` type")
                        });
                    }
                    next
                }
            };
            values.push(value);
            next = value + 1;
        }
        if let Some(r) = repr {
            self.values.reprs.insert(id, r);
        }
        self.values.discriminants.insert(id, values);
    }

    fn duration(&mut self, file: FileId, e: &Expr) -> Option<i64> {
        let t = Ty::Quantity(QuantityKind::Duration);
        let v = self.eval(file, e, Some(&t))?;
        let (v, _) = self.coerce(file, e.span, v, &t)?;
        v.as_ns()
    }

    fn task(&mut self, file: FileId, task: &aether_syntax::ast::TaskDecl) {
        let mut c = TaskConsts::default();
        match &task.release {
            Release::Every(e) => c.period_ns = self.duration(file, e),
            Release::On { min_interval, .. } => c.min_interval_ns = self.duration(file, min_interval),
        }
        if let Some(d) = &task.deadline {
            c.deadline_ns = self.duration(file, d);
        }
        if let Some(p) = &task.priority {
            let t = Ty::Int(IntTy::U8);
            if let Some((Value::Int(v), _)) = self
                .eval(file, p, Some(&t))
                .and_then(|v| self.coerce(file, p.span, v, &t))
            {
                c.priority = u8::try_from(v).ok();
            }
        }
        if let Some(a) = task.attrs.iter().find(|a| a.name.name == "wcet")
            && let Some(arg) = a.args.first()
        {
            c.wcet_ns = self.duration(file, &arg.value);
        }
        self.values.tasks.insert((file, task.name.span.lo), c);
    }

    fn budget(&mut self, file: FileId, id: DefId, attrs: &[Attribute]) {
        let Some(a) = attrs.iter().find(|a| a.name.name == "budget") else {
            return;
        };
        let t = Ty::Quantity(QuantityKind::Bytes);
        let mut b = Budget::default();
        for arg in &a.args {
            let Some(name) = &arg.name else { continue };
            let bytes = self
                .eval(file, &arg.value, Some(&t))
                .and_then(|v| self.coerce(file, arg.value.span, v, &t))
                .and_then(|(v, _)| match v {
                    Value::Quantity(b, _) if b >= 0.0 => Some(b.round() as u64),
                    _ => None,
                });
            match name.name.as_str() {
                "stack" => b.stack = bytes,
                "pool" => b.pool = bytes,
                "static" => b.static_ = bytes,
                _ => {}
            }
        }
        self.values.budgets.insert(id, b);
    }

    fn ccsds(&mut self, file: FileId, id: DefId, attrs: &[Attribute]) {
        if let Some(sizes) = self.packet_size(id) {
            self.values.packet_sizes.insert(id, sizes);
        }
        let Some(a) = attrs.iter().find(|a| a.name.name == "ccsds") else {
            return;
        };
        let Some(arg) = a
            .args
            .iter()
            .find(|x| x.name.as_ref().is_some_and(|n| n.name == "apid"))
        else {
            return;
        };
        let t = Ty::Int(IntTy::U16);
        if let Some((Value::Int(v), _)) = self
            .eval(file, &arg.value, Some(&t))
            .and_then(|v| self.coerce(file, arg.value.span, v, &t))
        {
            if v > 0x7FF {
                let i = self.error(
                    file,
                    arg.value.span,
                    "E0102",
                    format!("APID {v:#x} doesn't fit in 11 bits"),
                    "too large",
                );
                self.add(i, |d| d.note("CCSDS APIDs go from 0 to 0x7ff (2047)"));
            } else {
                self.values.apids.insert(id, v as u16);
            }
        }
    }

    /// `DATA_SIZE` and `WIRE_SIZE` of a packet (SPEC 3.10): the fields'
    /// wire types, plus 6 bytes of header and 2 of CRC.
    fn packet_size(&self, id: DefId) -> Option<(u64, u64)> {
        let Some(ItemSig::Packet(fields)) = self.types.items.get(&id) else {
            return None;
        };
        let mut data = 0u64;
        for f in fields {
            let t = f.wire.as_ref().unwrap_or(&f.ty);
            data += u64::from(base_int(t)?.bytes());
        }
        Some((data, 6 + data + 2))
    }

    // ---- expressions -------------------------------------------------------

    fn not_constant(&mut self, file: FileId, span: Span) -> Option<(Value, Ty)> {
        let i = self.error(
            file,
            span,
            "E0131",
            "this is not a constant expression".into(),
            "not allowed in a constant",
        );
        self.add(i, |d| {
            d.note("constants can use literals, other constants, arithmetic, comparisons, `and`, `or`, `not`, numeric `as`, and a packet's `WIRE_SIZE` and `DATA_SIZE`")
        });
        None
    }

    /// The definition an expression names: `X`, or `module.X`.
    fn def_of(&self, file: FileId, e: &Expr) -> Option<DefId> {
        let span = match &e.kind {
            ExprKind::Name(id) => id.span,
            ExprKind::Field { name, .. } => name.span,
            ExprKind::Paren(x) => return self.def_of(file, x),
            _ => return None,
        };
        match self.res.get(file, span) {
            Some(Res::Def(d)) => Some(d),
            _ => None,
        }
    }

    /// Checks a value against the type it must have.
    fn coerce(&mut self, file: FileId, span: Span, (v, vt): (Value, Ty), target: &Ty) -> Option<(Value, Ty)> {
        if vt.is_error() || target.is_error() {
            return None;
        }
        // A plain number where a quantity belongs is missing its unit.
        let unit_hint = match (target, &v) {
            (Ty::Quantity(k), Value::Int(_) | Value::Float(_)) => {
                Some(format!("{} {}", v.display(), base_symbol(*k)))
            }
            _ => None,
        };
        let mismatch = |this: &mut Self| {
            let (want, found) = (this.show(target), this.show(&vt));
            let i = this.error(
                file,
                span,
                "E0201",
                format!("expected `{want}`, found `{found}`"),
                &format!("this is `{found}`"),
            );
            if let Some(example) = &unit_hint {
                this.add(i, |d| d.help(format!("write the unit, as in `{example}`")));
            }
            None
        };
        match (target, &v) {
            (Ty::Int(t), &Value::Int(i)) => {
                if base_int(&vt) != Some(*t) {
                    return mismatch(self);
                }
                let (lo, hi) = int_range(*t);
                if i < lo || i > hi {
                    self.error(
                        file,
                        span,
                        "E0102",
                        format!("{i} doesn't fit `{}`", t.name()),
                        &format!("`{}` holds {lo} to {hi}", t.name()),
                    );
                    return None;
                }
                Some((v, target.clone()))
            }
            (
                Ty::Range {
                    base,
                    lo,
                    hi,
                    inclusive,
                },
                &Value::Int(i),
            ) => {
                if base_int(&vt) != Some(*base) {
                    return mismatch(self);
                }
                let (Some(l), Some(h)) = (self.bound(lo), self.bound(hi)) else {
                    return None;
                };
                let inside = i >= l && if *inclusive { i <= h } else { i < h };
                if !inside {
                    let shown = self.show(target);
                    let last = if *inclusive { h } else { h - 1 };
                    self.error(
                        file,
                        span,
                        "E0802",
                        format!("{i} is outside `{shown}`"),
                        &format!("must be from {l} to {last}"),
                    );
                    return None;
                }
                Some((v, target.clone()))
            }
            (Ty::Float(_), Value::Float(_))
            | (Ty::Bool, Value::Bool(_))
            | (Ty::Char, Value::Char(_))
            | (Ty::Str, Value::Str(_))
                if *target == vt =>
            {
                Some((v, vt))
            }
            (Ty::Quantity(k), Value::Quantity(_, vk)) if k == vk => Some((v, vt)),
            (
                Ty::Int(_)
                | Ty::Range { .. }
                | Ty::Float(_)
                | Ty::Bool
                | Ty::Char
                | Ty::Str
                | Ty::Quantity(_),
                _,
            ) => mismatch(self),
            _ => {
                let shown = self.show(target);
                self.error(
                    file,
                    span,
                    "E0131",
                    format!("constants of type `{shown}` are not supported"),
                    "not a number, quantity, Boolean, character or string",
                );
                None
            }
        }
    }

    /// Evaluates a constant expression. `expected` is the type the context
    /// wants, which number literals take.
    fn eval(&mut self, file: FileId, e: &Expr, expected: Option<&Ty>) -> Option<(Value, Ty)> {
        match &e.kind {
            ExprKind::Number(n) => {
                let want = expected.map(|t| match t {
                    Ty::Range { base, .. } => Ty::Int(*base),
                    t => t.clone(),
                });
                Some(match (*n, want) {
                    (Number::Int(v), Some(Ty::Int(t))) => (Value::Int(v.into()), Ty::Int(t)),
                    (Number::Int(v), Some(Ty::Float(f))) => (Value::Float(v as f64), Ty::Float(f)),
                    (Number::Int(v), Some(Ty::Quantity(_))) => {
                        (Value::Float(v as f64), Ty::Float(FloatTy::F32))
                    }
                    (Number::Int(v), _) => (Value::Int(v.into()), Ty::Int(IntTy::I32)),
                    (Number::Float(f), Some(Ty::Float(ft))) => (Value::Float(f), Ty::Float(ft)),
                    (Number::Float(f), _) => (Value::Float(f), Ty::Float(FloatTy::F32)),
                })
            }
            ExprKind::Quantity(n, unit) => {
                let v = match n {
                    Number::Int(i) => *i as f64,
                    Number::Float(f) => *f,
                };
                Some((
                    Value::Quantity(v * unit.scale, unit.kind),
                    Ty::Quantity(unit.kind),
                ))
            }
            ExprKind::Bool(b) => Some((Value::Bool(*b), Ty::Bool)),
            ExprKind::Char(c) => Some((Value::Char(*c), Ty::Char)),
            ExprKind::Str(s) => Some((Value::Str(s.clone()), Ty::Str)),
            ExprKind::Paren(x) => self.eval(file, x, expected),
            ExprKind::Name(id) => match self.res.get(file, id.span) {
                Some(Res::Def(d)) if self.res.def(d).kind == DefKind::Const => {
                    self.const_item(d, Some((file, id.span)))
                }
                Some(Res::Error) | None => None,
                _ => self.not_constant(file, e.span),
            },
            ExprKind::Field { base, name } if matches!(name.name.as_str(), "WIRE_SIZE" | "DATA_SIZE") => {
                let def = self
                    .def_of(file, base)
                    .filter(|d| self.res.def(*d).kind == DefKind::Packet);
                let Some(d) = def else {
                    return self.not_constant(file, e.span);
                };
                match self.packet_size(d) {
                    Some((data, wire)) => {
                        let v = if name.name == "WIRE_SIZE" { wire } else { data };
                        Some((Value::Int(v.into()), Ty::Int(IntTy::Size)))
                    }
                    None => {
                        let i = self.error(
                            file,
                            e.span,
                            "E0131",
                            format!("the size of `{}` isn't known", self.res.def(d).name),
                            "needs every field's wire size",
                        );
                        self.add(i, |d| {
                            d.note("every packet field needs an integer wire type (SPEC 3.10)")
                        });
                        None
                    }
                }
            }
            ExprKind::Unary { op, expr } => {
                let (v, t) = self.eval(file, expr, expected)?;
                let r = match (op, v) {
                    (UnOp::Neg, Value::Int(i)) => Value::Int(-i),
                    (UnOp::Neg, Value::Float(f)) => Value::Float(-f),
                    (UnOp::Neg, Value::Quantity(q, k)) => Value::Quantity(-q, k),
                    (UnOp::Not, Value::Bool(b)) => Value::Bool(!b),
                    (UnOp::BitNot, Value::Int(i)) => {
                        let base = base_int(&t)?;
                        if base.signed() {
                            Value::Int(-i - 1)
                        } else {
                            Value::Int(int_range(base).1 - i)
                        }
                    }
                    (UnOp::Deref, _) => return self.not_constant(file, e.span),
                    _ => {
                        let shown = self.show(&t);
                        self.error(
                            file,
                            e.span,
                            "E0201",
                            format!("`{}` can't be applied to `{shown}`", op.as_str()),
                            &format!("this is `{shown}`"),
                        );
                        return None;
                    }
                };
                let t = match t {
                    Ty::Range { base, .. } => Ty::Int(base),
                    t => t,
                };
                self.fits(file, e.span, r, t)
            }
            ExprKind::Binary { op, lhs, rhs } => self.binary(file, e.span, *op, lhs, rhs, expected),
            ExprKind::Cast { expr, ty } => self.cast(file, e.span, expr, ty),
            ExprKind::Error => None,
            _ => self.not_constant(file, e.span),
        }
    }

    /// Checks that an integer result fits its type.
    fn fits(&mut self, file: FileId, span: Span, v: Value, t: Ty) -> Option<(Value, Ty)> {
        if let (&Value::Int(i), Some(base)) = (&v, base_int(&t)) {
            let (lo, hi) = int_range(base);
            if i < lo || i > hi {
                self.error(
                    file,
                    span,
                    "E0102",
                    format!("this constant is {i}, which doesn't fit `{}`", base.name()),
                    &format!("`{}` holds {lo} to {hi}", base.name()),
                );
                return None;
            }
        }
        Some((v, t))
    }

    fn binary(
        &mut self,
        file: FileId,
        span: Span,
        op: BinOp,
        lhs: &Expr,
        rhs: &Expr,
        expected: Option<&Ty>,
    ) -> Option<(Value, Ty)> {
        if matches!(op, BinOp::And | BinOp::Or) {
            let l = self
                .eval(file, lhs, Some(&Ty::Bool))
                .and_then(|v| self.coerce(file, lhs.span, v, &Ty::Bool));
            let r = self
                .eval(file, rhs, Some(&Ty::Bool))
                .and_then(|v| self.coerce(file, rhs.span, v, &Ty::Bool));
            let (Some((Value::Bool(a), _)), Some((Value::Bool(b), _))) = (l, r) else {
                return None;
            };
            return Some((
                Value::Bool(if op == BinOp::And { a && b } else { a || b }),
                Ty::Bool,
            ));
        }
        let operand_expected = if op.is_comparison() { None } else { expected };
        let ((a, ta), (b, tb)) = if operand_expected.is_none() && literal_like(lhs) && !literal_like(rhs) {
            let r = self.eval(file, rhs, None)?;
            let l = self.eval(file, lhs, Some(&r.1))?;
            (l, r)
        } else {
            let l = self.eval(file, lhs, operand_expected)?;
            let r = self.eval(file, rhs, Some(&l.1))?;
            (l, r)
        };
        let mismatch = |this: &mut Self| {
            let (l, r) = (this.show(&ta), this.show(&tb));
            let i = this.error(
                file,
                span,
                "E0201",
                format!(
                    "`{}` needs operands of the same type, found `{l}` and `{r}`",
                    op.as_str()
                ),
                "mismatched types",
            );
            this.add(i, |d| {
                d.note("there are no implicit conversions; convert one side with `as`")
            });
            None
        };

        if op.is_comparison() {
            let ok = match (&a, &b) {
                (Value::Int(_), Value::Int(_)) => base_int(&ta) == base_int(&tb),
                (Value::Float(_), Value::Float(_)) => ta == tb,
                (Value::Quantity(_, k1), Value::Quantity(_, k2)) => k1 == k2,
                (Value::Char(_), Value::Char(_)) => true,
                (Value::Bool(_), Value::Bool(_)) | (Value::Str(_), Value::Str(_)) => {
                    matches!(op, BinOp::Eq | BinOp::Ne)
                }
                _ => false,
            };
            if !ok {
                return mismatch(self);
            }
            let ord = match (&a, &b) {
                (Value::Int(x), Value::Int(y)) => x.partial_cmp(y),
                (Value::Float(x), Value::Float(y)) | (Value::Quantity(x, _), Value::Quantity(y, _)) => {
                    x.partial_cmp(y)
                }
                (Value::Bool(x), Value::Bool(y)) => x.partial_cmp(y),
                (Value::Char(x), Value::Char(y)) => x.partial_cmp(y),
                (Value::Str(x), Value::Str(y)) => x.partial_cmp(y),
                _ => None,
            }?;
            use std::cmp::Ordering::*;
            let r = match op {
                BinOp::Eq => ord == Equal,
                BinOp::Ne => ord != Equal,
                BinOp::Lt => ord == Less,
                BinOp::Le => ord != Greater,
                BinOp::Gt => ord == Greater,
                _ => ord != Less,
            };
            return Some((Value::Bool(r), Ty::Bool));
        }

        match (&a, &b) {
            (&Value::Int(x), &Value::Int(y)) => {
                let (Some(bx), Some(by)) = (base_int(&ta), base_int(&tb)) else {
                    return None;
                };
                let shift = matches!(op, BinOp::Shl | BinOp::Shr);
                if bx != by && !shift {
                    return mismatch(self);
                }
                if matches!(op, BinOp::Div | BinOp::Rem) && y == 0 {
                    self.error(
                        file,
                        rhs.span,
                        "E0131",
                        "division by zero in a constant".into(),
                        "this is zero",
                    );
                    return None;
                }
                let r = match op {
                    BinOp::Add => x + y,
                    BinOp::Sub => x - y,
                    BinOp::Mul => x.checked_mul(y)?,
                    // Integer division truncates toward zero.
                    BinOp::Div => x / y,
                    BinOp::Rem => x % y,
                    BinOp::BitAnd => x & y,
                    BinOp::BitOr => x | y,
                    BinOp::BitXor => x ^ y,
                    BinOp::Shl | BinOp::Shr => {
                        let bits = i128::from(bx.bytes()) * 8;
                        if !(0..bits).contains(&y) {
                            self.error(
                                file,
                                rhs.span,
                                "E0102",
                                format!("shifting a `{}` by {y} bits", bx.name()),
                                &format!("must be from 0 to {}", bits - 1),
                            );
                            return None;
                        }
                        if op == BinOp::Shl { x << y } else { x >> y }
                    }
                    _ => unreachable!(),
                };
                self.fits(file, span, Value::Int(r), Ty::Int(bx))
            }
            (&Value::Float(x), &Value::Float(y)) => {
                if ta != tb {
                    return mismatch(self);
                }
                let r = match op {
                    BinOp::Add => x + y,
                    BinOp::Sub => x - y,
                    BinOp::Mul => x * y,
                    BinOp::Div => x / y,
                    BinOp::Rem => x % y,
                    _ => return mismatch(self),
                };
                Some((Value::Float(r), ta))
            }
            (Value::Quantity(..), _) | (_, Value::Quantity(..)) => {
                self.quantity(file, span, op, (a, ta), (b, tb))
            }
            _ => mismatch(self),
        }
    }

    /// Quantity arithmetic in constants (SPEC 5.3).
    fn quantity(
        &mut self,
        file: FileId,
        span: Span,
        op: BinOp,
        (a, ta): (Value, Ty),
        (b, tb): (Value, Ty),
    ) -> Option<(Value, Ty)> {
        use QuantityKind::{Celsius, TempDelta};
        let q = |v: f64, k: QuantityKind| Some((Value::Quantity(v, k), Ty::Quantity(k)));
        let (l, r) = (self.show(&ta), self.show(&tb));
        match (op, a, b) {
            (BinOp::Add, Value::Quantity(x, Celsius), Value::Quantity(_, Celsius)) => {
                let i = self.error(
                    file,
                    span,
                    "E0203",
                    "cannot add `Celsius` to `Celsius`".into(),
                    "absolute temperatures can't be added",
                );
                self.add(i, |d| {
                    d.note("subtract them to get a `TempDelta`, or add a `TempDelta` to one")
                });
                let _ = x;
                None
            }
            (BinOp::Sub, Value::Quantity(x, Celsius), Value::Quantity(y, Celsius)) => q(x - y, TempDelta),
            (BinOp::Add, Value::Quantity(x, Celsius), Value::Quantity(y, TempDelta))
            | (BinOp::Add, Value::Quantity(x, TempDelta), Value::Quantity(y, Celsius)) => q(x + y, Celsius),
            (BinOp::Sub, Value::Quantity(x, Celsius), Value::Quantity(y, TempDelta)) => q(x - y, Celsius),
            (BinOp::Add | BinOp::Sub, Value::Quantity(x, k1), Value::Quantity(y, k2)) if k1 == k2 => {
                q(if op == BinOp::Add { x + y } else { x - y }, k1)
            }
            (BinOp::Div, Value::Quantity(x, k1), Value::Quantity(y, k2)) if k1 == k2 && k1 != Celsius => {
                Some((Value::Float(x / y), Ty::Float(FloatTy::F32)))
            }
            (BinOp::Mul, Value::Quantity(x, k), Value::Float(y))
            | (BinOp::Mul, Value::Float(y), Value::Quantity(x, k))
                if k != Celsius =>
            {
                q(x * y, k)
            }
            (BinOp::Div, Value::Quantity(x, k), Value::Float(y)) if k != Celsius => q(x / y, k),
            (BinOp::Mul | BinOp::Div, Value::Quantity(_, k1), Value::Quantity(_, k2))
                if k1 != Celsius && k2 != Celsius =>
            {
                self.error(
                    file,
                    span,
                    "E0190",
                    format!("`{l} {} {r}` in a constant is not supported yet", op.as_str()),
                    "multiplying or dividing different quantities",
                );
                None
            }
            _ => {
                let i = self.error(
                    file,
                    span,
                    "E0203",
                    format!("`{l} {} {r}` has no meaning", op.as_str()),
                    "mismatched quantities",
                );
                if l == "Celsius" || r == "Celsius" {
                    self.add(i, |d| d.note("an absolute temperature can only be compared, subtracted, or moved by a `TempDelta`"));
                }
                None
            }
        }
    }

    fn cast(
        &mut self,
        file: FileId,
        span: Span,
        expr: &Expr,
        ty: &aether_syntax::ast::Type,
    ) -> Option<(Value, Ty)> {
        let target = match &ty.kind {
            TypeKind::Path { segments, args } if args.is_empty() => {
                match segments.last().and_then(|s| self.res.get(file, s.span)) {
                    Some(Res::Prelude(p)) => scalar(p.name),
                    _ => None,
                }
            }
            _ => None,
        };
        let Some(target) = target else {
            return self.not_constant(file, span);
        };
        let (v, t) = self.eval(file, expr, None)?;
        let (from, to) = (self.show(&t), self.show(&target));
        let lossy = |this: &mut Self, help: Option<&str>| {
            let i = this.error(
                file,
                span,
                "E0205",
                format!("`{from}` can't be converted to `{to}` with `as`"),
                "this conversion could lose the value",
            );
            if let Some(h) = help {
                let h = h.to_string();
                this.add(i, |d| d.help(h));
            }
            None
        };
        match (&v, &target) {
            // A constant's known interval is its value (SPEC 5.4), so any
            // value that fits converts.
            (&Value::Int(i), Ty::Int(to_t)) => {
                let (lo, hi) = int_range(*to_t);
                if i < lo || i > hi {
                    let msg = format!("{i} doesn't fit `{}`", to_t.name());
                    return lossy(self, Some(&msg));
                }
                Some((v, target))
            }
            (&Value::Int(i), Ty::Float(f)) => {
                let limit: i128 = if *f == FloatTy::F32 { 1 << 24 } else { 1 << 53 };
                if i.abs() > limit {
                    return lossy(self, None);
                }
                Some((Value::Float(i as f64), target))
            }
            (&Value::Float(x), Ty::Float(f)) => {
                if t == Ty::Float(FloatTy::F64) && *f == FloatTy::F32 {
                    return lossy(self, None);
                }
                Some((Value::Float(x), target))
            }
            (Value::Float(_), Ty::Int(_)) => {
                lossy(self, Some("round with `x.round()`, `x.floor()` or `x.ceil()`"))
            }
            _ => lossy(self, None),
        }
    }
}

/// Puts evaluated constants into types.
struct Subst<'a> {
    program: &'a Program,
    values: &'a HashMap<(FileId, u32, u32), i128>,
    diags: &'a mut Vec<Diagnostic>,
}

impl Subst<'_> {
    fn value(&self, c: &Const) -> Option<(i128, Option<(FileId, Span)>)> {
        match c {
            Const::Value(v) => Some((*v, None)),
            Const::Expr { file, span, .. } => self
                .values
                .get(&(*file, span.lo, span.hi))
                .map(|v| (*v, Some((*file, *span)))),
        }
    }

    fn set(&self, c: &mut Const) {
        if let Some((v, _)) = self.value(c) {
            *c = Const::Value(v);
        }
    }

    fn report(&mut self, at: Option<(FileId, Span)>, message: String, label: &str) {
        if let Some((file, span)) = at {
            let d = Diagnostic::error(message).with_code("E0102");
            self.diags
                .push(self.program.file(file).source.primary(d, span, label));
        }
    }

    fn capacity(&mut self, c: &mut Const) {
        if let Some((0, at)) = self.value(c) {
            self.report(at, "a capacity must be at least 1".into(), "this is 0");
        }
        self.set(c);
    }

    fn sig(&mut self, sig: &mut ItemSig) {
        match sig {
            ItemSig::Const(Some(t)) | ItemSig::Alias(t) => self.ty(t),
            ItemSig::Const(None) | ItemSig::System => {}
            ItemSig::Struct(fs) => fs.iter_mut().for_each(|f| self.ty(&mut f.ty)),
            ItemSig::Enum(vs) => vs
                .iter_mut()
                .flat_map(|v| v.payload.iter_mut())
                .for_each(|t| self.ty(t)),
            ItemSig::Fn(f) => {
                f.params.iter_mut().for_each(|(_, t)| self.ty(t));
                self.ty(&mut f.ret);
            }
            ItemSig::Packet(fs) => {
                for f in fs {
                    self.ty(&mut f.ty);
                    if let Some(w) = &mut f.wire {
                        self.ty(w);
                    }
                }
            }
            ItemSig::Device(rs) => {
                for r in rs {
                    self.ty(&mut r.ty);
                    r.fields.iter_mut().for_each(|(_, t)| self.ty(t));
                }
            }
            ItemSig::Board(ps) => ps.iter_mut().for_each(|(_, t)| self.ty(t)),
        }
    }

    fn ty(&mut self, t: &mut Ty) {
        match t {
            Ty::Array(e, n) => {
                self.ty(e);
                self.set(n);
            }
            Ty::Vec(e, n) | Ty::Ring(e, n) | Ty::Pool(e, n) => {
                self.ty(e);
                self.capacity(n);
            }
            Ty::Channel { elem, capacity, .. } => {
                self.ty(elem);
                self.capacity(capacity);
            }
            Ty::Range {
                lo, hi, inclusive, ..
            } => {
                if let (Some((l, at)), Some((h, _))) = (self.value(lo), self.value(hi))
                    && (l > h || (!*inclusive && l == h))
                {
                    let op = if *inclusive { "..=" } else { ".." };
                    self.report(
                        at,
                        format!("the range {l}{op}{h} is empty"),
                        "the low bound is above the high bound",
                    );
                }
                self.set(lo);
                self.set(hi);
            }
            Ty::Slice(e) | Ty::Option(e) | Ty::Full(e) | Ty::Owned(e) | Ty::Ref { inner: e, .. } => {
                self.ty(e)
            }
            Ty::Result(a, b) => {
                self.ty(a);
                self.ty(b);
            }
            Ty::Tuple(ts) => ts.iter_mut().for_each(|t| self.ty(t)),
            _ => {}
        }
    }
}
