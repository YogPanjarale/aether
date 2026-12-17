//! The representation of types (SPEC.md section 4).

use aether_resolve::{DefId, FileId, Resolution};
use aether_syntax::Span;
use aether_syntax::units::QuantityKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IntTy {
    I8,
    I16,
    I32,
    I64,
    U8,
    U16,
    U32,
    U64,
    Size,
}

impl IntTy {
    pub fn name(self) -> &'static str {
        match self {
            IntTy::I8 => "Int8",
            IntTy::I16 => "Int16",
            IntTy::I32 => "Int32",
            IntTy::I64 => "Int64",
            IntTy::U8 => "UInt8",
            IntTy::U16 => "UInt16",
            IntTy::U32 => "UInt32",
            IntTy::U64 => "UInt64",
            IntTy::Size => "Size",
        }
    }

    pub fn signed(self) -> bool {
        matches!(self, IntTy::I8 | IntTy::I16 | IntTy::I32 | IntTy::I64)
    }

    /// Size in bytes on the host (SPEC 4).
    pub fn bytes(self) -> u32 {
        match self {
            IntTy::I8 | IntTy::U8 => 1,
            IntTy::I16 | IntTy::U16 => 2,
            IntTy::I32 | IntTy::U32 => 4,
            IntTy::I64 | IntTy::U64 | IntTy::Size => 8,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FloatTy {
    F32,
    F64,
}

impl FloatTy {
    pub fn name(self) -> &'static str {
        match self {
            FloatTy::F32 => "Float32",
            FloatTy::F64 => "Float64",
        }
    }
}

/// What growing a collection does when its heap is at its limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Exhausted {
    /// Raise `MemoryFault.Exhausted`.
    Raise,
    /// Return `Err(OutOfMemory)`.
    Error,
}

impl Exhausted {
    pub fn from_name(name: &str) -> Option<Exhausted> {
        match name {
            "raise" => Some(Exhausted::Raise),
            "error" => Some(Exhausted::Error),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Exhausted::Raise => "raise",
            Exhausted::Error => "error",
        }
    }
}

/// A channel's overflow policy (SPEC 7.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Overflow {
    DropOldest,
    Reject,
    Block,
}

impl Overflow {
    pub fn from_name(name: &str) -> Option<Overflow> {
        Some(match name {
            "drop_oldest" => Overflow::DropOldest,
            "reject" => Overflow::Reject,
            "block" => Overflow::Block,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Overflow::DropOldest => "drop_oldest",
            Overflow::Reject => "reject",
            Overflow::Block => "block",
        }
    }
}

/// A constant inside a type: an array length, a capacity or a range bound.
/// Integer literals are read at once; other expressions wait for constant
/// evaluation, keeping where they are and their source text.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Const {
    Value(i128),
    Expr {
        file: FileId,
        span: Span,
        text: String,
    },
    /// A constant parameter, `N` in `[T; N]` inside `fn f<const N: Size>`:
    /// the `index`th of the item's parameters.
    Param {
        index: u32,
        name: String,
    },
    /// A constant parameter's value at a call, still being inferred: the
    /// checker's variable `0`, bound to a `Ty::Value`.
    Var(u32),
}

impl Const {
    pub fn text(&self) -> String {
        match self {
            Const::Value(v) => v.to_string(),
            Const::Expr { text, .. } => text.clone(),
            Const::Param { name, .. } => name.clone(),
            Const::Var(_) => "_".into(),
        }
    }

    /// The constant with each constant parameter replaced by its argument,
    /// a `Ty::Value` (or a variable for one being inferred).
    pub fn subst(&self, args: &[Ty]) -> Const {
        match self {
            Const::Param { index, .. } => match args.get(*index as usize) {
                Some(Ty::Value(c)) => c.clone(),
                Some(Ty::Var(v, _)) => Const::Var(*v),
                _ => self.clone(),
            },
            c => c.clone(),
        }
    }
}

/// The prelude's error enums: `RangeError` from `try_from` (SPEC 5.1),
/// and `EncodeError` and `DecodeError` from a packet's `encode` and
/// `decode` (SPEC 3.10).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StdEnum {
    RangeError,
    EncodeError,
    DecodeError,
}

/// `DecodeError`'s variants, in order (SPEC 3.10).
pub const DECODE_ERROR: [&str; 4] = ["Length", "Header", "Crc", "Range"];

impl StdEnum {
    pub fn name(self) -> &'static str {
        match self {
            StdEnum::RangeError => "RangeError",
            StdEnum::EncodeError => "EncodeError",
            StdEnum::DecodeError => "DecodeError",
        }
    }

    pub fn variants(self) -> &'static [&'static str] {
        match self {
            StdEnum::RangeError => &["OutOfRange"],
            StdEnum::EncodeError => &["Range", "BufferTooSmall"],
            StdEnum::DecodeError => &DECODE_ERROR,
        }
    }
}

