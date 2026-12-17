//! Checks that AIR is well formed: every place fits its local's type, every
//! assignment and call has matching types (built-ins included, as `Builtin`
//! documents them), and the control flow is sound
//! (targets exist, cleanup blocks are reached only by unwinding and end
//! by resuming). A problem here is a bug in lowering, not in the program.

use crate::*;

/// Every problem found in a module; empty when it's well formed.
pub fn module(m: &Module) -> Vec<String> {
    let mut problems = Vec::new();
    for f in &m.functions {
        let mut v = Validator {
            m,
            f,
            problems: &mut problems,
            at: String::new(),
        };
        v.function();
    }
    for s in &m.systems {
        for t in &s.tasks {
            for id in [t.setup, t.init, t.body] {
                if id.0 as usize >= m.functions.len() {
                    problems.push(format!("task `{}` refers to a missing function", t.name));
                }
            }
        }
    }
    problems
}

struct Validator<'a> {
    m: &'a Module,
    f: &'a Function,
    problems: &'a mut Vec<String>,
    /// Where we are, for messages.
    at: String,
}

fn is_int(t: &Ty) -> bool {
    matches!(t, Ty::Int(_))
}

fn is_number(t: &Ty) -> bool {
    matches!(t, Ty::Int(_) | Ty::Float(_))
}

