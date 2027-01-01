//! The M1 unit table (SPEC.md 2.4). The lexer uses it to recognise quantity
//! literals; the type checker will use it for dimensions and scales.

/// The named quantity types of M1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum QuantityKind {
    Duration,
    Hertz,
    Volt,
    Ampere,
    Watt,
    Celsius,
    TempDelta,
    Meter,
    MeterPerSecond,
    Radian,
    Bytes,
    Kilogram,
    Newton,
    NewtonSecond,
    MeterPerSecondSquared,
    Pascal,
}

impl QuantityKind {
    pub fn name(self) -> &'static str {
        match self {
            QuantityKind::Duration => "Duration",
            QuantityKind::Hertz => "Hertz",
            QuantityKind::Volt => "Volt",
            QuantityKind::Ampere => "Ampere",
            QuantityKind::Watt => "Watt",
            QuantityKind::Celsius => "Celsius",
            QuantityKind::TempDelta => "TempDelta",
            QuantityKind::Meter => "Meter",
            QuantityKind::MeterPerSecond => "MeterPerSecond",
            QuantityKind::Radian => "Radian",
            QuantityKind::Bytes => "Bytes",
            QuantityKind::Kilogram => "Kilogram",
            QuantityKind::Newton => "Newton",
            QuantityKind::NewtonSecond => "NewtonSecond",
            QuantityKind::MeterPerSecondSquared => "MeterPerSecondSquared",
            QuantityKind::Pascal => "Pascal",
        }
    }
}

/// One unit symbol.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Unit {
    pub symbol: &'static str,
    pub kind: QuantityKind,
    /// Multiply a value in this unit by `scale` to get the base unit.
    pub scale: f64,
}

use QuantityKind::*;

/// Every unit symbol M1 knows, in table order.
pub const UNITS: &[Unit] = &[
    Unit {
        symbol: "ns",
        kind: Duration,
        scale: 1e-9,
    },
    Unit {
        symbol: "us",
        kind: Duration,
        scale: 1e-6,
    },
    Unit {
        symbol: "ms",
        kind: Duration,
        scale: 1e-3,
    },
    Unit {
        symbol: "s",
        kind: Duration,
        scale: 1.0,
    },
    Unit {
        symbol: "min",
        kind: Duration,
        scale: 60.0,
    },
    Unit {
        symbol: "h",
        kind: Duration,
        scale: 3600.0,
    },
    Unit {
        symbol: "Hz",
        kind: Hertz,
        scale: 1.0,
    },
    Unit {
        symbol: "kHz",
        kind: Hertz,
        scale: 1e3,
    },
    Unit {
        symbol: "MHz",
        kind: Hertz,
        scale: 1e6,
    },
    Unit {
        symbol: "mV",
        kind: Volt,
        scale: 1e-3,
    },
    Unit {
        symbol: "V",
        kind: Volt,
        scale: 1.0,
    },
    Unit {
        symbol: "mA",
        kind: Ampere,
        scale: 1e-3,
    },
    Unit {
        symbol: "A",
        kind: Ampere,
        scale: 1.0,
    },
    Unit {
        symbol: "mW",
        kind: Watt,
        scale: 1e-3,
    },
    Unit {
        symbol: "W",
        kind: Watt,
        scale: 1.0,
    },
    Unit {
        symbol: "degC",
        kind: Celsius,
        scale: 1.0,
    },
    Unit {
        symbol: "K",
        kind: TempDelta,
        scale: 1.0,
    },
    Unit {
        symbol: "mm",
        kind: Meter,
        scale: 1e-3,
    },
    Unit {
        symbol: "m",
        kind: Meter,
        scale: 1.0,
    },
    Unit {
        symbol: "km",
        kind: Meter,
        scale: 1e3,
    },
    Unit {
        symbol: "m/s",
        kind: MeterPerSecond,
        scale: 1.0,
    },
    Unit {
        symbol: "km/s",
        kind: MeterPerSecond,
        scale: 1e3,
    },
    Unit {
        symbol: "rad",
        kind: Radian,
        scale: 1.0,
    },
    Unit {
        symbol: "deg",
        kind: Radian,
        scale: std::f64::consts::PI / 180.0,
    },
    Unit {
        symbol: "B",
        kind: Bytes,
        scale: 1.0,
    },
    Unit {
        symbol: "KiB",
        kind: Bytes,
        scale: 1024.0,
    },
    Unit {
        symbol: "MiB",
        kind: Bytes,
        scale: 1_048_576.0,
    },
    Unit {
        symbol: "g",
        kind: Kilogram,
        scale: 1e-3,
    },
    Unit {
        symbol: "kg",
        kind: Kilogram,
        scale: 1.0,
    },
    Unit {
        symbol: "N",
        kind: Newton,
        scale: 1.0,
    },
    Unit {
        symbol: "kN",
        kind: Newton,
        scale: 1e3,
    },
    // Pound-force: converted to newtons on the literal, as `km` is to metres.
    Unit {
        symbol: "lbf",
        kind: Newton,
        scale: LBF,
    },
    Unit {
        symbol: "N*s",
        kind: NewtonSecond,
        scale: 1.0,
    },
    Unit {
        symbol: "kN*s",
        kind: NewtonSecond,
        scale: 1e3,
    },
    Unit {
        symbol: "lbf*s",
        kind: NewtonSecond,
        scale: LBF,
    },
    Unit {
        symbol: "m/s^2",
        kind: MeterPerSecondSquared,
        scale: 1.0,
    },
    Unit {
        symbol: "Pa",
        kind: Pascal,
        scale: 1.0,
    },
    Unit {
        symbol: "kPa",
        kind: Pascal,
        scale: 1e3,
    },
];

/// One pound-force in newtons (exact: 0.45359237 kg × 9.80665 m/s²).
pub const LBF: f64 = 4.448_221_615_260_5;

/// The compound symbols, written without spaces: a word, an operator
/// character, then the rest. The lexer reads these after a number.
pub const COMPOUND: &[(&str, &str)] = &[
    ("m", "/s"),
    ("km", "/s"),
    ("m", "/s^2"),
    ("N", "*s"),
    ("kN", "*s"),
    ("lbf", "*s"),
];

/// Finds a unit by its exact symbol.
pub fn lookup(symbol: &str) -> Option<&'static Unit> {
    UNITS.iter().find(|u| u.symbol == symbol)
}

/// All symbols, comma-separated, for help messages.
pub fn symbol_list() -> String {
    UNITS.iter().map(|u| u.symbol).collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbols_are_unique() {
        for (i, a) in UNITS.iter().enumerate() {
            assert!(
                UNITS[i + 1..].iter().all(|b| b.symbol != a.symbol),
                "{} twice",
                a.symbol
            );
        }
    }

    #[test]
    fn lookup_is_exact() {
        assert_eq!(lookup("ms").map(|u| u.kind), Some(Duration));
        assert_eq!(lookup("MS"), None);
        assert_eq!(lookup("km/s").map(|u| u.scale), Some(1e3));
        assert_eq!(lookup("N*s").map(|u| u.kind), Some(NewtonSecond));
        assert_eq!(lookup("kg").map(|u| u.kind), Some(Kilogram));
    }

    #[test]
    fn compounds_are_units() {
        for (w, rest) in COMPOUND {
            assert!(lookup(&format!("{w}{rest}")).is_some(), "{w}{rest}");
        }
    }
}