/// What a number literal can still become.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VarKind {
    /// An integer literal: any integer or float type.
    Int,
    /// A float literal: any float type.
    Float,
    /// Part of a type that the context hasn't decided yet, such as the
    /// `T` of `None`: any type.
    Any,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Ty {
    Int(IntTy),
    Float(FloatTy),
    Bool,
    Char,
    Str,
    Instant,
    Quantity(QuantityKind),
    /// `()` is the empty tuple.
    Tuple(Vec<Ty>),
    Array(Box<Ty>, Const),
    Slice(Box<Ty>),
    /// `dyn Shape`: any type that implements the trait, only behind a
    /// reference (SPEC F.12).
    Dyn(DefId),
    Ref {
        mutable: bool,
        inner: Box<Ty>,
    },
    Option(Box<Ty>),
    Result(Box<Ty>, Box<Ty>),
    Full(Box<Ty>),
    /// `OutOfMemory(x)`: the value a growing operation on a heap with
    /// `exhausted = error` gives back (SPEC E.4).
    OutOfMemory(Box<Ty>),
    Vec(Box<Ty>, Const),
    Ring(Box<Ty>, Const),
    Channel {
        elem: Box<Ty>,
        capacity: Const,
        overflow: Overflow,
    },
    Pool(Box<Ty>, Const),
    /// `List<T, in h>`: a growable list in heap `h` (SPEC E.4).
    List(Box<Ty>, String),
    /// `Text<in h>`: UTF-8 text in heap `h` (SPEC E.5).
    Text(String),
    /// `HashMap<K, V, in h>` (SPEC E.6).
    Map(Box<Ty>, Box<Ty>, String),
    /// `Heap<limit = 64 MiB, exhausted = raise>`; `limit` is the source
    /// text, and its value is in `Values::heaps`.
    Heap {
        limit: String,
        exhausted: Exhausted,
    },
    Owned(Box<Ty>),
    /// `TaskGroup<capacity = N>`: up to `N` tasks started while the program
    /// runs, by `spawn` (SPEC E.19).
    TaskGroup(Const),
    /// `PerCore<Channel<...>>`: one channel for each core of the system's
    /// executor (SPEC E.21), or `PerCore<Replies<...>>`, reply slots on
    /// each core (SPEC E.22). The argument is a `Ty::Channel` or a
    /// `Ty::Replies`.
    PerCore(Box<Ty>),
    /// `Replies<T, slots = N>`: `N` reply slots, each for one answer of
    /// type `T`, only inside `PerCore` (SPEC E.22).
    Replies(Box<Ty>, Const),
    /// A system's `ThreadPerCore` executor, as a value: `cores.id()`.
    Executor,
    /// `Box<T, in h>`: one value in heap `h`, or a `dyn Trait` (SPEC F.13).
    Box(Box<Ty>, String),
    /// `Slot<dyn Trait, N>`: a trait object stored in `N` bytes, with no
    /// heap (SPEC F.15). The first argument is always a `Ty::Dyn`.
    Slot(Box<Ty>, Const),
    /// `ch.tx` (`rx: false`) or `ch.rx` of a channel; `channel` is the
    /// `Channel` type (SPEC 7.2).
    Endpoint {
        rx: bool,
        channel: Box<Ty>,
    },
    /// What `ch.rx.drain()` gives: iterated with `for`, it yields `T`.
    Drain(Box<Ty>),
    /// The `s` of `thread.scope(|s| ...)` (SPEC F.11): spawns threads
    /// that end with the scope.
    Scope,
    /// An iterator yielding `T` (SPEC F.10): what `xs.iter()`, a range
    /// and each adapter give. It exists only within a chain that ends in a
    /// consumer or a `for` loop.
    Iter(Box<Ty>),
    /// `UInt8 range 0..19`
    Range {
        base: IntTy,
        lo: Const,
        hi: Const,
        inclusive: bool,
    },
    /// `fn(A, B) -> R` (SPEC F.9): a function, or a closure that captures
    /// nothing. Behind `&` (`&fn(A) -> R`), any closure, which may borrow
    /// the variables it uses.
    Fn {
        params: Vec<Ty>,
        ret: Box<Ty>,
    },
    /// A user struct, enum, packet, device or board, with its type
    /// arguments if it's generic (`Pair<Int32, Str>`), in the order of its
    /// type parameters. Its fields' types refer to those as `Ty::Param`.
    Adt(DefId, Vec<Ty>),
    /// A peripheral type from a standard module (`Adc`, `Pin`, ...).
    Builtin(DefId),
    /// `RangeError` or `EncodeError`.
    Std(StdEnum),
    /// The type of `return`, `raise` and other expressions that never
    /// finish.
    Never,
    /// A number literal's type while it waits for its context to decide
    /// it (SPEC 5.1). Only the body checker makes these, and it replaces
    /// them all before it finishes.
    Var(u32, VarKind),
    /// A constant argument among a generic item's type arguments: the `3`
    /// of `Buf<Int32, 3>`, or the inferred `N` of a call.
    Value(Const),
    /// A generic function's `index`th type parameter, inside its
    /// signature and body. A call replaces it ([`Ty::subst`]).
    Param {
        index: u32,
        name: String,
    },
    /// The type of something that already has an error. It's compatible
    /// with everything, so one mistake gives one diagnostic (SPEC 12.1).
    Error,
}

