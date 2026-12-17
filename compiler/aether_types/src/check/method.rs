//! Method calls and associated functions: user `extend` functions
//! (SPEC 3.7), collections (Appendix A), SimSat peripherals (Appendix B),
//! number and quantity functions (SPEC 5.1, 5.3) and services (SPEC 9.4).

use aether_resolve::builtins::{BuiltinItemKind, PreludeKind};
use aether_resolve::{DefId, DefKind, Res};
use aether_syntax::Span;
use aether_syntax::ast::*;
use aether_syntax::units;

use super::{Cx, list, strip};
use crate::lower::ItemSig;
use crate::ty::{Const, FloatTy, IntTy, StdEnum, Ty, VarKind};

/// How a method takes its receiver.
#[derive(Clone, Copy, PartialEq)]
enum Recv {
    Value,
    Ref,
    RefVar,
}

impl From<SelfParam> for Recv {
    fn from(p: SelfParam) -> Recv {
        match p {
            SelfParam::Value => Recv::Value,
            SelfParam::Ref => Recv::Ref,
            SelfParam::RefVar => Recv::RefVar,
        }
    }
}

/// A method's signature, without its receiver.
struct Method {
    recv: Recv,
    params: Vec<(String, Ty)>,
    ret: Ty,
}

fn method(recv: Recv, params: &[(&str, Ty)], ret: Ty) -> Method {
    Method {
        recv,
        params: params.iter().map(|(n, t)| (n.to_string(), t.clone())).collect(),
        ret,
    }
}

/// Each ambient service's functions (SPEC 9.4), with how a call looks:
/// the checker's "its functions are", and editors' completion.
pub const SERVICE_FUNCTIONS: &[(&str, &[(&str, &str)])] = &[
    (
        "log",
        &[
            ("debug", "fn debug(\"text {x}\")"),
            ("info", "fn info(\"text {x}\")"),
            ("warn", "fn warn(\"text {x}\")"),
            ("error", "fn error(\"text {x}\")"),
        ],
    ),
    ("clock", &[("now", "fn now() -> Instant")]),
    ("thread", &[("scope", "fn scope(|s| { s.spawn(|| ...) })")]),
    ("fault_log", &[("count", "fn count() -> UInt16")]),
];

/// The functions a built-in type is called with, like `Vec.new()`: for
/// editors' completion. The checker's own cases are in `associated` and
/// the `*_new` functions.
pub fn type_functions(name: &str) -> &'static [(&'static str, &'static str)] {
    match name {
        "Vec" | "Ring" | "List" | "Text" | "HashMap" | "TaskGroup" => &[("new", "fn new() -> Self")],
        "Box" => &[("new", "fn new(x: T) -> Box<T, in heap>")],
        "Slot" => &[("new", "fn new(x: T) -> Slot<dyn Trait, N>")],
        "Int8" | "Int16" | "Int32" | "Int64" | "UInt8" | "UInt16" | "UInt32" | "UInt64" | "Int" | "Size" => {
            &[
                ("try_from", "fn try_from(x: integer) -> Result<Self, RangeError>"),
                ("clamp", "fn clamp(x: integer) -> Self"),
            ]
        }
        _ => &[],
    }
}

/// A board's pins: SimSat's `pa0` … `pa15` and `pb0` … `pb15`, the
/// Shrike-Lite's `gpio0` … `gpio29`.
fn is_pin(board: &str, name: &str) -> bool {
    let (n, count) = match board {
        "ShrikeLite" => (name.strip_prefix("gpio"), 30),
        _ => (name.strip_prefix("pa").or_else(|| name.strip_prefix("pb")), 16),
    };
    let Some(n) = n else { return false };
    !n.is_empty() && !(n.len() > 1 && n.starts_with('0')) && n.parse::<u8>().is_ok_and(|i| i < count)
}

/// A board's fields and their types, and how to list them in messages.
fn board_fields(
    board: &str,
) -> (
    &'static [(&'static str, &'static str)],
    &'static str,
    &'static str,
) {
    match board {
        "ShrikeLite" => (
            &[("adc1", "Adc"), ("usb", "Uart"), ("pins", "Gpio")],
            "`adc1`, `usb` and `pins`",
            "`gpio0` to `gpio29`",
        ),
        _ => (
            &[
                ("adc1", "Adc"),
                ("uart1", "Uart"),
                ("uart2", "Uart"),
                ("pins", "Gpio"),
            ],
            "`adc1`, `uart1`, `uart2` and `pins`",
            "`pa0` to `pa15` and `pb0` to `pb15`",
        ),
    }
}

