//! The types of binary operators (SPEC.md 5.2 and 5.3), shared by constant
//! evaluation and the body checker, and the diagnostics for misuse.
//!
//! Quantities carry a dimension over seven base dimensions. Products and
//! quotients add or subtract dimensions, and the result is the named
//! quantity with that dimension, or a plain float if it has none.

use aether_diag::Diagnostic;
use aether_syntax::ast::BinOp;
use aether_syntax::units::QuantityKind;
use aether_syntax::{SourceFile, Span};

use crate::ty::{FloatTy, IntTy, Ty};

/// Exponents of time, length, voltage, current, temperature, angle, data
/// and mass.
type Dim = [i8; 8];

const SYMBOLS: [&str; 8] = ["s", "m", "V", "A", "K", "rad", "B", "kg"];

fn dim(k: QuantityKind) -> Dim {
    use QuantityKind::*;
    match k {
        Duration => [1, 0, 0, 0, 0, 0, 0, 0],
        Hertz => [-1, 0, 0, 0, 0, 0, 0, 0],
        Meter => [0, 1, 0, 0, 0, 0, 0, 0],
        MeterPerSecond => [-1, 1, 0, 0, 0, 0, 0, 0],
        Volt => [0, 0, 1, 0, 0, 0, 0, 0],
        Ampere => [0, 0, 0, 1, 0, 0, 0, 0],
        Watt => [0, 0, 1, 1, 0, 0, 0, 0],
        Celsius | TempDelta => [0, 0, 0, 0, 1, 0, 0, 0],
        Radian => [0, 0, 0, 0, 0, 1, 0, 0],
        Bytes => [0, 0, 0, 0, 0, 0, 1, 0],
        Kilogram => [0, 0, 0, 0, 0, 0, 0, 1],
        Newton => [-2, 1, 0, 0, 0, 0, 0, 1],
        NewtonSecond => [-1, 1, 0, 0, 0, 0, 0, 1],
        MeterPerSecondSquared => [-2, 1, 0, 0, 0, 0, 0, 0],
        Pascal => [-2, -1, 0, 0, 0, 0, 0, 1],
    }
}

/// The named quantity with a dimension. A temperature result is always a
/// difference: products never give an absolute temperature.
fn named(d: Dim) -> Option<QuantityKind> {
    use QuantityKind::*;
    [
        Duration,
        Hertz,
        Meter,
        MeterPerSecond,
        Volt,
        Ampere,
        Watt,
        TempDelta,
        Radian,
        Bytes,
        Kilogram,
        Newton,
        NewtonSecond,
        MeterPerSecondSquared,
        Pascal,
    ]
    .into_iter()
    .find(|k| dim(*k) == d)
}

/// A dimension written in base units: `V·s`, `m·s^-2`.
fn show_dim(d: Dim) -> String {
    let parts: Vec<String> = d
        .iter()
        .zip(SYMBOLS)
        .filter(|(e, _)| **e != 0)
        .map(|(e, s)| {
            if *e == 1 {
                s.to_string()
            } else {
                format!("{s}^{e}")
            }
        })
        .collect();
    parts.join("·")
}

/// What a quantity measures, for notes.
pub fn describe(k: QuantityKind) -> &'static str {
    use QuantityKind::*;
    match k {
        Duration => "a duration",
        Hertz => "a frequency",
        Volt => "a voltage",
        Ampere => "a current",
        Watt => "a power",
        Celsius => "a temperature",
        TempDelta => "a temperature difference",
        Meter => "a length",
        MeterPerSecond => "a speed",
        Radian => "an angle",
        Bytes => "an amount of data",
        Kilogram => "a mass",
        Newton => "a force",
        NewtonSecond => "an impulse",
        MeterPerSecondSquared => "an acceleration",
        Pascal => "a pressure",
    }
}