impl Ty {
    pub fn unit() -> Ty {
        Ty::Tuple(Vec::new())
    }

    pub fn is_error(&self) -> bool {
        matches!(self, Ty::Error)
    }

    /// Shows the type as it's written in source.
    pub fn display(&self, res: &Resolution) -> String {
        let show = |t: &Ty| t.display(res);
        match self {
            Ty::Int(i) => i.name().into(),
            Ty::Float(f) => f.name().into(),
            Ty::Bool => "Bool".into(),
            Ty::Char => "Char".into(),
            Ty::Str => "Str".into(),
            Ty::Instant => "Instant".into(),
            Ty::Scope => "thread.Scope".into(),
            Ty::Dyn(t) => format!("dyn {}", res.def(*t).name),
            Ty::Quantity(q) => q.name().into(),
            Ty::Tuple(ts) if ts.len() == 1 => format!("({},)", show(&ts[0])),
            Ty::Tuple(ts) => format!("({})", ts.iter().map(show).collect::<Vec<_>>().join(", ")),
            Ty::Array(t, n) => format!("[{}; {}]", show(t), n.text()),
            Ty::Slice(t) => format!("[{}]", show(t)),
            Ty::Ref { mutable, inner } => format!("&{}{}", if *mutable { "var " } else { "" }, show(inner)),
            Ty::Option(t) => format!("{}?", show(t)),
            Ty::Result(t, e) => format!("Result<{}, {}>", show(t), show(e)),
            Ty::Full(t) => format!("Full<{}>", show(t)),
            Ty::OutOfMemory(t) => format!("OutOfMemory<{}>", show(t)),
            Ty::Vec(t, n) => format!("Vec<{}, {}>", show(t), n.text()),
            Ty::Ring(t, n) => format!("Ring<{}, {}>", show(t), n.text()),
            Ty::Replies(t, n) => format!("Replies<{}, slots = {}>", show(t), n.text()),
            Ty::Channel {
                elem,
                capacity,
                overflow,
            } => format!(
                "Channel<{}, capacity = {}, overflow = {}>",
                show(elem),
                capacity.text(),
                overflow.name()
            ),
            Ty::Pool(t, n) => format!("Pool<{}, {}>", show(t), n.text()),
            Ty::List(t, h) => format!("List<{}, in {h}>", show(t)),
            Ty::Text(h) => format!("Text<in {h}>"),
            Ty::Map(k, v, h) => format!("HashMap<{}, {}, in {h}>", show(k), show(v)),
            Ty::Heap { limit, exhausted } => {
                format!("Heap<limit = {limit}, exhausted = {}>", exhausted.name())
            }
            Ty::Owned(t) => format!("Owned<{}>", show(t)),
            Ty::TaskGroup(n) => format!("TaskGroup<capacity = {}>", n.text()),
            Ty::PerCore(t) => format!("PerCore<{}>", show(t)),
            Ty::Executor => "ThreadPerCore".into(),
            Ty::Box(t, h) => format!("Box<{}, in {h}>", show(t)),
            Ty::Slot(t, n) => format!("Slot<{}, {}>", show(t), n.text()),
            Ty::Endpoint { rx, channel } => format!("{}.{}", show(channel), if *rx { "rx" } else { "tx" }),
            Ty::Drain(t) => format!("Drain<{}>", show(t)),
            Ty::Iter(t) => format!("Iter<{}>", show(t)),
            Ty::Range {
                base,
                lo,
                hi,
                inclusive,
            } => format!(
                "{} range {}{}{}",
                base.name(),
                lo.text(),
                if *inclusive { "..=" } else { ".." },
                hi.text()
            ),
            Ty::Adt(id, args) if !args.is_empty() => {
                let shown: Vec<String> = args.iter().map(show).collect();
                format!("{}<{}>", res.def(*id).name, shown.join(", "))
            }
            Ty::Adt(id, _) | Ty::Builtin(id) => res.def(*id).name.clone(),
            Ty::Fn { params, ret } => {
                let ps: Vec<String> = params.iter().map(show).collect();
                match &**ret {
                    Ty::Tuple(ts) if ts.is_empty() => format!("fn({})", ps.join(", ")),
                    r => format!("fn({}) -> {}", ps.join(", "), show(r)),
                }
            }
            Ty::Std(e) => e.name().into(),
            Ty::Never => "!".into(),
            Ty::Var(_, VarKind::Int) => "{integer}".into(),
            Ty::Var(_, VarKind::Float) => "{float}".into(),
            Ty::Var(_, VarKind::Any) => "_".into(),
            Ty::Param { name, .. } => name.clone(),
            Ty::Value(c) => c.text(),
            Ty::Error => "{error}".into(),
        }
    }