impl Cx<'_> {
    /// A type from `boards.SimSat`, by name.
    fn simsat(&self, name: &str) -> Ty {
        self.res
            .defs
            .iter()
            .position(|d| d.kind == DefKind::Builtin(BuiltinItemKind::Type) && d.name == name)
            .map_or(Ty::Error, |i| Ty::Builtin(DefId(i as u32)))
    }

    /// The board the program imports: `SimSat` or `ShrikeLite`.
    fn board(&self) -> &'static str {
        aether_resolve::builtins::BOARDS
            .iter()
            .copied()
            .find(|b| {
                self.res
                    .defs
                    .iter()
                    .any(|d| d.kind == DefKind::Builtin(BuiltinItemKind::Type) && d.name == *b)
            })
            .unwrap_or("SimSat")
    }

    /// A field of a board or a peripheral: the board's peripherals, and the
    /// pins of `Gpio`.
    pub(super) fn peripheral_field(&mut self, id: DefId, name: &Ident) -> Ty {
        let owner = self.res.def(id).name.clone();
        let board = self.board();
        let (fields, listed, pins) = board_fields(board);
        if owner == "Gpio" && is_pin(board, &name.name) {
            return self.simsat("Pin");
        }
        if owner == board
            && let Some((_, ty)) = fields.iter().find(|(f, _)| *f == name.name)
        {
            return self.simsat(ty);
        }
        let i = self.error(
            name.span,
            "E0204",
            format!("`{owner}` has no field `{}`", name.name),
            "unknown field",
        );
        if owner == board {
            self.add(i, |d| d.note(format!("its fields are {listed}")));
        }
        if owner == "Gpio" {
            self.add(i, |d| d.note(format!("its fields are {pins}")));
        }
        Ty::Error
    }

    pub(super) fn skip_args(&mut self, args: &[Arg]) {
        for a in args {
            self.expr(&a.value, None);
        }
    }

    /// `receiver.name(args)`. The receiver may be a value, a type
    /// (`Ring.new()`), a module (`sensors.read(...)`) or a service
    /// (`clock.now()`).
    pub(super) fn method_call(
        &mut self,
        span: Span,
        receiver: &Expr,
        name: &Ident,
        args: &[Arg],
        expected: Option<&Ty>,
    ) -> Ty {
        // `module.function(...)`.
        if let Some(r) = self.res.get(self.file, name.span) {
            return self.module_call(span, name, r, args);
        }
        if name.name.is_empty() {
            self.skip_args(args);
            return Ty::Error;
        }
        match self.target(receiver) {
            Some(Res::Prelude(p)) if p.kind == PreludeKind::Service => {
                return self.service(span, p.name, name, args);
            }
            Some(Res::Prelude(p))
                if matches!(p.name, "Vec" | "Ring" | "List" | "Text" | "HashMap" | "TaskGroup") =>
            {
                return self.collection_new(span, p.name, name, args, expected);
            }
            Some(Res::Prelude(p)) if p.name == "Box" => return self.box_new(span, name, args, expected),
            Some(Res::Prelude(p)) if p.name == "Slot" => return self.slot_new(span, name, args, expected),
            _ => {}
        }
        // `Shape.area(...)`: through a trait, which has no code of its own.
        if let Some(Res::Def(d)) = self.target(receiver)
            && self.res.def(d).kind == DefKind::Trait
        {
            let trait_ = self.res.def(d).name.clone();
            let i = self.error(
                receiver.span,
                "E0204",
                format!(
                    "`{trait_}.{}` calls through a trait, which isn't supported yet",
                    name.name
                ),
                "a trait",
            );
            let takes_self = self.res.methods.get(&d).into_iter().flatten().any(|&m| {
                self.res.def(m).name == name.name
                    && matches!(self.types.items.get(&m), Some(ItemSig::Fn(s)) if s.self_param.is_some())
            });
            let owner = self
                .res
                .impls
                .iter()
                .find(|m| m.trait_ == d)
                .map(|m| self.res.def(m.owner).name.clone());
            let m = &name.name;
            let help = match owner {
                _ if takes_self => Some(format!(
                    "call it on a value whose type implements `{trait_}`: `x.{m}(...)`"
                )),
                Some(o) => Some(format!(
                    "call it on a type that implements `{trait_}`: `{o}.{m}(...)`"
                )),
                None => None,
            };
            if let Some(help) = help {
                self.add(i, |diag| diag.help(help));
            }
            self.skip_args(args);
            return Ty::Error;
        }
        if let Some(t) = self.named_type(self.target(receiver)) {
            let t = self.adopt(t, expected);
            let prefix = self.text(receiver.span);
            return self.associated(span, &t, &prefix, name, args);
        }
        self.iter_here = true;
        let rt = self.expr(receiver, None);
        self.iter_here = false;
        if let Ty::Iter(e) = self.shallow(&rt) {
            return self.iter_method(span, &e, name, args, expected);
        }
        self.value_method(span, receiver, &rt, name, args)
    }

    fn module_call(&mut self, span: Span, name: &Ident, r: Res, args: &[Arg]) -> Ty {
        let Res::Def(d) = r else {
            self.skip_args(args);
            return Ty::Error;
        };
        match self.res.def(d).kind {
            DefKind::Fn => {
                let Some(ItemSig::Fn(sig)) = self.types.items.get(&d) else {
                    self.skip_args(args);
                    return Ty::Error;
                };
                let sig = sig.clone();
                self.calls.push((super::key(self.file, span), d));
                self.async_call(span, d);
                let (params, ret) = self.instantiate(span, &name.name, &sig, None);
                self.arguments(span, &name.name, &params, args);
                ret
            }
            // `SimSat.take()`, only in `board = SimSat.take()` (SPEC 7.1).
            DefKind::Builtin(BuiltinItemKind::Fn) => {
                let board = self.board();
                self.arguments(span, &format!("{board}.take"), &[], args);
                if !self.take_allowed {
                    let i = self.error(
                        span,
                        "E0190",
                        format!("`{board}.take()` is only supported as `board = {board}.take()` in a system"),
                        "not in a system's `board` item",
                    );
                    self.add(i, |d| {
                        d.help("take peripherals with `owns x = board.adc1` in a task")
                    });
                    return Ty::Error;
                }
                self.simsat(board)
            }
            kind => {
                self.error(
                    name.span,
                    "E0201",
                    format!("`{}` is not a function", name.name),
                    &format!("this is a {}", kind.describe()),
                );
                self.skip_args(args);
                Ty::Error
            }
        }
    }

    // ---- services --------------------------------------------------------------

    fn service(&mut self, span: Span, service: &str, name: &Ident, args: &[Arg]) -> Ty {
        let known: Vec<&str> = SERVICE_FUNCTIONS
            .iter()
            .find(|(s, _)| *s == service)
            .map(|(_, fs)| fs.iter().map(|(n, _)| *n).collect())
            .unwrap_or_default();
        if !known.contains(&name.name.as_str()) {
            let names: Vec<String> = known.iter().map(|n| n.to_string()).collect();
            let i = self.error(
                name.span,
                "E0204",
                format!("`{service}` has no function `{}`", name.name),
                "unknown function",
            );
            let l = list(&names);
            self.add(i, |d| d.note(format!("its functions are {l}")));
            self.skip_args(args);
            return Ty::Error;
        }
        if service == "thread" {
            return self.thread_scope(span, args);
        }
        if service == "log" {
            match args {
                [Arg { name: None, value }] if matches!(strip(value).kind, ExprKind::Str(_)) => {
                    self.log_format(strip(value).span);
                }
                _ => {
                    self.error(
                        span,
                        "E0202",
                        format!("`log.{}` takes one string literal", name.name),
                        "needs a string literal",
                    );
                    self.skip_args(args);
                }
            }
            return Ty::unit();
        }
        self.arguments(span, &format!("{service}.{}", name.name), &[], args);
        if service == "clock" {
            Ty::Instant
        } else {
            Ty::Int(IntTy::U16)
        }
    }

    // ---- associated functions ----------------------------------------------------

    /// `Vec.new()`, `Ring.new()`: the element type and capacity come from
    /// the context.
    fn collection_new(
        &mut self,
        span: Span,
        ty: &str,
        name: &Ident,
        args: &[Arg],
        expected: Option<&Ty>,
    ) -> Ty {
        if name.name != "new" {
            let i = self.error(
                name.span,
                "E0204",
                format!("`{ty}` has no function `{}`", name.name),
                "unknown function",
            );
            self.add(i, |d| {
                d.note(format!("its only associated function is `{ty}.new()`"))
            });
            self.skip_args(args);
            return Ty::Error;
        }
        self.arguments(span, &format!("{ty}.new"), &[], args);
        match expected.map(|t| self.shallow(t)) {
            Some(t @ Ty::Vec(..)) if ty == "Vec" => t,
            Some(t @ Ty::Ring(..)) if ty == "Ring" => t,
            Some(t @ Ty::List(..)) if ty == "List" => t,
            Some(t @ Ty::Text(_)) if ty == "Text" => t,
            Some(t @ Ty::Map(..)) if ty == "HashMap" => t,
            Some(t @ Ty::TaskGroup(_)) if ty == "TaskGroup" => t,
            Some(Ty::Error) => Ty::Error,
            _ => {
                let i = self.error(
                    span,
                    "E0201",
                    if ty == "HashMap" {
                        "the key, value and heap of `HashMap.new()` aren't known here".to_string()
                    } else if ty == "Text" {
                        "the heap of `Text.new()` isn't known here".to_string()
                    } else if ty == "TaskGroup" {
                        "the capacity of `TaskGroup.new()` isn't known here".to_string()
                    } else if ty == "List" {
                        "the element type and heap of `List.new()` aren't known here".to_string()
                    } else {
                        format!("the element type and capacity of `{ty}.new()` aren't known here")
                    },
                    "the type isn't known",
                );
                let example = match ty {
                    "List" => "List<UInt8, in main>",
                    "Text" => "Text<in main>",
                    "HashMap" => "HashMap<UInt32, UInt8, in main>",
                    "TaskGroup" => "TaskGroup<capacity = 100>",
                    _ => &format!("{ty}<UInt8, 8>"),
                };
                let help = format!("write the type on the binding, as in `let v: {example} = {ty}.new()`");
                self.add(i, |d| d.help(help));
                Ty::Error
            }
        }
    }

    /// `Box.new(x)`: the heap comes from the context, as for `List.new()`,
    /// and the value's type from `x` (SPEC F.13). With `exhausted =
    /// error`, the result is `Result<Box<T, in h>, OutOfMemory<T>>`.
    fn box_new(&mut self, span: Span, name: &Ident, args: &[Arg], expected: Option<&Ty>) -> Ty {
        if name.name != "new" {
            let i = self.error(
                name.span,
                "E0204",
                format!("`Box` has no function `{}`", name.name),
                "unknown function",
            );
            self.add(i, |d| d.note("its only associated function is `Box.new(value)`"));
            self.skip_args(args);
            return Ty::Error;
        }
        let wanted = match expected.map(|t| self.shallow(t)) {
            Some(Ty::Box(x, h)) => Some((*x, h)),
            Some(Ty::Result(ok, _)) => match self.shallow(&ok) {
                Ty::Box(x, h) if self.types.heaps.get(&h) == Some(&crate::Exhausted::Error) => Some((*x, h)),
                _ => None,
            },
            Some(Ty::Error) => {
                self.skip_args(args);
                return Ty::Error;
            }
            _ => None,
        };
        let Some((inner, h)) = wanted else {
            let i = self.error(
                span,
                "E0201",
                "the heap of `Box.new(...)` isn't known here".into(),
                "the type isn't known",
            );
            self.add(i, |d| {
                d.help("write the type on the binding, as in `let b: Box<Reading, in main> = Box.new(r)`")
            });
            self.skip_args(args);
            return Ty::Error;
        };
        // A `dyn` box takes any value: the coercion that follows checks
        // its type implements the trait.
        let inner = match self.shallow(&inner) {
            Ty::Dyn(_) => self.new_var(VarKind::Any),
            t => t,
        };
        self.arguments(span, "Box.new", &[("value".into(), inner.clone())], args);
        let boxed = Ty::Box(Box::new(inner.clone()), h.clone());
        if self.types.heaps.get(&h) == Some(&crate::Exhausted::Error) {
            Ty::Result(Box::new(boxed), Box::new(Ty::OutOfMemory(Box::new(inner))))
        } else {
            boxed
        }
    }

    /// `Slot.new(x)`: the trait and size come from the context, as for
    /// `Box.new`, and `x` is any value whose type implements the trait
    /// (SPEC F.15). The memory analysis checks it fits.
    fn slot_new(&mut self, span: Span, name: &Ident, args: &[Arg], expected: Option<&Ty>) -> Ty {
        if name.name != "new" {
            let i = self.error(
                name.span,
                "E0204",
                format!("`Slot` has no function `{}`", name.name),
                "unknown function",
            );
            self.add(i, |d| d.note("its only associated function is `Slot.new(value)`"));
            self.skip_args(args);
            return Ty::Error;
        }
        let slot = match expected.map(|t| self.shallow(t)) {
            Some(t @ Ty::Slot(..)) => t,
            Some(Ty::Error) => {
                self.skip_args(args);
                return Ty::Error;
            }
            _ => {
                let i = self.error(
                    span,
                    "E0201",
                    "the trait and size of `Slot.new(...)` aren't known here".into(),
                    "the type isn't known",
                );
                self.add(i, |d| {
                    d.help("write the type on the binding, as in `let s: Slot<dyn Sensor, 64> = Slot.new(t)`")
                });
                self.skip_args(args);
                return Ty::Error;
            }
        };
        let Ty::Slot(inner, _) = &slot else { unreachable!() };
        let Ty::Dyn(tr) = **inner else {
            self.skip_args(args);
            return Ty::Error;
        };
        let [Arg { name: None, value }] = args else {
            self.error(
                span,
                "E0202",
                "`Slot.new` takes one value".into(),
                "needs one value",
            );
            self.skip_args(args);
            return Ty::Error;
        };
        let t = self.expr(value, None);
        let t = self.shallow(&t);
        if let Ty::Param { name: p, .. } = &t {
            let i = self.error(
                value.span,
                "E0190",
                format!("a value of type parameter `{p}` can't go in a slot yet"),
                "its size isn't known here",
            );
            self.add(i, |d| {
                d.help("make the slot where the type is known, and pass the slot")
            });
            return slot;
        }
        self.coerce_dyn(value, &t, &slot, &t, tr);
        self.slots
            .push((super::key(self.file, span), super::key(self.file, value.span)));
        slot
    }

    /// `Type.name(args)`.
    fn associated(&mut self, span: Span, t: &Ty, prefix: &str, name: &Ident, args: &[Arg]) -> Ty {
        // `SensorFault.Implausible(t)`.
        if self.enum_variants(t).is_some() && self.user_method(t, &name.name).is_none() {
            return self.variant_value(span, t, prefix, name, Some(args));
        }
        let full = format!("{prefix}.{}", name.name);
        match (t, name.name.as_str()) {
            (Ty::Quantity(units::QuantityKind::Volt), "from_counts") => {
                let params = [
                    ("raw", Ty::Int(IntTy::U16)),
                    ("full_scale", t.clone()),
                    ("bits", Ty::Int(IntTy::U8)),
                ];
                let params: Vec<(String, Ty)> =
                    params.iter().map(|(n, t)| (n.to_string(), t.clone())).collect();
                self.arguments(span, &full, &params, args);
                return t.clone();
            }
            // `Housekeeping.decode(bytes)` (SPEC 3.10).
            (Ty::Adt(id, _), "decode")
                if self.res.def(*id).kind == DefKind::Packet && self.user_method(t, "decode").is_none() =>
            {
                let bytes = Ty::Ref {
                    mutable: false,
                    inner: Box::new(Ty::Slice(Box::new(Ty::Int(IntTy::U8)))),
                };
                self.arguments(span, &full, &[("bytes".into(), bytes)], args);
                return Ty::Result(Box::new(t.clone()), Box::new(Ty::Std(StdEnum::DecodeError)));
            }
            (Ty::Int(_) | Ty::Range { .. }, "try_from" | "clamp") => {
                self.integer_argument(span, &full, args);
                return if name.name == "clamp" {
                    t.clone()
                } else {
                    Ty::Result(Box::new(t.clone()), Box::new(Ty::Std(StdEnum::RangeError)))
                };
            }
            _ => {}
        }
        if let Some(d) = self.user_method(t, &name.name) {
            let Some(ItemSig::Fn(sig)) = self.types.items.get(&d) else {
                self.skip_args(args);
                return Ty::Error;
            };
            let sig = sig.clone();
            let recv = sig.self_param;
            let (params, ret) = self.instantiate(span, &name.name, &sig, Some(t));
            self.calls.push((super::key(self.file, span), d));
            self.async_call(span, d);
            self.private(name, d);
            if recv.is_some() {
                let shown = self.show(t);
                let i = self.error(
                    name.span,
                    "E0204",
                    format!(
                        "`{}` is a method of `{shown}`, not an associated function",
                        name.name
                    ),
                    "needs a value",
                );
                let n = name.name.clone();
                self.add(i, |d| {
                    d.help(format!("call it on a `{shown}` value: `x.{n}(...)`"))
                });
            }
            self.arguments(span, &full, &params, args);
            return ret;
        }
        // `T.default()`, `Int32.default()`, and a struct's derived one
        // (SPEC F.7). An `impl Default` is a user method, above.
        if name.name == "default" {
            self.arguments(span, &full, &[], args);
            self.require(name.span, t, crate::attrs::Trait::Default, "`default` needs");
            return t.clone();
        }
        let shown = self.show(t);
        let i = self.error(
            name.span,
            "E0204",
            format!("`{shown}` has no function `{}`", name.name),
            "unknown function",
        );
        let names = self.associated_names(t);
        if !names.is_empty() {
            let l = list(&names);
            self.add(i, |d| d.note(format!("its associated functions are {l}")));
        }
        self.bound_help(i, t, &name.name);
        self.skip_args(args);
        Ty::Error
    }

    /// For a function a type parameter doesn't have: the traits that
    /// declare it, to add as a bound.
    fn bound_help(&mut self, i: usize, t: &Ty, f: &str) {
        let Ty::Param { name: p, .. } = t else { return };
        let traits: Vec<String> = self
            .res
            .defs
            .iter()
            .enumerate()
            .filter(|(_, d)| d.kind == DefKind::Trait)
            .filter(|(i, _)| {
                self.res
                    .methods
                    .get(&DefId(*i as u32))
                    .is_some_and(|ms| ms.iter().any(|&m| self.res.def(m).name == f))
            })
            .map(|(_, d)| d.name.clone())
            .collect();
        let help = match traits.as_slice() {
            [] => format!(
                "a type parameter has the functions of the traits it's bounded by, as in `{p}: Shape`"
            ),
            [t] => format!("`{t}` declares `{f}`: add it to `{p}`'s bounds, as in `{p}: {t}`"),
            ts => format!(
                "add one of the traits that declare `{f}` to `{p}`'s bounds: {}",
                list(ts)
            ),
        };
        self.add(i, |d| d.help(help));
    }

    /// `T.try_from(x)` and `T.clamp(x)` take any integer.
    fn integer_argument(&mut self, span: Span, full: &str, args: &[Arg]) {
        let [Arg { name: None, value }] = args else {
            self.error(
                span,
                "E0202",
                format!("`{full}` takes one integer"),
                "needs one value",
            );
            self.skip_args(args);
            return;
        };
        let t = self.expr(value, None);
        match self.shallow(&t) {
            Ty::Int(_) | Ty::Range { .. } | Ty::Error | Ty::Never => {}
            v @ Ty::Var(_, VarKind::Int) => self.default_var(&v),
            other => {
                let shown = self.show(&other);
                self.error(
                    value.span,
                    "E0201",
                    format!("`{full}` takes an integer, found `{shown}`"),
                    &format!("this is `{shown}`"),
                );
            }
        }
    }

    /// The user's `extend` or `impl` function `name` of a type, or for a
    /// type parameter, its bounds' method.
    fn user_method(&self, t: &Ty, name: &str) -> Option<DefId> {
        if let Ty::Param { index, .. } = t {
            return self
                .bounds
                .get(*index as usize)?
                .iter()
                .filter_map(|b| self.res.methods.get(&b.user()?))
                .flatten()
                .copied()
                .find(|&m| self.res.def(m).name == name);
        }
        // `s.area()` on `&dyn Shape` (SPEC F.12).
        if let Ty::Dyn(tr) = t {
            return self
                .res
                .methods
                .get(tr)?
                .iter()
                .copied()
                .find(|&m| self.res.def(m).name == name);
        }
        let Ty::Adt(owner, _) = t else { return None };
        let own = self
            .res
            .methods
            .get(owner)
            .into_iter()
            .flatten()
            .copied()
            .find(|&m| self.res.def(m).name == name);
        // A default body, from a trait the type implements without the
        // method (SPEC F.5).
        own.or_else(|| {
            self.res
                .impls
                .iter()
                .filter(|i| i.owner == *owner)
                .filter_map(|i| self.res.methods.get(&i.trait_))
                .flatten()
                .copied()
                .find(|&m| self.res.def(m).name == name)
        })
    }

    fn user_functions(&self, t: &Ty, methods: bool) -> Vec<String> {
        let Ty::Adt(owner, _) = t else { return Vec::new() };
        let Some(ms) = self.res.methods.get(owner) else {
            return Vec::new();
        };
        ms.iter()
            .filter(|&&m| matches!(self.types.items.get(&m), Some(ItemSig::Fn(s)) if s.self_param.is_some() == methods))
            .map(|&m| self.res.def(m).name.clone())
            .collect()
    }

    fn associated_names(&self, t: &Ty) -> Vec<String> {
        let mut names = self.user_functions(t, false);
        match t {
            Ty::Quantity(units::QuantityKind::Volt) => names.push("from_counts".into()),
            Ty::Int(_) | Ty::Range { .. } => names.extend(["try_from".into(), "clamp".into()]),
            Ty::Adt(id, _) if self.res.def(*id).kind == DefKind::Packet => names.push("decode".into()),
            _ => {}
        }
        names
    }

    /// Reports a call of a private `extend` function from another module.
    fn private(&mut self, name: &Ident, d: DefId) {
        let def = self.res.def(d);
        if def.is_pub || def.module == self.module {
            return;
        }
        let i = self.error(
            name.span,
            "E0114",
            format!("the function `{}` is private", name.name),
            "private function",
        );
        self.add(i, |d| {
            d.note("functions without `pub` are only visible in their own module")
        });
    }

    // ---- methods on values ----------------------------------------------------------

    /// The built-in methods of a type (Appendix A and B, SPEC 3.10).
    fn builtin_method(&self, t: &Ty, name: &str) -> Option<Method> {
        Builtins {
            types: self.types,
            res: self.res,
        }
        .method(t, name)
    }

    /// The names of a type's built-in methods, for "its methods are".
    fn builtin_names(&self, t: &Ty) -> Vec<&'static str> {
        Builtins {
            types: self.types,
            res: self.res,
        }
        .names(t)
    }

    fn value_method(&mut self, span: Span, receiver: &Expr, rt: &Ty, name: &Ident, args: &[Arg]) -> Ty {
        let mut t = self.shallow(rt);
        while let Ty::Ref { inner: x, .. } | Ty::Owned(x) | Ty::Box(x, _) | Ty::Slot(x, _) = t {
            t = self.shallow(&x);
        }
        match (&t, name.name.as_str()) {
            (Ty::Error | Ty::Never | Ty::Var(_, VarKind::Any), _) => {
                self.skip_args(args);
                return Ty::Error;
            }
            (Ty::Endpoint { rx, channel }, _) => {
                let (rx, channel) = (*rx, (**channel).clone());
                if let Some(t) = self.endpoint_method(span, receiver, rx, &channel, name, args) {
                    return t;
                }
            }
            // Reply slots (SPEC E.22): a ticket is a `UInt64`.
            (Ty::PerCore(r), "reserve" | "answer" | "wait") if matches!(**r, Ty::Replies(..)) => {
                let Ty::Replies(elem, _) = &**r else {
                    unreachable!()
                };
                let elem = (**elem).clone();
                let ticket = ("ticket".to_string(), Ty::Int(IntTy::U64));
                return match name.name.as_str() {
                    "reserve" => {
                        self.arguments(span, "reserve", &[], args);
                        Ty::Option(Box::new(Ty::Int(IntTy::U64)))
                    }
                    "answer" => {
                        self.arguments(span, "answer", &[ticket, ("value".to_string(), elem)], args);
                        Ty::Bool
                    }
                    _ => {
                        self.awaited(span, "`wait(ticket)` on reply slots");
                        self.arguments(span, "wait", &[ticket], args);
                        elem
                    }
                };
            }
            (Ty::Result(v, _) | Ty::Option(v), "or_raise") => {
                let v = (**v).clone();
                match args {
                    [Arg { name: None, value }] => {
                        let f = self.expr(value, None);
                        self.fault_value(value, &f, "`or_raise`");
                    }
                    _ => {
                        self.error(
                            span,
                            "E0202",
                            "`or_raise` takes one fault value".into(),
                            "needs one value",
                        );
                        self.skip_args(args);
                    }
                }
                return v;
            }
            (Ty::Quantity(q), "value_in") => return self.value_in(span, *q, args),
            (Ty::Scope, "spawn") => return self.spawn(span, args),
            (Ty::Array(x, _) | Ty::Slice(x) | Ty::Vec(x, _) | Ty::Ring(x, _) | Ty::List(x, _), "iter") => {
                let x = (**x).clone();
                self.arguments(span, "iter", &[], args);
                return Ty::Iter(Box::new(self.iter_elem(x)));
            }
            (Ty::Map(k, v, _), "iter") => {
                let x = Ty::Tuple(vec![(**k).clone(), (**v).clone()]);
                self.arguments(span, "iter", &[], args);
                return Ty::Iter(Box::new(self.iter_elem(x)));
            }
            (Ty::Float(_) | Ty::Var(_, VarKind::Float), "round" | "floor" | "ceil") => {
                self.arguments(span, &name.name, &[], args);
                return Ty::Int(IntTy::I32);
            }
            (Ty::Float(_) | Ty::Var(_, VarKind::Float), "abs" | "sqrt" | "sin" | "cos") => {
                self.arguments(span, &name.name, &[], args);
                return t.clone();
            }
            _ => {}
        }
        let m = match self.user_method(&t, &name.name) {
            Some(d) => {
                let Some(ItemSig::Fn(sig)) = self.types.items.get(&d) else {
                    self.skip_args(args);
                    return Ty::Error;
                };
                let sig = sig.clone();
                // Through a trait object, only what a vtable can hold.
                if let Ty::Dyn(tr) = t
                    && !crate::traits::dispatchable(&sig)
                {
                    let trait_ = self.res.def(tr).name.clone();
                    let i = self.error(
                        name.span,
                        "E0204",
                        format!("`{}` can't be called on `dyn {trait_}`", name.name),
                        "not through a trait object",
                    );
                    self.add(i, |d| {
                        d.note("a method called through `dyn` takes `&self` or `&var self`, isn't async, and has no type parameters, `Self` or associated types in the rest of its signature")
                            .help("call it on the type itself, or through a generic function with a bound")
                    });
                    self.skip_args(args);
                    return Ty::Error;
                }
                self.calls.push((super::key(self.file, span), d));
                self.async_call(span, d);
                self.private(name, d);
                let Some(p) = sig.self_param else {
                    let shown = self.show(&t);
                    let i = self.error(
                        name.span,
                        "E0204",
                        format!(
                            "`{}` is an associated function of `{shown}`, not a method",
                            name.name
                        ),
                        "not a method",
                    );
                    let n = name.name.clone();
                    self.add(i, |d| d.help(format!("call it on the type: `{shown}.{n}(...)`")));
                    let (params, ret) = self.instantiate(span, &name.name, &sig, Some(&t));
                    self.arguments(span, &name.name, &params, args);
                    return ret;
                };
                let (params, ret) = self.instantiate(span, &name.name, &sig, Some(&t));
                Method {
                    recv: p.into(),
                    params,
                    ret,
                }
            }
            None => match self.builtin_method(&t, &name.name) {
                Some(m) => m,
                None => {
                    let shown = self.show(&t);
                    let i = self.error(
                        name.span,
                        "E0204",
                        format!("`{shown}` has no method `{}`", name.name),
                        "unknown method",
                    );
                    let mut names = self.user_functions(&t, true);
                    names.extend(self.builtin_names(&t).iter().map(|n| n.to_string()));
                    if !names.is_empty() {
                        let l = list(&names);
                        self.add(i, |d| d.note(format!("its methods are {l}")));
                    }
                    self.bound_help(i, &t, &name.name);
                    self.skip_args(args);
                    return Ty::Error;
                }
            },
        };
        if let (Ty::Vec(x, _) | Ty::List(x, _) | Ty::Map(_, x, _), "get") = (&t, name.name.as_str()) {
            self.require(name.span, x, crate::attrs::Trait::Copy, "`get` needs");
        }
        // A map's key is hashed and compared.
        if let Ty::Map(k, ..) = &t
            && matches!(name.name.as_str(), "insert" | "get" | "remove" | "contains_key")
            && self.require(name.span, k, crate::attrs::Trait::Hash, "a `HashMap` key needs")
        {
            self.require(name.span, k, crate::attrs::Trait::Eq, "a `HashMap` key needs");
        }
        if m.recv == Recv::Value {
            self.consumes.push(super::key(self.file, span));
        }
        if m.recv == Recv::RefVar {
            self.mutates.push(super::key(self.file, span));
            self.mutable_receiver(receiver, rt, &name.name);
        }
        if let (Ty::TaskGroup(_), "spawn") = (&t, name.name.as_str()) {
            self.spawn_call(span, args);
            return m.ret;
        }
        // `t.write("...")` takes a format string, as `log` does.
        if let (Ty::Text(_), "write") = (&t, name.name.as_str()) {
            match args {
                [Arg { name: None, value }] if matches!(strip(value).kind, ExprKind::Str(_)) => {
                    self.log_format(strip(value).span);
                }
                _ => {
                    self.error(
                        span,
                        "E0202",
                        "`write` takes one string literal".into(),
                        "needs a string literal",
                    );
                    self.skip_args(args);
                }
            }
            return m.ret;
        }
        self.arguments(span, &name.name, &m.params, args);
        m.ret
    }

    /// The argument of `group.spawn(f(args))` (SPEC E.19): one call of an
    /// `async fn` that returns `()` and takes no references, not awaited,
    /// in a native program. `E0213` otherwise.
    fn spawn_call(&mut self, span: Span, args: &[Arg]) {
        if let Some(p) = crate::attrs::program_profile(self.program)
            && p != crate::attrs::Profile::Native
        {
            let i = self.error(
                span,
                "E1203",
                format!(
                    "`spawn` is for native programs, but the program's profile is `{}`",
                    p.name()
                ),
                "starting tasks while the program runs needs an operating system",
            );
            self.add(i, |d| d.help("use `@profile(native)` on the system"));
        }
        let call = match args {
            [Arg { name: None, value }] => strip(value),
            _ => {
                let i = self.error(
                    span,
                    "E0213",
                    "`spawn` takes one call of an async function".into(),
                    "here",
                );
                self.add(i, |d| {
                    d.help("write the call without `.await`, as in `group.spawn(serve(conn))`")
                });
                // Checked as spawned calls, so they aren't also "not awaited".
                for a in args {
                    let at = strip(&a.value).span;
                    self.awaited = Some(at);
                    self.expr(&a.value, None);
                    if self.awaited == Some(at) {
                        self.awaited = None;
                    }
                }
                return;
            }
        };
        let sig = match &call.kind {
            ExprKind::Call { callee, .. } => match self.target(callee) {
                Some(Res::Def(d)) => match self.types.items.get(&d) {
                    Some(ItemSig::Fn(s)) if s.is_async => Some(s.clone()),
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        };
        let Some(sig) = sig else {
            let i = self.error(
                call.span,
                "E0213",
                "`spawn` takes a call of an async function".into(),
                "not a call of an `async fn`",
            );
            self.add(i, |d| {
                d.note("the call starts as a task of its own, so it must be one that can wait")
                    .help("declare the function with `async fn`, and pass `spawn` a call of it without `.await`")
            });
            self.expr(call, None);
            return;
        };
        // Not awaited: it runs as a task of its own.
        self.awaited = Some(call.span);
        let t = self.expr(call, None);
        if self.awaited == Some(call.span) {
            self.awaited = None;
        }
        if !matches!(self.shallow(&t), Ty::Error) && self.shallow(&t) != Ty::unit() {
            let shown = self.show(&t);
            let i = self.error(
                call.span,
                "E0213",
                format!("a spawned call can't return a value, and this one returns `{shown}`"),
                "returns a value",
            );
            self.add(i, |d| {
                d.note("nothing waits for a spawned task, so nothing could read its result")
            });
        }
        for (name, ty) in &sig.params {
            if borrows(ty) {
                let shown = self.show(ty);
                let i = self.error(
                    call.span,
                    "E0213",
                    format!("a spawned call can't take a reference, and `{name}` is `{shown}`"),
                    "takes a reference",
                );
                self.add(i, |d| {
                    d.note("the arguments move into the new task, which may outlive what they borrow")
                        .help("pass the value itself")
                });
            }
        }
    }

    /// A `&var self` method borrows its receiver mutably (SPEC 9.2).
    fn mutable_receiver(&mut self, receiver: &Expr, rt: &Ty, name: &str) {
        let verb = format!("call `{name}`, which takes `&var self`, on");
        match self.shallow(rt) {
            Ty::Ref { mutable: true, .. } | Ty::Error => {}
            Ty::Ref { mutable: false, .. } => {
                let shown = self.show(rt);
                let i = self.error(
                    receiver.span,
                    "E0305",
                    format!("cannot {verb} this: it's behind a `&` borrow"),
                    &format!("this is `{shown}`"),
                );
                self.add(i, |d| d.help("borrow it with `&var` instead"));
            }
            _ => self.mutable_place(receiver, &verb),
        }
    }

    /// `q.value_in(unit)`.
    fn value_in(&mut self, span: Span, q: units::QuantityKind, args: &[Arg]) -> Ty {
        let unit = match args {
            [Arg { name: None, value }] => match &strip(value).kind {
                ExprKind::Name(id) if self.res.get(self.file, id.span).is_none() => {
                    units::lookup(&id.name).map(|u| (u, value.span))
                }
                _ => None,
            },
            _ => None,
        };
        let Some((unit, at)) = unit else {
            let example = units::UNITS
                .iter()
                .find(|u| u.kind == q)
                .map_or("V", |u| u.symbol);
            let i = self.error(
                span,
                "E0201",
                "`value_in` takes a unit symbol".into(),
                "needs a unit",
            );
            self.add(i, |d| {
                d.help(format!("write the unit, as in `value_in({example})`"))
            });
            self.skip_args(args);
            return Ty::Float(FloatTy::F32);
        };
        if unit.kind != q {
            self.error(
                at,
                "E0201",
                format!(
                    "`{}` is a unit of `{}`, not `{}`",
                    unit.symbol,
                    unit.kind.name(),
                    q.name()
                ),
                &format!("a `{}` unit", unit.kind.name()),
            );
        }
        Ty::Float(FloatTy::F32)
    }
}

/// The language's built-in methods, which the checker and editors' hovers
/// both look up.
pub struct Builtins<'a> {
    pub types: &'a crate::Types,
    pub res: &'a aether_resolve::Resolution,
}

