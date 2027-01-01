//! Names that exist without being declared: the prelude (SPEC 3.1) and the
//! standard module `boards.SimSat` (SPEC Appendix B).

use aether_syntax::units::QuantityKind;

/// What a prelude name is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PreludeKind {
    /// A type: `UInt8`, `Volt`, `Option`, `Channel`, ...
    Type,
    /// A variant constructor usable without a path: `Some`, `None`, ...
    Value,
    /// An ambient service: `log`, `clock`, `fault_log` (SPEC 9.4).
    Service,
    /// A built-in function: `sleep`, awaited in async code.
    Fn,
}

/// A name from the prelude.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Prelude {
    pub name: &'static str,
    pub kind: PreludeKind,
}

const TYPES: &[&str] = &[
    "Int8",
    "Int16",
    "Int32",
    "Int64",
    "Int",
    "UInt8",
    "UInt16",
    "UInt32",
    "UInt64",
    "Size",
    "Float32",
    "Float64",
    "Float",
    "Bool",
    "Char",
    "Str",
    "Instant",
    "Option",
    "Result",
    "Full",
    "OutOfMemory",
    "Vec",
    "Ring",
    "Channel",
    "Pool",
    "Heap",
    "List",
    "Text",
    "HashMap",
    "TaskGroup",
    "PerCore",
    "Replies",
    "Owned",
    "Box",
    "Slot",
    "RangeError",
    "EncodeError",
    "DecodeError",
];

const QUANTITIES: &[QuantityKind] = &[
    QuantityKind::Duration,
    QuantityKind::Hertz,
    QuantityKind::Volt,
    QuantityKind::Ampere,
    QuantityKind::Watt,
    QuantityKind::Celsius,
    QuantityKind::TempDelta,
    QuantityKind::Meter,
    QuantityKind::MeterPerSecond,
    QuantityKind::Radian,
    QuantityKind::Bytes,
    QuantityKind::Kilogram,
    QuantityKind::Newton,
    QuantityKind::NewtonSecond,
    QuantityKind::MeterPerSecondSquared,
    QuantityKind::Pascal,
];

const VALUES: &[&str] = &["Some", "None", "Ok", "Err", "Full", "OutOfMemory"];

const SERVICES: &[&str] = &["log", "clock", "fault_log", "thread"];

/// `sleep`; `js_event(key)`, which waits for JavaScript to signal `key`;
/// and `io_event(key)`, which waits for the runtime to signal that the
/// socket with `key` changed. The last two are visible only in standard
/// sources (see [`prelude_in`]).
const FUNCTIONS: &[&str] = &["sleep", "js_event", "io_event"];

/// Prelude names only the standard sources may use.
const STANDARD_ONLY: &[&str] = &["js_event", "io_event"];

/// [`prelude`], for a name used in the file `file_name`.
pub fn prelude_in(name: &str, file_name: &str) -> Option<Prelude> {
    if STANDARD_ONLY.contains(&name) && !is_standard_source(file_name) {
        return None;
    }
    prelude(name)
}

/// Looks a name up in the prelude. `Full` is both a type and a value; as a
/// value it's found here only by [`prelude_value`].
pub fn prelude(name: &str) -> Option<Prelude> {
    if let Some(&n) = TYPES.iter().find(|&&t| t == name) {
        return Some(Prelude {
            name: n,
            kind: PreludeKind::Type,
        });
    }
    if let Some(q) = QUANTITIES.iter().find(|q| q.name() == name) {
        return Some(Prelude {
            name: q.name(),
            kind: PreludeKind::Type,
        });
    }
    prelude_value(name)
        .or_else(|| {
            SERVICES.iter().find(|&&s| s == name).map(|&n| Prelude {
                name: n,
                kind: PreludeKind::Service,
            })
        })
        .or_else(|| {
            FUNCTIONS.iter().find(|&&s| s == name).map(|&n| Prelude {
                name: n,
                kind: PreludeKind::Fn,
            })
        })
}