    /// The type with each type parameter replaced by its argument.
    pub fn subst(&self, args: &[Ty]) -> Ty {
        if args.is_empty() {
            return self.clone();
        }
        let s = |t: &Ty| Box::new(t.subst(args));
        match self {
            Ty::Param { index, .. } => args.get(*index as usize).cloned().unwrap_or(Ty::Error),
            Ty::Tuple(ts) => Ty::Tuple(ts.iter().map(|t| t.subst(args)).collect()),
            Ty::Array(t, n) => Ty::Array(s(t), n.subst(args)),
            Ty::Value(c) => Ty::Value(c.subst(args)),
            Ty::Slice(t) => Ty::Slice(s(t)),
            Ty::Ref { mutable, inner } => Ty::Ref {
                mutable: *mutable,
                inner: s(inner),
            },
            Ty::Option(t) => Ty::Option(s(t)),
            Ty::Result(t, e) => Ty::Result(s(t), s(e)),
            Ty::Full(t) => Ty::Full(s(t)),
            Ty::OutOfMemory(t) => Ty::OutOfMemory(s(t)),
            Ty::Vec(t, n) => Ty::Vec(s(t), n.subst(args)),
            Ty::Ring(t, n) => Ty::Ring(s(t), n.subst(args)),
            Ty::Replies(t, n) => Ty::Replies(s(t), n.subst(args)),
            Ty::Channel {
                elem,
                capacity,
                overflow,
            } => Ty::Channel {
                elem: s(elem),
                capacity: capacity.clone(),
                overflow: *overflow,
            },
            Ty::Pool(t, n) => Ty::Pool(s(t), n.subst(args)),
            Ty::List(t, h) => Ty::List(s(t), h.clone()),
            Ty::Map(k, v, h) => Ty::Map(s(k), s(v), h.clone()),
            Ty::Owned(t) => Ty::Owned(s(t)),
            Ty::TaskGroup(n) => Ty::TaskGroup(n.subst(args)),
            Ty::PerCore(t) => Ty::PerCore(s(t)),
            Ty::Box(t, h) => Ty::Box(s(t), h.clone()),
            Ty::Slot(t, n) => Ty::Slot(s(t), n.subst(args)),
            Ty::Endpoint { rx, channel } => Ty::Endpoint {
                rx: *rx,
                channel: s(channel),
            },
            Ty::Drain(t) => Ty::Drain(s(t)),
            Ty::Iter(t) => Ty::Iter(s(t)),
            Ty::Adt(id, ts) => Ty::Adt(*id, ts.iter().map(|t| t.subst(args)).collect()),
            Ty::Fn { params, ret } => Ty::Fn {
                params: params.iter().map(|t| t.subst(args)).collect(),
                ret: s(ret),
            },
            t => t.clone(),
        }
    }

    /// Whether a type parameter appears in it.
    pub fn has_params(&self) -> bool {
        match self {
            Ty::Param { .. } | Ty::Value(Const::Param { .. }) => true,
            Ty::Tuple(ts) | Ty::Adt(_, ts) => ts.iter().any(Ty::has_params),
            Ty::Fn { params, ret } => params.iter().any(Ty::has_params) || ret.has_params(),
            Ty::Array(_, Const::Param { .. }) | Ty::Slot(_, Const::Param { .. }) => true,
            Ty::Array(t, _)
            | Ty::Slice(t)
            | Ty::Ref { inner: t, .. }
            | Ty::Option(t)
            | Ty::Full(t)
            | Ty::OutOfMemory(t)
            | Ty::Vec(t, _)
            | Ty::Ring(t, _)
            | Ty::Replies(t, _)
            | Ty::Channel { elem: t, .. }
            | Ty::Pool(t, _)
            | Ty::List(t, _)
            | Ty::Owned(t)
            | Ty::Box(t, _)
            | Ty::Endpoint { channel: t, .. }
            | Ty::Drain(t)
            | Ty::Iter(t) => t.has_params(),
            Ty::Result(a, b) | Ty::Map(a, b, _) => a.has_params() || b.has_params(),
            _ => false,
        }
    }
}
