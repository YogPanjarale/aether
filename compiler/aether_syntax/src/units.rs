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
    }
}