impl Builtins<'_> {
    fn simsat(&self, name: &str) -> Ty {
        self.res
            .defs
            .iter()
            .position(|d| d.kind == DefKind::Builtin(BuiltinItemKind::Type) && d.name == name)
            .map_or(Ty::Error, |i| Ty::Builtin(DefId(i as u32)))
    }

    /// The built-in methods of a type (Appendix A and B, SPEC 3.10).
    fn method(&self, t: &Ty, name: &str) -> Option<Method> {
        let unit = Ty::unit();
        Some(match (t, name) {
            // Asking an option or a result which it holds (SPEC 4).
            (Ty::Option(_), "is_some" | "is_none") | (Ty::Result(..), "is_ok" | "is_err") => {
                method(Recv::Ref, &[], Ty::Bool)
            }
            // The value, or `default` in its place.
            (Ty::Option(x) | Ty::Result(x, _), "unwrap_or") => {
                method(Recv::Value, &[("default", (**x).clone())], (**x).clone())
            }
            (Ty::Vec(x, _), "push") => method(
                Recv::RefVar,
                &[("x", (**x).clone())],
                Ty::Result(Box::new(Ty::unit()), Box::new(Ty::Full(x.clone()))),
            ),
            (Ty::Vec(x, _), "get") => {
                method(Recv::Ref, &[("i", Ty::Int(IntTy::Size))], Ty::Option(x.clone()))
            }
            (Ty::Ring(x, _), "push_overwrite") => method(Recv::RefVar, &[("x", (**x).clone())], unit),
            // With `exhausted = error`, the value comes back when the heap
            // is full (SPEC E.4).
            (Ty::List(x, h), "push") => {
                let ret = if self.types.heaps.get(h) == Some(&crate::Exhausted::Error) {
                    Ty::Result(Box::new(Ty::unit()), Box::new(Ty::OutOfMemory(x.clone())))
                } else {
                    unit
                };
                method(Recv::RefVar, &[("x", (**x).clone())], ret)
            }
            (Ty::List(..), "len") => method(Recv::Ref, &[], Ty::Int(IntTy::Size)),
            (Ty::Array(..) | Ty::Slice(_), "len") => method(Recv::Ref, &[], Ty::Int(IntTy::Size)),
            (Ty::List(..) | Ty::Map(..), "clear") => method(Recv::RefVar, &[], unit),
            // Growing a text works as growing a list, with nothing to give
            // back but `()` (SPEC E.5).
            (Ty::Text(h), "write" | "push_str" | "push") => {
                let ret = if self.types.heaps.get(h) == Some(&crate::Exhausted::Error) {
                    Ty::Result(
                        Box::new(Ty::unit()),
                        Box::new(Ty::OutOfMemory(Box::new(Ty::unit()))),
                    )
                } else {
                    unit.clone()
                };
                let params: &[(&str, Ty)] = match name {
                    "push_str" => &[("s", Ty::Str)],
                    "push" => &[("c", Ty::Char)],
                    // The format string is checked separately.
                    _ => &[],
                };
                method(Recv::RefVar, params, ret)
            }
            (Ty::Text(_), "len") => method(Recv::Ref, &[], Ty::Int(IntTy::Size)),
            // With `exhausted = error`, the entry comes back when the heap
            // is full (SPEC E.6).
            (Ty::Map(k, v, h), "insert") => {
                let old = Ty::Option(v.clone());
                let ret = if self.types.heaps.get(h) == Some(&crate::Exhausted::Error) {
                    let entry = Ty::Tuple(vec![(**k).clone(), (**v).clone()]);
                    Ty::Result(Box::new(old), Box::new(Ty::OutOfMemory(Box::new(entry))))
                } else {
                    old
                };
                method(
                    Recv::RefVar,
                    &[("key", (**k).clone()), ("value", (**v).clone())],
                    ret,
                )
            }
            (Ty::Map(k, v, _), "get" | "remove" | "contains_key") => {
                let key = Ty::Ref {
                    mutable: false,
                    inner: k.clone(),
                };
                let (recv, ret) = match name {
                    "contains_key" => (Recv::Ref, Ty::Bool),
                    "get" => (Recv::Ref, Ty::Option(v.clone())),
                    _ => (Recv::RefVar, Ty::Option(v.clone())),
                };
                method(recv, &[("key", key)], ret)
            }
            (Ty::Map(..), "len") => method(Recv::Ref, &[], Ty::Int(IntTy::Size)),
            // Its argument, a call of an async function, is checked by
            // `spawn_call` (SPEC E.19).
            (Ty::TaskGroup(_), "spawn") => method(Recv::RefVar, &[], Ty::Bool),
            (Ty::TaskGroup(_), "len") => method(Recv::Ref, &[], Ty::Int(IntTy::Size)),
            // A core's channel of a `PerCore` (SPEC E.21).
            (Ty::PerCore(c), "mine") if matches!(**c, Ty::Channel { .. }) => {
                method(Recv::Ref, &[], (**c).clone())
            }
            (Ty::PerCore(c), "of") if matches!(**c, Ty::Channel { .. }) => {
                method(Recv::Ref, &[("core", Ty::Int(IntTy::Size))], (**c).clone())
            }
            (Ty::PerCore(_), "count") | (Ty::Executor, "count") | (Ty::Executor, "id") => {
                method(Recv::Ref, &[], Ty::Int(IntTy::Size))
            }
            (Ty::Text(_), "clear") => method(Recv::RefVar, &[], unit),
            (Ty::List(x, _), "pop") => method(Recv::RefVar, &[], Ty::Option(x.clone())),
            (Ty::List(x, _), "get") => {
                method(Recv::Ref, &[("i", Ty::Int(IntTy::Size))], Ty::Option(x.clone()))
            }
            (Ty::Vec(_, n) | Ty::Ring(_, n), "len") => method(
                Recv::Ref,
                &[],
                Ty::Range {
                    base: IntTy::Size,
                    lo: Const::Value(0),
                    hi: n.clone(),
                    inclusive: true,
                },
            ),
            (Ty::Pool(x, _), "take") => method(
                Recv::Ref,
                &[("init", (**x).clone())],
                Ty::Option(Box::new(Ty::Owned(x.clone()))),
            ),
            (Ty::Adt(id, _), "encode") if self.res.def(*id).kind == DefKind::Packet => method(
                Recv::Ref,
                &[(
                    "buf",
                    Ty::Ref {
                        mutable: true,
                        inner: Box::new(Ty::Slice(Box::new(Ty::Int(IntTy::U8)))),
                    },
                )],
                Ty::Result(
                    Box::new(Ty::Int(IntTy::Size)),
                    Box::new(Ty::Std(StdEnum::EncodeError)),
                ),
            ),
            (Ty::Builtin(id), _) => match (self.res.def(*id).name.as_str(), name) {
                ("Adc", "read") => method(
                    Recv::RefVar,
                    &[(
                        "ch",
                        Ty::Range {
                            base: IntTy::U8,
                            lo: Const::Value(0),
                            hi: Const::Value(19),
                            inclusive: false,
                        },
                    )],
                    Ty::Result(Box::new(Ty::Int(IntTy::U16)), Box::new(self.simsat("AdcError"))),
                ),
                ("Uart", "read") => method(
                    Recv::RefVar,
                    &[(
                        "buf",
                        Ty::Ref {
                            mutable: true,
                            inner: Box::new(Ty::Slice(Box::new(Ty::Int(IntTy::U8)))),
                        },
                    )],
                    Ty::Result(Box::new(Ty::Int(IntTy::Size)), Box::new(self.simsat("UartError"))),
                ),
                ("Uart", "write") => method(
                    Recv::RefVar,
                    &[(
                        "bytes",
                        Ty::Ref {
                            mutable: false,
                            inner: Box::new(Ty::Slice(Box::new(Ty::Int(IntTy::U8)))),
                        },
                    )],
                    Ty::Result(Box::new(Ty::unit()), Box::new(self.simsat("UartError"))),
                ),
                ("Pin", "into_output") => method(Recv::Value, &[], self.simsat("OutputPin")),
                ("OutputPin", "set_high" | "set_low" | "toggle") => method(Recv::RefVar, &[], unit),
                _ => return None,
            },
            _ => return None,
        })
    }

    /// The names of a type's built-in methods, for "its methods are" and
    /// completion.
    pub fn names(&self, t: &Ty) -> Vec<&'static str> {
        match t {
            Ty::Vec(..) => vec!["push", "len", "get", "iter"],
            Ty::List(..) => vec!["push", "pop", "len", "get", "clear", "iter"],
            Ty::Text(_) => vec!["write", "push_str", "push", "len", "clear"],
            Ty::Map(..) => vec!["insert", "get", "contains_key", "remove", "len", "clear", "iter"],
            Ty::TaskGroup(_) => vec!["spawn", "len"],
            Ty::PerCore(c) if matches!(**c, Ty::Replies(..)) => vec!["reserve", "answer", "wait", "count"],
            Ty::PerCore(_) => vec!["mine", "of", "count"],
            Ty::Executor => vec!["id", "count"],
            Ty::Ring(..) => vec!["push_overwrite", "len", "iter"],
            Ty::Array(..) | Ty::Slice(_) => vec!["len", "iter"],
            Ty::Iter(_) => super::iter::METHODS.to_vec(),
            Ty::Quantity(_) => vec!["value_in"],
            Ty::Scope => vec!["spawn"],
            Ty::Float(_) => vec!["round", "floor", "ceil", "abs", "sqrt", "sin", "cos"],
            Ty::Adt(id, _) if self.res.def(*id).kind == DefKind::Packet => vec!["encode"],
            Ty::Result(..) => vec!["is_ok", "is_err", "unwrap_or", "or_raise"],
            Ty::Option(_) => vec!["is_some", "is_none", "unwrap_or", "or_raise"],
            Ty::Pool(..) => vec!["take"],
            Ty::Endpoint { rx: false, .. } => vec!["send", "try_send"],
            Ty::Endpoint { rx: true, .. } => vec!["recv", "try_recv", "drain", "take"],
            Ty::Builtin(id) => match self.res.def(*id).name.as_str() {
                "Adc" => vec!["read"],
                "Uart" => vec!["read", "write"],
                "Pin" => vec!["into_output"],
                "OutputPin" => vec!["set_high", "set_low", "toggle"],
                _ => vec![],
            },
            _ => vec![],
        }
    }

    /// The board the program imports, as a type: what `board` is.
    pub fn board(&self) -> Option<Ty> {
        aether_resolve::builtins::BOARDS.iter().find_map(|b| {
            self.res
                .defs
                .iter()
                .position(|d| d.kind == DefKind::Builtin(BuiltinItemKind::Type) && d.name == *b)
                .map(|i| Ty::Builtin(DefId(i as u32)))
        })
    }

    /// A board's peripherals, or a `Gpio`'s pins, with their types'
    /// names: for editors' completion.
    pub fn peripherals(&self, t: &Ty) -> Vec<(String, &'static str)> {
        let Ty::Builtin(id) = t else { return Vec::new() };
        let name = self.res.def(*id).name.as_str();
        let board = aether_resolve::builtins::BOARDS
            .iter()
            .copied()
            .find(|b| {
                self.res
                    .defs
                    .iter()
                    .any(|d| d.kind == DefKind::Builtin(BuiltinItemKind::Type) && d.name == *b)
            })
            .unwrap_or("SimSat");
        if name == "Gpio" {
            return match board {
                "ShrikeLite" => (0..30).map(|i| (format!("gpio{i}"), "Pin")).collect(),
                _ => ["pa", "pb"]
                    .iter()
                    .flat_map(|p| (0..16).map(move |i| (format!("{p}{i}"), "Pin")))
                    .collect(),
            };
        }
        if name != board {
            return Vec::new();
        }
        board_fields(board)
            .0
            .iter()
            .map(|(f, t)| (f.to_string(), *t))
            .collect()
    }

    /// A built-in method's signature as it would be declared, for a hover:
    /// `fn push(&var self, x: Int32) -> Result<(), Full<Int32>>`.
    pub fn signature(&self, t: &Ty, name: &str) -> Option<String> {
        let m = self.method(t, name)?;
        let recv = match m.recv {
            Recv::Value => "self",
            Recv::Ref => "&self",
            Recv::RefVar => "&var self",
        };
        let mut params = vec![recv.to_string()];
        params.extend(
            m.params
                .iter()
                .map(|(n, t)| format!("{n}: {}", t.display(self.res))),
        );
        let ret = if m.ret == Ty::unit() {
            String::new()
        } else {
            format!(" -> {}", m.ret.display(self.res))
        };
        Some(format!("fn {name}({}){ret}", params.join(", ")))
    }
}

/// Whether a value of type `t` holds a reference.
fn borrows(t: &Ty) -> bool {
    match t {
        Ty::Ref { .. } | Ty::Slice(_) => true,
        Ty::Tuple(ts) => ts.iter().any(borrows),
        Ty::Array(t, _) | Ty::Option(t) => borrows(t),
        Ty::Result(a, b) => borrows(a) || borrows(b),
        _ => false,
    }
}