/// A prelude variant constructor (`Some`, `None`, `Ok`, `Err`, `Full`).
pub fn prelude_value(name: &str) -> Option<Prelude> {
    VALUES.iter().find(|&&v| v == name).map(|&n| Prelude {
        name: n,
        kind: PreludeKind::Value,
    })
}

/// Every prelude name a program may use, for "did you mean" suggestions:
/// not those only the standard sources see.
pub fn prelude_names() -> impl Iterator<Item = &'static str> {
    TYPES
        .iter()
        .copied()
        .chain(QUANTITIES.iter().map(|q| q.name()))
        .chain(VALUES.iter().copied())
        .chain(SERVICES.iter().copied())
        .chain(FUNCTIONS.iter().copied().filter(|f| !STANDARD_ONLY.contains(f)))
}

/// What a member of a built-in module is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BuiltinItemKind {
    /// A peripheral or error type.
    Type,
    /// `SimSat.take()`.
    Fn,
}

/// A standard module that ships with the compiler.
pub struct BuiltinModule {
    /// The import path, `boards.SimSat`.
    pub path: &'static str,
    pub items: &'static [(&'static str, BuiltinItemKind)],
}

/// The standard modules (SPEC Appendix B): the boards. Every member is
/// public. Both boards have the same peripheral types; the board type
/// itself, which `take()` gives, has the board's name and fields.
pub const STANDARD_MODULES: &[BuiltinModule] = &[
    BuiltinModule {
        path: "boards.SimSat",
        items: &[
            ("take", BuiltinItemKind::Fn),
            ("SimSat", BuiltinItemKind::Type),
            ("Adc", BuiltinItemKind::Type),
            ("AdcError", BuiltinItemKind::Type),
            ("Uart", BuiltinItemKind::Type),
            ("UartError", BuiltinItemKind::Type),
            ("Gpio", BuiltinItemKind::Type),
            ("Pin", BuiltinItemKind::Type),
            ("OutputPin", BuiltinItemKind::Type),
        ],
    },
    // The Vicharak Shrike-Lite: a real RP2040 board.
    BuiltinModule {
        path: "boards.ShrikeLite",
        items: &[
            ("take", BuiltinItemKind::Fn),
            ("ShrikeLite", BuiltinItemKind::Type),
            ("Adc", BuiltinItemKind::Type),
            ("AdcError", BuiltinItemKind::Type),
            ("Uart", BuiltinItemKind::Type),
            ("UartError", BuiltinItemKind::Type),
            ("Gpio", BuiltinItemKind::Type),
            ("Pin", BuiltinItemKind::Type),
            ("OutputPin", BuiltinItemKind::Type),
        ],
    },
];

/// The board types, by the name of their module's last segment.
pub const BOARDS: &[&str] = &["SimSat", "ShrikeLite"];

/// The first segments reserved for standard modules (SPEC 1).
pub const STANDARD_ROOTS: &[&str] = &["core", "boards", "web", "net", "io"];

/// The standard modules written in Aether, which ship inside the compiler:
/// each one's import path, the file name diagnostics print, and its text.
pub const STANDARD_SOURCES: &[(&str, &str, &str)] = &[
    ("web.dom", "<std>/web/dom.ae", include_str!("../std/web/dom.ae")),
    ("net.ws", "<std>/net/ws.ae", include_str!("../std/net/ws.ae")),
    ("net.tcp", "<std>/net/tcp.ae", include_str!("../std/net/tcp.ae")),
    (
        "net.ws_server",
        "<std>/net/ws_server.ae",
        include_str!("../std/net/ws_server.ae"),
    ),
    ("io.fs", "<std>/io/fs.ae", include_str!("../std/io/fs.ae")),
];

/// Whether a file is one of [`STANDARD_SOURCES`].
pub fn is_standard_source(file_name: &str) -> bool {
    file_name.starts_with("<std>/")
}