/// The symbol of a quantity's base unit, used for printing values.
pub fn base_symbol(k: QuantityKind) -> &'static str {
    use QuantityKind::*;
    match k {
        Duration => "s",
        Hertz => "Hz",
        Volt => "V",
        Ampere => "A",
        Watt => "W",
        Celsius => "°C",
        TempDelta => "K",
        Meter => "m",
        MeterPerSecond => "m/s",
        Radian => "rad",
        Bytes => "B",
        Kilogram => "kg",
        Newton => "N",
        NewtonSecond => "N*s",
        MeterPerSecondSquared => "m/s^2",
        Pascal => "Pa",
    }
}

/// Why an operator doesn't apply to its operands.
#[derive(Clone, Debug, PartialEq)]
pub enum OpError {
    /// Two different types where the operator needs one.
    Mismatch,
    /// The operator doesn't work on that side's type at all.
    NotFor(Which),
    /// Two quantities that can't be combined this way.
    Quantities(Operand, Operand),
    /// `Celsius + Celsius`.
    CelsiusPlusCelsius,
    /// `Celsius` multiplied or divided.
    CelsiusScaled,
    /// A product or quotient with no named quantity in M1.
    Unnamed(String),
    /// A quantity scaled by something that isn't a float, on that side.
    ScaleNeedsFloat(Which),
}

/// What one side of a failed quantity operation is, for the note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operand {
    Quantity(QuantityKind),
    Instant,
    /// An integer or float.
    Number,
    Other,
}