impl Validator<'_> {
    fn problem(&mut self, what: impl std::fmt::Display) {
        let msg = format!("`{}` {}: {what}", self.f.name, self.at);
        self.problems.push(msg);
    }

    fn show(&self, t: &Ty) -> String {
        crate::dump::ty(self.m, t)
    }

    fn function(&mut self) {
        let f = self.f;
        if matches!(f.kind, crate::FnKind::ExternJs | crate::FnKind::ExternRt) {
            if !f.blocks.is_empty() {
                self.problem("an `extern` function with blocks");
            }
            if f.kind == crate::FnKind::ExternJs
                && !self.m.js_imports.iter().any(|i| {
                    self.m
                        .functions
                        .get(i.function.0 as usize)
                        .is_some_and(|g| std::ptr::eq(g, f))
                })
            {
                self.problem("an `extern \"js\"` function that isn't imported");
            }
            return;
        }
        if f.blocks.is_empty() {
            self.problem("no blocks");
            return;
        }
        if f.locals.is_empty() || f.params as usize >= f.locals.len() {
            self.problem("too few locals for its parameters");
            return;
        }
        for (i, l) in f.locals.iter().enumerate().take(f.params as usize + 1).skip(1) {
            if !matches!(l.kind, crate::LocalKind::Named { .. }) {
                self.problem(format!("parameter `_{i}` isn't a named local"));
            }
        }
        for (i, b) in f.blocks.iter().enumerate() {
            self.at = format!("bb{i}");
            for s in &b.stmts {
                self.stmt(s);
            }
            self.terminator(&b.term, b.cleanup);
        }
    }

    fn local(&mut self, l: Local) -> Option<Ty> {
        match self.f.locals.get(l.0 as usize) {
            Some(d) => Some(d.ty.clone()),
            None => {
                self.problem(format_args!("no local _{}", l.0));
                None
            }
        }
    }

    fn place(&mut self, p: &Place) -> Option<Ty> {
        self.local(p.local)?;
        for proj in &p.proj {
            if let Proj::Index(i) = proj
                && self.local(*i)? != Ty::Int(IntTy::Size)
            {
                self.problem(format_args!("index _{} isn't usize", i.0));
            }
        }
        let t = self.m.try_place_ty(&self.f.locals, p);
        if t.is_none() {
            let shown = crate::dump::place(self.m, self.f, p);
            self.problem(format_args!("`{shown}` doesn't fit its local's type"));
        }
        t
    }

    fn operand(&mut self, o: &Operand) -> Option<Ty> {
        match o {
            Operand::Copy(p) | Operand::Move(p) => self.place(p),
            Operand::Const(c) => Some(match c {
                Const::Int(_, t) => Ty::Int(*t),
                Const::Float(_, t) => Ty::Float(*t),
                Const::Bool(_) => Ty::Bool,
                Const::Char(_) => Ty::Char,
                Const::Str(_) => Ty::Str,
                Const::Unit => Ty::unit(),
            }),
        }
    }

    /// `got` may go where `want` is expected; `!` goes anywhere.
    fn expect(&mut self, want: &Ty, got: &Ty, what: &str) {
        if want != got && *got != Ty::Never {
            let (w, g) = (self.show(want), self.show(got));
            self.problem(format_args!("{what}: expected `{w}`, found `{g}`"));
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        match s {
            Stmt::Assign(p, rv) => {
                let (Some(want), Some(got)) = (self.place(p), self.rvalue(rv)) else {
                    return;
                };
                let shown = crate::dump::place(self.m, self.f, p);
                self.expect(&want, &got, &format!("assignment to `{shown}`"));
            }
            Stmt::Drop { place, flag } => {
                self.place(place);
                if let Some(flag) = flag
                    && self.local(*flag) != Some(Ty::Bool)
                {
                    self.problem(format_args!("drop flag _{} isn't bool", flag.0));
                }
            }
        }
    }

    fn rvalue(&mut self, rv: &Rvalue) -> Option<Ty> {
        Some(match rv {
            Rvalue::Use(o) => self.operand(o)?,
            Rvalue::Closure { func, env } => {
                if let Some(e) = env
                    && !matches!(self.operand(e)?, Ty::Ref { .. })
                {
                    self.problem("a closure's environment that isn't a reference");
                }
                let g = self.m.functions.get(func.0 as usize)?;
                if g.params == 0 || !matches!(g.locals[1].ty, Ty::Ref { .. }) {
                    let name = g.name.clone();
                    self.problem(format_args!(
                        "`{name}` is used as a closure, but takes no environment"
                    ));
                    return None;
                }
                Ty::Fn {
                    params: (2..=g.params).map(|i| g.locals[i as usize].ty.clone()).collect(),
                    ret: Box::new(g.ret().clone()),
                }
            }
            Rvalue::Ref { mutable, place } => Ty::reference(*mutable, self.place(place)?),
            Rvalue::DynRef {
                mutable,
                place,
                vtable,
            } => {
                self.place(place)?;
                let Some(v) = self.m.vtables.get(vtable.0 as usize) else {
                    self.problem(format_args!("vtable {} doesn't exist", vtable.0));
                    return None;
                };
                let name = v.name.split(" for ").next().unwrap_or_default().to_string();
                Ty::reference(*mutable, Ty::Dyn(name))
            }
            Rvalue::DynSlot { value, vtable, size } => {
                self.operand(value)?;
                let Some(v) = self.m.vtables.get(vtable.0 as usize) else {
                    self.problem(format_args!("vtable {} doesn't exist", vtable.0));
                    return None;
                };
                let name = v.name.split(" for ").next().unwrap_or_default().to_string();
                Ty::Slot(Box::new(Ty::Dyn(name)), *size)
            }
            Rvalue::DynBox { value, vtable } => {
                let Ty::Box(_, h) = self.operand(value)? else {
                    self.problem("a `dyn` box made from a value that isn't a box");
                    return None;
                };
                let Some(v) = self.m.vtables.get(vtable.0 as usize) else {
                    self.problem(format_args!("vtable {} doesn't exist", vtable.0));
                    return None;
                };
                let name = v.name.split(" for ").next().unwrap_or_default().to_string();
                Ty::Box(Box::new(Ty::Dyn(name)), h)
            }
            Rvalue::Subslice {
                mutable,
                place,
                lo,
                hi,
            } => {
                for x in [lo, hi] {
                    let t = self.operand(x)?;
                    self.expect(&Ty::Int(IntTy::Size), &t, "slice bound");
                }
                match self.place(place)? {
                    Ty::Array(x, _) | Ty::Slice(x) => Ty::reference(*mutable, Ty::Slice(x)),
                    t => {
                        let shown = self.show(&t);
                        self.problem(format_args!("slicing `{shown}`"));
                        return None;
                    }
                }
            }
            Rvalue::Binary(op, l, r) => {
                let (l, r) = (self.operand(l)?, self.operand(r)?);
                match op {
                    BinOp::Shl | BinOp::Shr => {
                        if !is_int(&l) || !is_int(&r) {
                            self.problem("a shift of non-integers");
                        }
                    }
                    _ => self.expect(&l, &r, &format!("`{}` operands", op.as_str())),
                }
                if op.is_comparison() { Ty::Bool } else { l }
            }
            Rvalue::Checked(op, l, r) => {
                let (l, r) = (self.operand(l)?, self.operand(r)?);
                if !is_int(&l) || !is_int(&r) {
                    self.problem("checked arithmetic on non-integers");
                }
                if !matches!(op, BinOp::Shl | BinOp::Shr) {
                    self.expect(&l, &r, &format!("`checked {}` operands", op.as_str()));
                }
                Ty::Tuple(vec![l, Ty::Bool])
            }
            Rvalue::Unary(op, x) => {
                let t = self.operand(x)?;
                let fits = match op {
                    UnOp::Neg | UnOp::Abs | UnOp::Sqrt | UnOp::Sin | UnOp::Cos => matches!(t, Ty::Float(_)),
                    UnOp::Not => t == Ty::Bool,
                    UnOp::BitNot => is_int(&t),
                };
                if !fits {
                    let shown = self.show(&t);
                    self.problem(format_args!("{op:?} on `{shown}`"));
                }
                t
            }
            Rvalue::Cast(x, to) => {
                let from = self.operand(x)?;
                // A `Char`'s code is a number too (SPEC 4).
                if !(is_number(&from) || matches!(from, Ty::Char)) || !is_number(to) {
                    let (a, b) = (self.show(&from), self.show(to));
                    self.problem(format_args!("cast from `{a}` to `{b}`"));
                }
                to.clone()
            }
            Rvalue::FloatToInt(_, x, to) => {
                let from = self.operand(x)?;
                if !matches!(from, Ty::Float(_)) {
                    self.problem("rounding a non-float");
                }
                Ty::Int(*to)
            }
            Rvalue::Aggregate(a, xs) => {
                let mut ts = Vec::new();
                for x in xs {
                    ts.push(self.operand(x)?);
                }
                self.aggregate(a, &ts)?
            }
            Rvalue::Repeat(x, n) => Ty::Array(Box::new(self.operand(x)?), *n),
            Rvalue::Variant(p) => {
                let t = self.place(p)?;
                if self.m.variant_count(&t).is_none() {
                    let shown = self.show(&t);
                    self.problem(format_args!("the variant of `{shown}`"));
                }
                Ty::Int(IntTy::U32)
            }
            Rvalue::Len(p) => {
                let t = self.place(p)?;
                if !matches!(t, Ty::Array(..) | Ty::Slice(_)) {
                    let shown = self.show(&t);
                    self.problem(format_args!("the length of `{shown}`"));
                }
                Ty::Int(IntTy::Size)
            }
        })
    }

    fn aggregate(&mut self, a: &Aggregate, ts: &[Ty]) -> Option<Ty> {
        let check = |v: &mut Self, want: Vec<Ty>, what: &str| {
            if want.len() != ts.len() {
                v.problem(format_args!(
                    "{what}: {} values for {} fields",
                    ts.len(),
                    want.len()
                ));
                return;
            }
            for (w, g) in want.iter().zip(ts) {
                v.expect(w, g, what);
            }
        };
        Some(match a {
            Aggregate::Tuple => Ty::Tuple(ts.to_vec()),
            Aggregate::Array(x) => {
                for t in ts {
                    self.expect(x, t, "array element");
                }
                Ty::Array(Box::new(x.clone()), ts.len() as u64)
            }
            Aggregate::Struct(id) => {
                let t = Ty::Adt(*id);
                if matches!(self.m.adt(*id).kind, AdtKind::Enum { .. }) {
                    self.problem("a struct literal of an enum");
                }
                check(self, self.m.fields(&t, None), "struct literal");
                t
            }
            Aggregate::Enum(id, v) => {
                let t = Ty::Adt(*id);
                self.variant(&t, *v, ts)?;
                t
            }
            Aggregate::Option(t, v) | Aggregate::Result(t, v) => {
                self.variant(t, *v, ts)?;
                t.clone()
            }
        })
    }

    fn variant(&mut self, t: &Ty, v: u32, ts: &[Ty]) -> Option<()> {
        match self.m.variant_count(t) {
            Some(n) if v < n => {}
            _ => {
                let shown = self.show(t);
                self.problem(format_args!("no variant {v} in `{shown}`"));
                return None;
            }
        }
        let want = self.m.fields(t, Some(v));
        if want.len() != ts.len() {
            self.problem(format_args!(
                "variant {v}: {} values for {} fields",
                ts.len(),
                want.len()
            ));
            return None;
        }
        for (w, g) in want.iter().zip(ts) {
            self.expect(w, g, "variant payload");
        }
        Some(())
    }

    fn target(&mut self, b: BlockId, cleanup: bool) {
        match self.f.blocks.get(b.0 as usize) {
            None => self.problem(format_args!("no block bb{}", b.0)),
            Some(block) if block.cleanup != cleanup => {
                let what = if cleanup {
                    "an unwind edge to"
                } else {
                    "a normal edge to"
                };
                self.problem(format_args!(
                    "{what} bb{}, which is{} a cleanup block",
                    b.0,
                    if block.cleanup { "" } else { "n't" }
                ));
            }
            Some(_) => {}
        }
    }

    fn unwind(&mut self, u: Unwind) {
        if let Unwind::Cleanup(b) = u {
            self.target(b, true);
        }
    }

    fn terminator(&mut self, t: &Terminator, in_cleanup: bool) {
        // A cleanup block only drops and resumes (or goes on to another).
        let allowed_in_cleanup = matches!(t, Terminator::Resume | Terminator::Goto(_));
        if in_cleanup && !allowed_in_cleanup {
            self.problem("a cleanup block that doesn't resume");
        }
        match t {
            Terminator::Goto(b) => self.target(*b, in_cleanup),
            Terminator::If { cond, then, else_ } => {
                if let Some(c) = self.operand(cond) {
                    self.expect(&Ty::Bool, &c, "`if` condition");
                }
                self.target(*then, false);
                self.target(*else_, false);
            }
            Terminator::Switch {
                value,
                cases,
                default,
            } => {
                if let Some(v) = self.operand(value)
                    && !is_int(&v)
                {
                    self.problem("a switch on a non-integer");
                }
                for (_, b) in cases {
                    self.target(*b, false);
                }
                if let Some(d) = default {
                    self.target(*d, false);
                }
            }
            Terminator::Call {
                callee,
                args,
                dest,
                next,
                unwind,
            } => {
                let mut ts = Vec::new();
                for a in args {
                    ts.extend(self.operand(a));
                }
                let dest_ty = self.place(dest);
                if let Callee::Builtin(b) = callee {
                    self.builtin(b, &ts, args.len(), dest_ty.as_ref());
                }
                if let Callee::Start(id) | Callee::Poll(id) = callee {
                    self.coroutine_call(callee, *id, &ts, dest_ty.as_ref());
                }
                if let Callee::Spawn(id) = callee {
                    self.spawn_call(*id, &ts, dest_ty.as_ref());
                }
                if let Callee::Value(o) = callee {
                    match self.operand(o) {
                        Some(Ty::Fn { params, ret }) => {
                            if params.len() != ts.len() {
                                self.problem(format_args!(
                                    "a function value takes {} arguments, given {}",
                                    params.len(),
                                    ts.len()
                                ));
                            } else {
                                for (p, a) in params.iter().zip(&ts) {
                                    self.expect(p, a, "argument to a function value");
                                }
                            }
                            if let Some(d) = &dest_ty {
                                self.expect(d, &ret, "result of a function value");
                            }
                        }
                        Some(t) => {
                            let shown = self.show(&t);
                            self.problem(format_args!("a call of `{shown}`, which isn't a function"));
                        }
                        None => {}
                    }
                }
                if let Callee::Fn(id) = callee {
                    match self.m.functions.get(id.0 as usize) {
                        None => self.problem(format_args!("a call to a missing function #{}", id.0)),
                        Some(g) => {
                            let params: Vec<Ty> =
                                (1..=g.params).map(|i| g.locals[i as usize].ty.clone()).collect();
                            if params.len() != ts.len() {
                                let name = g.name.clone();
                                self.problem(format_args!(
                                    "`{name}` takes {} arguments, given {}",
                                    params.len(),
                                    ts.len()
                                ));
                            } else {
                                for (p, a) in params.iter().zip(&ts) {
                                    self.expect(p, a, &format!("argument to `{}`", g.name));
                                }
                            }
                            if let Some(d) = dest_ty {
                                let ret = g.ret().clone();
                                self.expect(&d, &ret, &format!("result of `{}`", g.name));
                            }
                        }
                    }
                }
                if let Some(n) = next {
                    self.target(*n, false);
                }
                self.unwind(*unwind);
            }
            Terminator::Assert {
                cond, next, unwind, ..
            } => {
                if let Some(c) = self.operand(cond) {
                    self.expect(&Ty::Bool, &c, "`assert` condition");
                }
                self.target(*next, false);
                self.unwind(*unwind);
            }
            Terminator::Raise { value, unwind } => {
                if let Some(Ty::Adt(id)) = self.operand(value) {
                    if !matches!(self.m.adt(id).kind, AdtKind::Enum { fault: true, .. }) {
                        self.problem("`raise` of a value that isn't a fault");
                    }
                } else {
                    self.problem("`raise` of a value that isn't a fault");
                }
                self.unwind(*unwind);
            }
            Terminator::Resume => {
                if !in_cleanup {
                    self.problem("`resume` outside a cleanup block");
                }
            }
            Terminator::Suspend { resume } => {
                match &self.f.frame {
                    None => self.problem("`suspend` in a function that isn't async"),
                    Some(fr) if !fr.resumes.contains(resume) => {
                        self.problem(format_args!("`suspend` to bb{}, which isn't a state", resume.0))
                    }
                    Some(_) => {}
                }
                self.target(*resume, false);
            }
            Terminator::Return | Terminator::Unreachable => {}
        }
    }

    /// `spawn[f](&var group, capacity, args...) -> Bool`.
    fn spawn_call(&mut self, id: FnId, ts: &[Ty], dest: Option<&Ty>) {
        let Some(g) = self.m.functions.get(id.0 as usize) else {
            return self.problem(format_args!("a spawn of a missing function #{}", id.0));
        };
        if g.frame.is_none() {
            return self.problem(format_args!("`{}` is spawned, but isn't async", g.name));
        }
        let name = g.name.clone();
        let mut want = vec![Ty::reference(true, Ty::Int(IntTy::U64)), Ty::Int(IntTy::U64)];
        want.extend((1..=g.params).map(|i| g.locals[i as usize].ty.clone()));
        if want.len() != ts.len() {
            return self.problem(format_args!(
                "spawning `{name}` takes {} arguments, given {}",
                want.len(),
                ts.len()
            ));
        }
        for (p, a) in want.iter().zip(ts) {
            self.expect(p, a, &format!("argument to spawning `{name}`"));
        }
        if let Some(d) = dest {
            self.expect(d, &Ty::Bool, &format!("result of spawning `{name}`"));
        }
    }

    /// `start[f](&var frame, args...)` and `poll[f](&var frame) -> T?`.
    fn coroutine_call(&mut self, callee: &Callee, id: FnId, ts: &[Ty], dest: Option<&Ty>) {
        let Some(g) = self.m.functions.get(id.0 as usize) else {
            return self.problem(format_args!("a call to a missing function #{}", id.0));
        };
        if g.frame.is_none() {
            return self.problem(format_args!("`{}` is started or polled, but isn't async", g.name));
        }
        if self.f.frame.is_none() {
            return self.problem(format_args!("`{}` is awaited outside an async function", g.name));
        }
        let frame = Ty::reference(true, Ty::Frame(id));
        let name = g.name.clone();
        let mut want = vec![frame];
        if matches!(callee, Callee::Start(_)) {
            want.extend((1..=g.params).map(|i| g.locals[i as usize].ty.clone()));
        }
        if want.len() != ts.len() {
            return self.problem(format_args!(
                "`{name}` takes {} arguments when awaited, given {}",
                want.len(),
                ts.len()
            ));
        }
        for (p, a) in want.iter().zip(ts) {
            self.expect(p, a, &format!("argument to `{name}`"));
        }
        if let (Callee::Poll(_), Some(d)) = (callee, dest) {
            let ret = Ty::Option(Box::new(g.ret().clone()));
            self.expect(d, &ret, &format!("result of polling `{name}`"));
        }
    }
}

