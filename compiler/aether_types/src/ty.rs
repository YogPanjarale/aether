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
    Expr { file: FileId, span: Span, text: String },
}

impl Const {
    pub fn text(&self) -> String {
        match self {
            Const::Value(v) => v.to_string(),
            Const::Expr { text, .. } => text.clone(),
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
    /// `ch.tx` (`rx: false`) or `ch.rx` of a channel; `channel` is the
    /// `Channel` type (SPEC 7.2).
    Endpoint {
        rx: bool,
        channel: Box<Ty>,
    },
    /// What `ch.rx.drain()` gives: iterated with `for`, it yields `T`.
    Drain(Box<Ty>),
    /// `UInt8 range 0..19`
    Range {
        base: IntTy,
        lo: Const,
        hi: Const,
        inclusive: bool,
    },
    /// A user struct, enum, packet, device or board.
    Adt(DefId),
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
            Ty::Endpoint { rx, channel } => format!("{}.{}", show(channel), if *rx { "rx" } else { "tx" }),
            Ty::Drain(t) => format!("Drain<{}>", show(t)),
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
            Ty::Adt(id) | Ty::Builtin(id) => res.def(*id).name.clone(),
            Ty::Std(e) => e.name().into(),
            Ty::Never => "!".into(),
            Ty::Var(_, VarKind::Int) => "{integer}".into(),
            Ty::Var(_, VarKind::Float) => "{float}".into(),
            Ty::Var(_, VarKind::Any) => "_".into(),
            Ty::Error => "{error}".into(),
        }
    }
}