impl Operand {
    fn of(t: &Ty) -> Operand {
        match t {
            Ty::Quantity(k) => Operand::Quantity(*k),
            Ty::Instant => Operand::Instant,
            Ty::Int(_) | Ty::Float(_) => Operand::Number,
            _ => Operand::Other,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    Left,
    Right,
}

fn is_quantity(t: &Ty) -> bool {
    matches!(t, Ty::Quantity(_) | Ty::Instant)
}

/// The type `op` gives on operands of these types. Range types count as
/// their base type. Neither side may be an unresolved inference variable.
pub fn binary(op: BinOp, l: &Ty, r: &Ty) -> Result<Ty, OpError> {
    let (l, r) = (base(l), base(r));
    use BinOp::*;
    if matches!(op, And | Or) {
        return match (&l, &r) {
            (Ty::Bool, Ty::Bool) => Ok(Ty::Bool),
            (Ty::Bool, _) => Err(OpError::NotFor(Which::Right)),
            _ => Err(OpError::NotFor(Which::Left)),
        };
    }
    if is_quantity(&l) || is_quantity(&r) {
        return quantity(op, &l, &r);
    }
    let numeric = |t: &Ty| matches!(t, Ty::Int(_) | Ty::Float(_));
    let ordered = |t: &Ty| matches!(t, Ty::Int(_) | Ty::Float(_) | Ty::Char);
    match op {
        Eq | Ne if l == r => Ok(Ty::Bool),
        Lt | Le | Gt | Ge if l == r && ordered(&l) => Ok(Ty::Bool),
        Lt | Le | Gt | Ge if l == r => Err(OpError::NotFor(Which::Left)),
        Eq | Ne | Lt | Le | Gt | Ge => Err(OpError::Mismatch),
        Add | Sub | Mul | Div | Rem => {
            if l == r && numeric(&l) {
                Ok(l)
            } else if !numeric(&l) {
                Err(OpError::NotFor(Which::Left))
            } else if !numeric(&r) {
                Err(OpError::NotFor(Which::Right))
            } else {
                Err(OpError::Mismatch)
            }
        }
        BitAnd | BitOr | BitXor => match (&l, &r) {
            (Ty::Int(a), Ty::Int(b)) if a == b => Ok(l),
            (Ty::Int(_), Ty::Int(_)) => Err(OpError::Mismatch),
            (Ty::Int(_), _) => Err(OpError::NotFor(Which::Right)),
            _ => Err(OpError::NotFor(Which::Left)),
        },
        // The shift amount may be any integer type.
        Shl | Shr => match (&l, &r) {
            (Ty::Int(_), Ty::Int(_)) => Ok(l),
            (Ty::Int(_), _) => Err(OpError::NotFor(Which::Right)),
            _ => Err(OpError::NotFor(Which::Left)),
        },
        And | Or => unreachable!(),
    }
}

/// A range type is its base type in arithmetic (SPEC 5.4).
pub fn base(t: &Ty) -> Ty {
    match t {
        Ty::Range { base, .. } => Ty::Int(*base),
        t => t.clone(),
    }
}

fn quantity(op: BinOp, l: &Ty, r: &Ty) -> Result<Ty, OpError> {
    use BinOp::*;
    use QuantityKind::{Celsius, Duration, TempDelta};
    let q = Ty::Quantity;
    let mismatch = || Err(OpError::Quantities(Operand::of(l), Operand::of(r)));
    match (op, l, r) {
        // Instants are points in time (SPEC 4).
        (Sub, Ty::Instant, Ty::Instant) => Ok(q(Duration)),
        (Add, Ty::Instant, Ty::Quantity(Duration))
        | (Add, Ty::Quantity(Duration), Ty::Instant)
        | (Sub, Ty::Instant, Ty::Quantity(Duration)) => Ok(Ty::Instant),
        (Eq | Ne | Lt | Le | Gt | Ge, Ty::Instant, Ty::Instant) => Ok(Ty::Bool),
        (_, Ty::Instant, _) | (_, _, Ty::Instant) => mismatch(),

        (Eq | Ne | Lt | Le | Gt | Ge, Ty::Quantity(a), Ty::Quantity(b)) if a == b => Ok(Ty::Bool),
        (Add, Ty::Quantity(Celsius), Ty::Quantity(Celsius)) => Err(OpError::CelsiusPlusCelsius),
        (Sub, Ty::Quantity(Celsius), Ty::Quantity(Celsius)) => Ok(q(TempDelta)),
        (Add, Ty::Quantity(Celsius), Ty::Quantity(TempDelta))
        | (Add, Ty::Quantity(TempDelta), Ty::Quantity(Celsius))
        | (Sub, Ty::Quantity(Celsius), Ty::Quantity(TempDelta)) => Ok(q(Celsius)),
        (Add | Sub, Ty::Quantity(a), Ty::Quantity(b)) if a == b => Ok(q(*a)),
        (Mul | Div, Ty::Quantity(Celsius), _) | (Mul | Div, _, Ty::Quantity(Celsius)) => {
            Err(OpError::CelsiusScaled)
        }
        (Mul | Div, Ty::Quantity(a), Ty::Float(_)) => Ok(q(*a)),
        (Mul, Ty::Float(_), Ty::Quantity(b)) => Ok(q(*b)),
        (Div, Ty::Float(f), Ty::Quantity(b)) => product(dim(*b).map(|e| -e), *f),
        (Mul | Div, Ty::Quantity(a), Ty::Quantity(b)) => {
            let (x, y) = (dim(*a), dim(*b));
            let d = std::array::from_fn(|i| if op == Mul { x[i] + y[i] } else { x[i] - y[i] });
            product(d, FloatTy::F32)
        }
        (Mul | Div, Ty::Quantity(_), Ty::Int(_)) => Err(OpError::ScaleNeedsFloat(Which::Right)),
        (Mul, Ty::Int(_), Ty::Quantity(_)) => Err(OpError::ScaleNeedsFloat(Which::Left)),
        (Rem | Shl | Shr | BitAnd | BitOr | BitXor, Ty::Quantity(_), _) => Err(OpError::NotFor(Which::Left)),
        (Rem | Shl | Shr | BitAnd | BitOr | BitXor, _, Ty::Quantity(_)) => Err(OpError::NotFor(Which::Right)),
        _ => mismatch(),
    }
}

fn product(d: Dim, float: FloatTy) -> Result<Ty, OpError> {
    if d == [0; 8] {
        return Ok(Ty::Float(float));
    }
    named(d)
        .map(Ty::Quantity)
        .ok_or_else(|| OpError::Unnamed(show_dim(d)))
}

/// The note on `E0205` for a float converted to an integer with `as`. The
/// rounding methods are the way to do it, and they don't check the range.
pub const ROUNDING_SATURATES: &str = "`round()`, `floor()` and `ceil()` return `Int32` and saturate: a value past its limits becomes the limit, with no error";

/// How to get an integer of type `to` out of a float. `try_from` catches
/// every value that doesn't fit a type narrower than `Int32`; for the
/// others, a saturated value can fit, so `x` has to be compared first.
pub fn rounding_help(to: IntTy) -> String {
    let compare = "if `x` may be past `Int32`'s limits, compare it with them before rounding";
    let name = to.name();
    match to {
        IntTy::I8 | IntTy::I16 | IntTy::U8 | IntTy::U16 => format!(
            "round, then check the range: `{name}.try_from(x.round())` gives a `Result`; `x.floor()` and `x.ceil()` work the same way"
        ),
        IntTy::I32 => format!("round with `x.round()`, `x.floor()` or `x.ceil()`; {compare}"),
        IntTy::I64 => {
            format!("round, then widen: `x.round() as Int64`, or with `x.floor()` or `x.ceil()`; {compare}")
        }
        IntTy::U32 | IntTy::U64 | IntTy::Size => {
            format!("round, then check the range: `{name}.try_from(x.round())` gives a `Result`; {compare}")
        }
    }
}

/// The float with `text`'s value, where `text` has the type shown as `ty`:
/// `as` takes an integer only to a float that holds all its values.
fn as_float(ty: &str, text: &str) -> String {
    match ty {
        "Float32" | "Float64" => text.to_string(),
        "Int8" | "Int16" | "UInt8" | "UInt16" => format!("({text} as Float)"),
        _ => format!("({text} as Float64)"),
    }
}

/// How to turn an integer of the type shown as `ty` into a float that
/// scales a quantity.
fn scaling_help(ty: &str) -> String {
    match ty {
        "Int8" | "Int16" | "UInt8" | "UInt16" => "convert it with `as Float`".into(),
        "Int64" | "UInt64" | "Size" => format!(
            "`Float64` doesn't hold every `{ty}`: narrow it first, with `UInt32.try_from` or `Int32.try_from`, then convert it with `as Float64`"
        ),
        _ => "convert it with `as Float64`".into(),
    }
}

/// Where the operator is: the first occurrence of its symbol between the
/// operands.
pub fn op_span(source: &SourceFile, op: BinOp, lhs: Span, rhs: Span) -> Span {
    let between = source.slice(Span::new(lhs.hi as usize, rhs.lo as usize));
    match between.find(op.as_str()) {
        Some(i) => {
            let lo = lhs.hi as usize + i;
            Span::new(lo, lo + op.as_str().len())
        }
        None => lhs.to(rhs),
    }
}

/// One side of a binary operation, for a diagnostic.
pub struct Side<'a> {
    pub span: Span,
    pub ty: &'a str,
}

/// The diagnostic for an operator that doesn't apply. `halving` is the
/// divisor's text when the operation is the left side of a division, as in
/// `(a + b) / 2.0`, which gets a better suggestion.
pub fn report(
    source: &SourceFile,
    op: BinOp,
    op_at: Span,
    l: Side,
    r: Side,
    err: &OpError,
    halving: Option<&str>,
) -> Diagnostic {
    let sym = op.as_str();
    let (a, b) = (l.ty, r.ty);
    let verb = match op {
        BinOp::Add => format!("cannot add `{a}` and `{b}`"),
        BinOp::Sub => format!("cannot subtract `{b}` from `{a}`"),
        BinOp::Mul => format!("cannot multiply `{a}` by `{b}`"),
        BinOp::Div => format!("cannot divide `{a}` by `{b}`"),
        _ if op.is_comparison() => format!("cannot compare `{a}` with `{b}`"),
        _ => format!("cannot apply `{sym}` to `{a}` and `{b}`"),
    };
    let gerund = match op {
        BinOp::Add => "adding",
        BinOp::Sub => "subtracting",
        _ => "comparing",
    };
    let (code, message, notes, help): (_, String, Vec<String>, Option<String>) = match err {
        OpError::Mismatch => (
            "E0201",
            format!("`{sym}` needs operands of the same type, found `{a}` and `{b}`"),
            vec!["there are no implicit conversions; convert one side with `as`".into()],
            None,
        ),
        OpError::NotFor(w) => {
            let shown = if *w == Which::Left { a } else { b };
            let message = if matches!(op, BinOp::And | BinOp::Or) {
                format!("`{sym}` needs `Bool` operands, found `{shown}`")
            } else {
                format!("`{sym}` can't be applied to `{shown}`")
            };
            ("E0201", message, vec![], None)
        }
        OpError::Quantities(x, y) => {
            let what = |t: &Operand| match t {
                Operand::Quantity(k) => format!("`{}` is {}", k.name(), describe(*k)),
                Operand::Instant => "`Instant` is a point in time".into(),
                _ => String::new(),
            };
            let unit = |t: &Operand| matches!(t, Operand::Quantity(_) | Operand::Instant);
            let note = if unit(x) && unit(y) {
                if matches!(op, BinOp::Add | BinOp::Sub) || op.is_comparison() {
                    format!("{} and {}; {gerund} needs the same kind of quantity", what(x), what(y))
                } else {
                    format!("{} and {}", what(x), what(y))
                }
            } else {
                let (k, plain, plain_span) = match (x, y) {
                    (Operand::Quantity(k), _) => (Some(*k), b, r.span),
                    (_, Operand::Quantity(k)) => (Some(*k), a, l.span),
                    _ => (None, a, l.span),
                };
                let text = source.slice(plain_span);
                let numeric = *x == Operand::Number || *y == Operand::Number;
                match k {
                    // A literal is missing its unit.
                    Some(k) if numeric && text.parse::<f64>().is_ok() => {
                        format!("`{text}` has no unit; write one, as in `{text} {}`", base_symbol(k))
                    }
                    Some(k) if numeric => format!(
                        "`{plain}` has no unit; to make a `{}` from it, scale a float: `{} * 1.0 {}`",
                        k.name(),
                        as_float(plain, text),
                        base_symbol(k)
                    ),
                    _ => String::new(),
                }
            };
            let notes = if note.is_empty() { vec![] } else { vec![note] };
            ("E0203", verb, notes, None)
        }
        OpError::CelsiusPlusCelsius => (
            "E0203",
            "cannot add two absolute temperatures".into(),
            vec!["a `Celsius` value is a point on a scale, so only differences between temperatures can be added".into()],
            Some(match halving {
                Some(d) => {
                    let (x, y) = (l_text(source, l.span), l_text(source, r.span));
                    format!("average through the difference instead: `{x} + ({y} - {x}) / {d}`")
                }
                None => "subtract them to get a `TempDelta`, or add a `TempDelta` to one".into(),
            }),
        ),
        OpError::CelsiusScaled => (
            "E0203",
            format!(
                "cannot {} an absolute temperature",
                if op == BinOp::Mul { "multiply" } else { "divide" }
            ),
            vec!["a `Celsius` value is a point on a scale; subtract a reference temperature to get a `TempDelta`, which can be scaled".into()],
            None,
        ),
        OpError::Unnamed(d) => (
            "E0190",
            format!("`{a} {sym} {b}` has no named quantity"),
            vec![format!("its unit would be {d}; user-declared units are planned for a later version")],
            None,
        ),
        OpError::ScaleNeedsFloat(w) => {
            let shown = if *w == Which::Left { a } else { b };
            (
                "E0201",
                format!("a quantity can only be scaled by a float, found `{shown}`"),
                vec![],
                Some(scaling_help(shown)),
            )
        }
    };
    let mut d = Diagnostic::error(message).with_code(code);
    d = source.secondary(d, l.span, format!("`{a}`"));
    d = source.primary(d, op_at, "");
    d = source.secondary(d, r.span, format!("`{b}`"));
    for n in notes {
        d = d.note(n);
    }
    if let Some(h) = help {
        d = d.help(h);
    }
    d
}

fn l_text(source: &SourceFile, span: Span) -> String {
    source.slice(span).to_string()
}