/// What a built-in's argument or result must look like.
enum W {
    T(Ty),
    Int,
    Float,
    /// A reference, `&var` if `mutable`, to something matching.
    Ref(bool, Box<W>),
    /// A shared or `&var` reference.
    AnyRef,
    Option(Box<W>),
    Result(Box<W>, Box<W>),
    /// A built-in error enum, or any ADT.
    Adt,
    Peripheral(&'static str),
    AnyPeripheral,
    Vec,
    Ring,
    List,
    Text,
    Map,
    /// Bytes to write: `[u8]` or `[u8; N]`.
    Bytes,
    Either(Box<W>, Box<W>),
}

impl W {
    fn fits(&self, t: &Ty) -> bool {
        match (self, t) {
            (_, Ty::Never) => true,
            (W::T(w), t) => w == t,
            (W::Int, Ty::Int(_)) | (W::Float, Ty::Float(_)) | (W::Adt, Ty::Adt(_)) => true,
            (W::Ref(m, w), Ty::Ref { mutable, inner }) => m == mutable && w.fits(inner),
            (W::AnyRef, Ty::Ref { .. }) => true,
            (W::Option(w), Ty::Option(t)) => w.fits(t),
            (W::Result(a, b), Ty::Result(x, y)) => a.fits(x) && b.fits(y),
            (W::Peripheral(n), Ty::Peripheral(m)) => n == m,
            (W::AnyPeripheral, Ty::Peripheral(_)) => true,
            (W::Vec, Ty::Vec(..))
            | (W::Ring, Ty::Ring(..))
            | (W::List, Ty::List(..))
            | (W::Text, Ty::Text(_))
            | (W::Map, Ty::Map(..)) => true,
            (W::Bytes, Ty::Slice(e) | Ty::Array(e, _)) => **e == Ty::Int(IntTy::U8),
            (W::Either(a, b), t) => a.fits(t) || b.fits(t),
            _ => false,
        }
    }

    fn show(&self, v: &Validator) -> String {
        match self {
            W::T(t) => v.show(t),
            W::Int => "an integer".into(),
            W::Float => "a float".into(),
            W::Ref(true, w) => format!("&var {}", w.show(v)),
            W::Ref(false, w) => format!("&{}", w.show(v)),
            W::AnyRef => "a reference".into(),
            W::Option(w) => format!("{}?", w.show(v)),
            W::Result(a, b) => format!("Result<{}, {}>", a.show(v), b.show(v)),
            W::Adt => "an error enum".into(),
            W::Peripheral(n) => (*n).into(),
            W::AnyPeripheral => "a peripheral".into(),
            W::Vec => "Vec".into(),
            W::Ring => "Ring".into(),
            W::List => "List".into(),
            W::Text => "Text".into(),
            W::Map => "HashMap".into(),
            W::Bytes => "bytes".into(),
            W::Either(a, b) => format!("{} or {}", a.show(v), b.show(v)),
        }
    }
}

fn t(ty: Ty) -> Box<W> {
    Box::new(W::T(ty))
}

impl Validator<'_> {
    /// A built-in's arguments and result, as `Builtin` documents them.
    /// `args` are the argument types found, `count` how many were given.
    fn builtin(&mut self, b: &Builtin, args: &[Ty], count: usize, dest: Option<&Ty>) {
        let unit = Ty::unit;
        // The element of the collection the first argument refers to.
        let elem = || match args.first() {
            Some(Ty::Ref { inner, .. }) => match &**inner {
                Ty::Vec(e, _) | Ty::Ring(e, _) | Ty::List(e, _) => (**e).clone(),
                _ => Ty::Never,
            },
            _ => Ty::Never,
        };
        // The key and value types of the map the first argument refers to.
        let kv = || match args.first() {
            Some(Ty::Ref { inner, .. }) => match &**inner {
                Ty::Map(k, v, _) => ((**k).clone(), (**v).clone()),
                _ => (Ty::Never, Ty::Never),
            },
            _ => (Ty::Never, Ty::Never),
        };
        let m = self.m;
        let channel = |c: &ChannelId| {
            let s = m.systems.get(c.system as usize)?;
            s.channels.get(c.index as usize).map(|c| c.elem.clone())
        };
        let core_channel = |c: &ChannelId| {
            let s = m.systems.get(c.system as usize)?;
            s.core_channels.get(c.index as usize).map(|c| c.elem.clone())
        };
        let handle = || W::T(Ty::Int(IntTy::U64));
        let pool = |p: &PoolId| {
            let s = m.systems.get(p.system as usize)?;
            s.pools.get(p.index as usize).map(|p| p.elem.clone())
        };
        let (name, want, ret): (&str, Vec<W>, W) = match b {
            Builtin::Send(c) => {
                let Some(e) = channel(c) else {
                    return self.problem("a send on a missing channel");
                };
                let ret = W::Either(t(unit()), Box::new(W::Result(t(unit()), t(e.clone()))));
                ("send", vec![W::T(e)], ret)
            }
            Builtin::CoreChannel(_) => ("core_channel", vec![W::Int], handle()),
            Builtin::CoreSend(c)
            | Builtin::CoreTrySend(c)
            | Builtin::CoreTryRecv(c)
            | Builtin::CoreRecv(c) => {
                let Some(e) = core_channel(c) else {
                    return self.problem("an operation on a missing channel between cores");
                };
                match b {
                    Builtin::CoreSend(_) => {
                        let ret = W::Either(t(unit()), Box::new(W::Result(t(unit()), t(e.clone()))));
                        ("core_send", vec![handle(), W::T(e)], ret)
                    }
                    Builtin::CoreTrySend(_) => (
                        "core_try_send",
                        vec![handle(), W::T(e.clone())],
                        W::Result(t(unit()), t(e)),
                    ),
                    Builtin::CoreTryRecv(_) => ("core_try_recv", vec![handle()], W::Option(t(e))),
                    _ => ("core_recv", vec![handle()], W::Option(t(e))),
                }
            }
            Builtin::CoreId => ("core_id", vec![], W::Int),
            Builtin::CoreCount => ("core_count", vec![], W::Int),
            Builtin::ReplyReserve(c)
            | Builtin::ReplyAnswer(c)
            | Builtin::ReplyOwns(c)
            | Builtin::ReplyWait(c) => {
                let Some(e) = m
                    .systems
                    .get(c.system as usize)
                    .and_then(|s| s.replies.get(c.index as usize))
                    .map(|r| r.elem.clone())
                else {
                    return self.problem("an operation on missing reply slots");
                };
                match b {
                    Builtin::ReplyReserve(_) => ("reply_reserve", vec![], W::Option(Box::new(handle()))),
                    Builtin::ReplyAnswer(_) => ("reply_answer", vec![handle(), W::T(e)], W::T(Ty::Bool)),
                    Builtin::ReplyOwns(_) => ("reply_owns", vec![handle()], W::T(Ty::Bool)),
                    _ => ("reply_wait", vec![handle()], W::Option(t(e))),
                }
            }
            Builtin::TrySend(c) => {
                let Some(e) = channel(c) else {
                    return self.problem("a send on a missing channel");
                };
                ("try_send", vec![W::T(e.clone())], W::Result(t(unit()), t(e)))
            }
            Builtin::Take(c) => {
                let Some(e) = channel(c) else {
                    return self.problem("a receive on a missing channel");
                };
                ("take", vec![], W::T(e))
            }
            Builtin::TryRecv(c) => {
                let Some(e) = channel(c) else {
                    return self.problem("a receive on a missing channel");
                };
                ("try_recv", vec![], W::Option(t(e)))
            }
            Builtin::Recv(c) => {
                let Some(e) = channel(c) else {
                    return self.problem("a receive on a missing channel");
                };
                ("recv", vec![], W::Option(t(e)))
            }
            Builtin::PoolTake(p) => {
                let Some(e) = pool(p) else {
                    return self.problem("a take from a missing pool");
                };
                let owned = Ty::Owned(Box::new(e.clone()));
                ("pool take", vec![W::T(e)], W::Option(t(owned)))
            }
            Builtin::VecNew => ("Vec.new", vec![], W::Vec),
            Builtin::RingNew => ("Ring.new", vec![], W::Ring),
            Builtin::VecPush => {
                let e = elem();
                let ret = W::Result(t(unit()), t(e.clone()));
                ("push", vec![W::Ref(true, Box::new(W::Vec)), W::T(e)], ret)
            }
            Builtin::VecLen => ("len", vec![W::Ref(false, Box::new(W::Vec))], W::Int),
            Builtin::RingLen => ("len", vec![W::Ref(false, Box::new(W::Ring))], W::Int),
            Builtin::VecGet => {
                let e = elem();
                let ret = W::Option(Box::new(W::Either(t(e.clone()), Box::new(W::Ref(false, t(e))))));
                ("get", vec![W::Ref(false, Box::new(W::Vec)), W::Int], ret)
            }
            Builtin::VecAt => (
                "at",
                vec![W::Ref(false, Box::new(W::Vec)), W::Int],
                W::Ref(false, t(elem())),
            ),
            Builtin::RingAt => (
                "at",
                vec![W::Ref(false, Box::new(W::Ring)), W::Int],
                W::Ref(false, t(elem())),
            ),
            Builtin::BoxNew(h) => {
                let x = args.first().cloned().unwrap_or(Ty::Never);
                let boxed = Ty::Box(Box::new(x.clone()), *h);
                ("Box.new", vec![W::T(x), W::Ref(true, t(boxed))], W::T(Ty::Bool))
            }
            Builtin::BoxTryNew(h) => {
                let x = args.first().cloned().unwrap_or(Ty::Never);
                let boxed = Ty::Box(Box::new(x.clone()), *h);
                ("Box.new", vec![W::T(x.clone())], W::Result(t(boxed), t(x)))
            }
            Builtin::ListNew => ("List.new", vec![], W::List),
            Builtin::TextNew => ("Text.new", vec![], W::Text),
            // The text, then a reference per placeholder, as for `Log`.
            Builtin::TextWrite { pieces } | Builtin::TextTryWrite { pieces } => {
                let n = pieces
                    .iter()
                    .filter(|p| matches!(p, LogPiece::Arg { .. }))
                    .count();
                let mut want = vec![W::Ref(true, Box::new(W::Text))];
                want.extend((0..n).map(|_| W::AnyRef));
                let ret = match b {
                    Builtin::TextWrite { .. } => W::T(Ty::Bool),
                    _ => W::Result(t(unit()), t(unit())),
                };
                ("write", want, ret)
            }
            Builtin::TextLen => ("len", vec![W::Ref(false, Box::new(W::Text))], W::Int),
            Builtin::ListClear => ("clear", vec![W::Ref(true, Box::new(W::List))], W::T(unit())),
            Builtin::MapClear => ("clear", vec![W::Ref(true, Box::new(W::Map))], W::T(unit())),
            Builtin::MapNew => ("HashMap.new", vec![], W::Map),
            Builtin::MapInsert | Builtin::MapTryInsert => {
                let (k, v) = kv();
                let mut want = vec![W::Ref(true, Box::new(W::Map)), W::T(k.clone()), W::T(v.clone())];
                let ret = if *b == Builtin::MapInsert {
                    want.push(W::Ref(true, t(Ty::Option(Box::new(v)))));
                    W::T(Ty::Bool)
                } else {
                    W::Result(t(Ty::Option(Box::new(v.clone()))), t(Ty::Tuple(vec![k, v])))
                };
                ("insert", want, ret)
            }
            Builtin::MapGet | Builtin::MapContains | Builtin::MapRemove => {
                let (k, v) = kv();
                let ret = match b {
                    Builtin::MapContains => W::T(Ty::Bool),
                    _ => W::Option(t(v)),
                };
                let mutable = *b == Builtin::MapRemove;
                (
                    "map lookup",
                    vec![W::Ref(mutable, Box::new(W::Map)), W::Ref(false, t(k))],
                    ret,
                )
            }
            Builtin::MapLen => ("len", vec![W::Ref(false, Box::new(W::Map))], W::Int),
            Builtin::GroupLen => (
                "group_len",
                vec![W::Ref(false, Box::new(W::T(Ty::Int(IntTy::U64))))],
                W::Int,
            ),
            Builtin::MapAt => {
                let (k, v) = kv();
                (
                    "at",
                    vec![W::Ref(false, Box::new(W::Map)), W::Int],
                    W::Ref(false, t(Ty::Tuple(vec![k, v]))),
                )
            }
            Builtin::TextClear => ("clear", vec![W::Ref(true, Box::new(W::Text))], W::T(unit())),
            Builtin::ListPush => {
                let e = elem();
                (
                    "push",
                    vec![W::Ref(true, Box::new(W::List)), W::T(e)],
                    W::T(Ty::Bool),
                )
            }
            Builtin::ListTryPush => {
                let e = elem();
                let ret = W::Result(t(unit()), t(e.clone()));
                ("push", vec![W::Ref(true, Box::new(W::List)), W::T(e)], ret)
            }
            Builtin::ListPop => ("pop", vec![W::Ref(true, Box::new(W::List))], W::Option(t(elem()))),
            Builtin::ListLen => ("len", vec![W::Ref(false, Box::new(W::List))], W::Int),
            Builtin::ListGet => {
                let e = elem();
                (
                    "get",
                    vec![W::Ref(false, Box::new(W::List)), W::Int],
                    W::Option(t(e)),
                )
            }
            Builtin::ListAt => (
                "at",
                vec![W::Ref(false, Box::new(W::List)), W::Int],
                W::Ref(false, t(elem())),
            ),
            Builtin::RingPushOverwrite => {
                let e = elem();
                (
                    "push_overwrite",
                    vec![W::Ref(true, Box::new(W::Ring)), W::T(e)],
                    W::T(unit()),
                )
            }
            Builtin::Peripheral(_) => ("a peripheral", vec![], W::AnyPeripheral),
            Builtin::AdcRead => (
                "read",
                vec![W::Ref(true, Box::new(W::Peripheral("Adc"))), W::Int],
                W::Result(Box::new(W::Int), Box::new(W::Adt)),
            ),
            Builtin::UartRead => (
                "read",
                vec![
                    W::Ref(true, Box::new(W::Peripheral("Uart"))),
                    W::Ref(true, Box::new(W::Bytes)),
                ],
                W::Result(Box::new(W::Int), Box::new(W::Adt)),
            ),
            Builtin::UartWrite => (
                "write",
                vec![
                    W::Ref(true, Box::new(W::Peripheral("Uart"))),
                    W::Ref(false, Box::new(W::Bytes)),
                ],
                W::Result(t(unit()), Box::new(W::Adt)),
            ),
            Builtin::PinIntoOutput => (
                "into_output",
                vec![W::Peripheral("Pin")],
                W::Peripheral("OutputPin"),
            ),
            Builtin::PinSetHigh | Builtin::PinSetLow | Builtin::PinToggle => (
                "a pin method",
                vec![W::Ref(true, Box::new(W::Peripheral("OutputPin")))],
                W::T(unit()),
            ),
            Builtin::Log { pieces, .. } => {
                let n = pieces
                    .iter()
                    .filter(|p| matches!(p, LogPiece::Arg { .. }))
                    .count();
                ("log", (0..n).map(|_| W::AnyRef).collect(), W::T(unit()))
            }
            Builtin::ClockNow => ("clock.now", vec![], W::Int),
            Builtin::WaitUntil => ("wait_until", vec![W::Int], W::T(Ty::Bool)),
            Builtin::WaitSignal => ("wait_signal", vec![W::Int], W::T(Ty::Bool)),
            Builtin::FaultLogCount => ("fault_log.count", vec![], W::Int),
            Builtin::Tick => ("tick", vec![], W::T(unit())),
            Builtin::Par(id) => {
                match self.m.functions.get(id.0 as usize) {
                    Some(g) if g.params == 2 && g.ret().is_unit() && g.frame.is_none() => {}
                    _ => self.problem(format_args!("`par` with a body that isn't `(env, usize) -> ()`")),
                }
                ("par", vec![W::AnyRef, W::Int], W::T(unit()))
            }
            Builtin::ThreadScope => (
                "thread_scope",
                vec![W::T(Ty::Fn {
                    params: vec![Ty::Int(IntTy::Size)],
                    ret: Box::new(unit()),
                })],
                W::T(unit()),
            ),
            Builtin::Spawn(id) => {
                match self.m.functions.get(id.0 as usize) {
                    Some(g) if g.params == 1 && g.ret().is_unit() && g.frame.is_none() => {}
                    _ => self.problem(format_args!("`spawn` of a closure that isn't `(env) -> ()`")),
                }
                (
                    "spawn",
                    vec![
                        W::T(Ty::Int(IntTy::Size)),
                        W::T(Ty::Fn {
                            params: Vec::new(),
                            ret: Box::new(unit()),
                        }),
                    ],
                    W::T(unit()),
                )
            }
            Builtin::Encode(id) => (
                "encode",
                vec![W::Ref(false, t(Ty::Adt(*id))), W::Ref(true, Box::new(W::Bytes))],
                W::Result(Box::new(W::Int), Box::new(W::Adt)),
            ),
            Builtin::Decode(id) => (
                "decode",
                vec![W::Ref(false, Box::new(W::Bytes))],
                W::Result(t(Ty::Adt(*id)), Box::new(W::Adt)),
            ),
            Builtin::FromCounts => ("from_counts", vec![W::Int, W::Float, W::Int], W::Float),
            Builtin::TryFrom { .. } => (
                "try_from",
                vec![W::Int],
                W::Result(Box::new(W::Int), Box::new(W::Adt)),
            ),
            Builtin::Clamp { .. } => ("clamp", vec![W::Int], W::Int),
        };
        if count != want.len() {
            return self.problem(format_args!(
                "built-in `{name}` takes {} arguments, given {count}",
                want.len()
            ));
        }
        for (i, (w, a)) in want.iter().zip(args).enumerate() {
            if !w.fits(a) {
                let (w, a) = (w.show(self), self.show(a));
                self.problem(format_args!(
                    "argument {} to built-in `{name}`: expected {w}, found `{a}`",
                    i + 1
                ));
            }
        }
        if let Some(d) = dest
            && !ret.fits(d)
        {
            let (w, d) = (ret.show(self), self.show(d));
            self.problem(format_args!(
                "result of built-in `{name}`: expected {w}, found `{d}`"
            ));
        }
    }
}
