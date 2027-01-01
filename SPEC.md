# Aether M1 specification

**Status: draft for review (sitting 2).** This document fixes the part of Aether that milestone M1 builds: what the compiler accepts, what it rejects, and exactly what it prints. Where it differs from the guide in `docs/`, this document wins for M1, and section 13 lists every difference.

The guide describes the whole language. This spec is deliberately smaller: it is the target for sittings 4–49. Anything not described here is **not in M1**, and the compiler reports it with `E0190` ("not supported yet") rather than guessing.

Decisions made with the owner before drafting (sitting 2):

- The M1 demo shows the plan's four rejections (`E0702`, `E0504`/`E0402`, `E0203`, `E0603`) plus two that come almost free (`E0301`, `E0602`).
- The demo program follows the roadmap's "minimum demo" cuts: no closures, iterators, user generics, `async` or `shared`; modes and `supervise` only if the M1 buffer allows.
- Diagnostics follow the guide's layout, except that labels on the same line are drawn on separate rows instead of being joined with `|` connectors.

## 1. Programs and files

- A **program** is one entry file plus the files it imports. `aether check <file.ae>` and `aether report <kind> <file.ae>` take the entry file directly. Project mode (`aether.toml`, `src/main.ae`, section 11.3) uses the same rules.
- Each file is a **module**. `import sensors` in `obc/main.ae` loads `obc/sensors.ae`, and `import drivers.adc` loads `obc/drivers/adc.ae`. Paths are relative to the entry file's directory.
- The standard modules `core.*` and `boards.*` ship with the compiler (Appendix B). A user file with the same name as a standard module is an error (`E0112`).
- An executable program contains **exactly one** `system`, in any of its files. `aether check` also accepts a program with no system, which is a library check.
- Source is UTF-8. A byte-order mark is ignored. Line endings are `\n` or `\r\n`.

## 2. Lexical structure

### 2.1 Comments and whitespace

`//` starts a comment that runs to the end of the line. `///` is a doc comment, attached to the next item or field. M1 stores doc comments but does not otherwise use them. There are no block comments.

Spaces and tabs separate tokens. **Newlines are tokens** (section 2.6).

### 2.2 Identifiers and keywords

An identifier is a letter or `_` followed by letters, digits or `_`, using ASCII only in M1. Unicode identifiers are not in M1 (`E0101`).

All the guide's reserved keywords are reserved in M1, including those for features M1 lacks, so later milestones cannot break M1 programs. The reserved keywords are:
`and as assert assume async await board bound break bus channel comptime const continue device dyn else ensures enter enum extend extern false field fn for from if impl import in initial interrupt invariant let link loop match message mode not or otherwise owns packet par pool protocol pub quantity raise reg requires return schema select Self self service shared state static struct supervise system task test trait true type unit unsafe uses var where while`

Contextual keywords M1 recognises in their positions: `every deadline priority min_interval on background` (task headers), `fault restart ignore` (after `on` in task headers), `range` (types), `per` (packet fields), `read write read_write write_only` (device declarations), `capacity overflow drop_oldest reject block` (channel types).

### 2.3 Numeric literals

| Form | Examples | Notes |
| --- | --- | --- |
| Decimal integer | `0`, `42`, `1_000_000` | `_` allowed between digits |
| Hex, binary | `0x4001_2000`, `0b1010` | |
| Float | `3.14`, `1.0e-3`, `2.5E6` | Must have digits on both sides of `.` |

An integer literal larger than `UInt64::MAX` is `E0102`.

### 2.4 Quantity literals

A numeric literal followed by a **unit symbol** is one quantity-literal token. Spaces or tabs between them are allowed, but a newline is not. The symbol is matched greedily against this table, longest first:

| Quantity type | Dimension | Symbols (scale relative to the base unit) |
| --- | --- | --- |
| `Duration` | time | `ns` 1e-9, `us` 1e-6, `ms` 1e-3, `s` 1, `min` 60, `h` 3600 |
| `Hertz` | 1/time | `Hz` 1, `kHz` 1e3, `MHz` 1e6 |
| `Volt` | voltage | `mV` 1e-3, `V` 1 |
| `Ampere` | current | `mA` 1e-3, `A` 1 |
| `Watt` | power | `mW` 1e-3, `W` 1 |
| `Celsius` | absolute temperature | `degC` |
| `TempDelta` | temperature difference | `K` 1 |
| `Meter` | length | `mm` 1e-3, `m` 1, `km` 1e3 |
| `MeterPerSecond` | length/time | `m/s` 1, `km/s` 1e3 |
| `Radian` | angle | `rad` 1, `deg` π/180 |
| `Bytes` | data size | `B` 1, `KiB` 1024, `MiB` 1048576 |
| `Kilogram` | mass | `g` 1e-3, `kg` 1 |
| `Newton` | force: mass·length/time² | `N` 1, `kN` 1e3, `lbf` 4.4482216152605 |
| `NewtonSecond` | impulse: force·time | `N*s` 1, `kN*s` 1e3, `lbf*s` 4.4482216152605 |
| `MeterPerSecondSquared` | acceleration: length/time² | `m/s^2` 1 |
| `Pascal` | pressure: force/length² | `Pa` 1, `kPa` 1e3 |

- An identifier that directly follows a numeric literal and spells a unit symbol is always read as the unit. `let m = 3` followed by `2 m` means two metres, not 2 times `m`.
- The compound symbols `m/s`, `km/s`, `m/s^2`, `N*s`, `kN*s` and `lbf*s` are only read as units when written without spaces, and only when the symbol ends there. `7.66 km / 1 s` and `5 N * s` are a division and a multiplication, `5 N*speed` is newtons times `speed`, and `5 m/s^20` is `5 m/s ^ 20` (from sitting 147 for all but `m/s` and `km/s`).
- `lbf` (pound-force) is converted to newtons when the literal is read, as `km` is to metres: `100 lbf*s` is the `NewtonSecond` 444.82216 `N*s`, and adds to `1000 N*s` correctly. There is no separate imperial quantity.
- A word after a numeric literal that is not a unit symbol (or is a keyword) is left as a separate token, because headers such as `priority 3 owns adc` are legal on one line. If the result doesn't parse where the statement should end, the error is "`lb` is not a unit" (`E0101`), with the list of units.
- Units are case-sensitive: `5 MS` is the number 5 followed by the identifier `MS`.

### 2.5 Other literals

- **Booleans:** `true`, `false`.
- **Characters:** `'A'`, `'\n'`. The escapes are `\n \r \t \\ \' \" \0` and `\u{XXXX}`.
- **Strings:** `"..."`, with the same escapes. An unterminated string is `E0103`.
  - Inside the format string of `log.*` calls, `{path}` and `{path:?}` interpolate (section 9.4). `{{` and `}}` are literal braces.
  - In any other string, `{` and `}` are ordinary characters.
- **Byte strings** (from sitting 127): `b"GET\r\n"` is a `[UInt8; N]` of its bytes, usable wherever an array is, including constants (`const PING: [UInt8; 4] = b"PING"`). It holds ASCII characters, the escapes above except `\u{...}`, and `\xNN` for any byte. Anything else is `E0103`, as is an unterminated one.
- **Arrays:** `[1, 2, 3]` and the repeat form `[0; 256]`. These are expressions, not tokens.
- Tagged literals (`hex"…"`, `ip"…"`) are not in M1 (`E0190`).

### 2.6 Newlines

Newlines end statements, and they separate struct fields, enum variants, system items and packet fields. The lexer emits a newline token. The parser ignores it in these places:

1. Inside `( )` and `[ ]`.
2. After a token that cannot end a statement: a binary operator, `=`, `+=` and the other assignment operators, `,`, `.`, `->`, `=>`, `:`, `(`, `[`, `{`, `&`, `&var`, `not`, `uses`, `requires`.
3. Before `else`, so `}` and `else` can be on different lines.
4. Between the parts of an item header, from the item's first keyword or attribute to its opening `{`. Task headers and function signatures can therefore span lines.

The lexer collapses each run of line breaks, including blank and comment-only lines between them, into one newline token.

`;` can be used anywhere a newline separates two statements or members, as in `enum Align { Right = 0; Left = 1 }`.

## 3. Items

```text
file      = { import | item }
item      = { attribute } [ "pub" ] ( const | type_alias | struct | enum | fn | extend
            | device | board | packet | system | comptime_assert )
import    = "import" path [ "." "{" ident { "," ident } "}" ]
path      = ident { "." ident }
```

Items can appear in any order and can refer to each other in any order. A module has one namespace for its items and the names it imports: two of them with the same name is `E0113`.

### 3.1 Imports

- `import boards.SimSat` binds the module's last segment, `SimSat`.
- `import types.{Reading, Mode}` binds those items.
- `as` renames and `*` imports are not in M1.
- Importing a private item is `E0114`. An unknown module or item is `E0112`.

The **prelude** is in scope everywhere without imports. It contains:

- the built-in types in section 4;
- `Option`, `Some`, `None`, `Result`, `Ok`, `Err` and `Full`;
- the ambient services `log`, `clock` and `fault_log` (section 9.4).

### 3.2 `const` and `comptime assert`

```aether
const BATTERY_CH: UInt8 = 0
const FRAME_BYTES = 256
const GAINS: [UInt8; 4] = [1, 2, 4, 8]
comptime assert Housekeeping.WIRE_SIZE <= FRAME_BYTES
```

The initializer must be a **constant expression**. That means literals, other constants, arithmetic, comparison and boolean operators, `as` between numeric types, and the packet constants `WIRE_SIZE` and `DATA_SIZE`. Anything else is `E0131`. A false `comptime assert` is `E0130`.

- **Array constants.** A constant may be an array, `[a, b, c]` or `[x; n]`, of numbers, quantities, `Bool`, `Char`, `Str` or other such arrays. It needs its type written (`E0131`), and its length must match the type (`E0201`).
  - Indexing one with a constant index, `GAINS[2]`, is itself a constant expression. An index past the end is `E0801`.
  - At run time an array constant is a value like an array literal, built where it's used, so `GAINS[i]` and `for g in GAINS` work as on any array.
  - An array constant can't be a pattern yet (`E0190`).

### 3.3 `type`

```aether
type Celsius16 = Int16                       // alias
type BatteryPct = Int range 0..=100          // range type (section 5.4)
```

### 3.4 `struct`

```aether
@derive(Copy, Eq, Debug)
pub struct Reading {
    pub temp: Celsius
    pub battery: Volt
    pub taken_at: Instant
}
```

- Fields are separated by newlines (or `;`), and they're private to the module unless marked `pub`.
- Fields cannot hold borrows (`E0190`).
- Tuple structs, unit structs and `invariant` are not in M1.

### 3.5 `enum`

```aether
@repr(UInt8)
@derive(Copy, Eq, Debug)
pub enum Mode {
    Nominal = 1
    Safe = 2
}

@fault
pub enum SensorFault {
    ReadFailed
    Implausible(Celsius)
}
```

- Variants can carry one or more positional payloads: `Fault(Code, UInt8)`. Variants with named fields are not in M1.
- `@repr(T)` fixes the discriminant type to an integer type and lets the enum be written to packets.
  - Each `= value` must fit `T` (`E0102`).
  - Variants without a value count up from the previous one, starting at 0.
  - `@repr` is only allowed on enums whose variants have no payloads (`E0190`).
- `@fault` marks a type that can be raised (section 8).

### 3.6 Functions

```text
fn     = "fn" ident [ "<" ident { "," ident } ">" ] "(" [ param { "," param } ] ")" [ "->" type ] [ "uses" effect { "," effect } ] block
param  = ident ":" type | "self" | "&self" | "&var self"
```

- Parameter types are required. Without `->`, the return type is `()`.
- The block's final expression is the result (section 6.1), and `return` exits early.
- **Calls:** positional arguments come first, then named arguments (`name: expr`).
  - An unknown name, a duplicated name or a missing argument is `E0202`.
  - Default values are not in M1.
- **Not in M1** (`E0190`):
  - bounds and constant parameters on type parameters (generic functions are in Appendix F.1);
  - `requires`, `ensures`, `@recursion` and `const fn`;
  - returning a borrow (a return type containing `&`);
  - closures.
- **Recursion:** any cycle in the call graph is `E0503`, since `@recursion` isn't available.

### 3.7 `extend`

```aether
extend TelemetryFrame {
    pub fn empty() -> TelemetryFrame { TelemetryFrame { bytes: [0; 256], len: 0 } }
    pub fn clear(&var self) { self.len = 0 }
}
```

- `extend` adds methods and associated functions to a struct or enum declared **in the same module** (otherwise `E0190`).
- A first parameter of `self`, `&self` or `&var self` makes the function a method. Without one, it's an associated function, called as `Type.name(...)`.

### 3.8 `device`

M1 parses `device` declarations and checks that they are well formed, but generates no register access. The SimSat peripherals are built-in types (Appendix B).

```aether
device Adc {
    reg SR @ 0x00: UInt32 read {
        field eoc: Bool @ 1
    }
    reg DR @ 0x4C: UInt16 read
}
```

```text
device    = "device" ident "{" { register } "}"
register  = "reg" ident "@" expr ":" type access [ "{" { reg_field } "}" ]
reg_field = "field" ident ":" type "@" bits [ access ]
bits      = expr | expr ".." expr | expr "..=" expr
access    = "read" | "write" | "read_write" | "write_only"
```

Registers and fields are separated by newlines or `;`. A bit range `a..b` covers bits `a` to `b - 1`, like every other range, so `@ 0..5` is five bits. A field without an access mode has its register's. `irq` lines are not in M1 (`E0190`).

The well-formedness checks are `E0703`:

- offsets are unique and aligned to the register size;
- fields fit inside their register;
- fields in a register don't overlap;
- a field's access mode doesn't exceed its register's.

### 3.9 `board`

```text
board  = "board" ident "{" { member } "}"
member = ident ":" type [ "@" expr ]     // a peripheral, at an address
       | ident "=" expr                  // a setting, such as `clock = 84 MHz`
```

User-written boards are parsed and checked like devices. `retained` memory regions are not in M1 (`E0190`). M1 runs on `SimSat` only, which is declared in `boards.SimSat` (Appendix B).

### 3.10 `packet`

```aether
@ccsds(apid = 0x042, kind = telemetry)
pub packet Housekeeping {
    op_mode: Mode as UInt8
    temp: Celsius as Int16 per 0.01 degC
    battery: Volt as UInt16 per 1 mV
    samples: UInt8
    faults: UInt16
}
```

Each field is written `name: ValueType [as WireType [per scale]]`. `per` without `as` is a syntax error (`E0101`).

**Wire types.** The wire type must be an integer type, from `UInt8` to `UInt64` or `Int8` to `Int64`.

- If `as` is omitted, the value type must itself be an integer type, and it is written as is.
- An enum field needs `@repr` on the enum, and `as` must name exactly that repr type.

**Scaling.** A quantity field needs both `as` and `per`. `per` must have the same dimension as the field (`E0203`). The wire value is `round_half_even(value / per)`.

**Generated API:**

| Name | Meaning |
| --- | --- |
| `Housekeeping { ... }` | Construct, like a struct (all fields are public) |
| `Housekeeping.DATA_SIZE` | Bytes of field data: here 1 + 2 + 2 + 1 + 2 = 8 |
| `Housekeeping.WIRE_SIZE` | `6` (primary header) + `DATA_SIZE` + `2` (CRC) = 16 |
| `hk.encode(&var buf) -> Result<Size, EncodeError>` | Writes the whole packet to the start of `buf` and returns the bytes written |
| `Housekeeping.decode(bytes: &[UInt8]) -> Result<Housekeeping, DecodeError>` | Reads a whole packet, checking it first (from sitting 73) |

`EncodeError` is a prelude enum with two variants:

- `Range`: a field's wire value doesn't fit its wire type.
- `BufferTooSmall`: `buf.len() < WIRE_SIZE`.

**Decoding** (from sitting 73) takes exactly one packet and checks, in this order:

- **`Length`:** `bytes.len()` must be `WIRE_SIZE`.
- **`Header`:** the first word must be version 0, the packet's type (telemetry or telecommand), no secondary header, and its APID; the sequence flags must be `0b11`; the data length must be `DATA_SIZE + 1`. The sequence count isn't checked.
- **`Crc`:** the last two bytes must be the CRC of the rest.
- **`Range`:** each field is read from its wire type. An enum field must hold one of the enum's discriminants, a `Bool` 0 or 1, and an integer field without `as` fits by construction. A quantity becomes `wire value × per`.

`DecodeError` is a prelude enum with these four variants, in this order. A user `extend` function named `decode` on the packet takes the name's place. Quantities are `Float32` in a program, so a value can come back as the nearest `Float32`, not the exact decimal: `3.95 V` reads `3949.9998 mV` in millivolts.

**Encoding**, all big-endian:

1. **CCSDS primary header (6 bytes):**
   - version `000`;
   - type `0` for `kind = telemetry`, `1` for `telecommand`;
   - secondary header flag `0`;
   - the APID (11 bits, `E0102` if out of range);
   - sequence flags `11`;
   - the sequence count (14 bits, wrapping);
   - the data length, which is the number of bytes after the primary header, minus 1.
2. **The fields**, in declaration order.
3. **CRC-16/CCITT-FALSE** (polynomial 0x1021, initial value 0xFFFF, no reflection, no final XOR) over the header and fields.

The sequence count is kept per APID by the runtime. It starts at 0 and increments on every successful `encode`.

Other packet formats (`@can`, `@frame`, `@spacewire`) and `@endian` are not in M1.

### 3.11 Attributes

| Attribute | On | Meaning in M1 |
| --- | --- | --- |
| `@profile(realtime)` | system | Required on a system. `@profile(wasm_browser)` is a web page (Appendix D, from M2). Other profiles are `E0190`. All systems in a program have the same profile (`E0115`) |
| `@budget(stack = , pool = , static = )` | system | Each part is optional; values are `Bytes` constants |
| `@wcet(t)` | task | Declared worst-case execution time, a `Duration` constant |
| `@derive(Copy, Eq, Debug)` | struct, enum | Section 5.6 |
| `@repr(T)` | enum | Section 3.5 |
| `@fault` | enum | Section 8 |
| `@ccsds(apid = , kind = )` | packet | Section 3.10 |

Any other attribute is `E0190`, and so is deriving anything but `Copy`, `Eq` and `Debug`. An attribute on the wrong kind of item, the same attribute given twice, and a system without `@profile` are `E0115`.

## 4. Built-in types

| Type | Representation (host, x86-64) | Notes |
| --- | --- | --- |
| `Int8` … `Int64`, `UInt8` … `UInt64` | 1–8 bytes | `Int` = `Int32` |
| `Size` | 8 bytes, unsigned | Indices and lengths |
| `Float32`, `Float64` | 4, 8 bytes | `Float` = `Float32` |
| `Bool` | 1 byte | |
| `Char` | 4 bytes | A Unicode scalar value |
| `Str` | 16 bytes (pointer, length) | String literals only in M1 |
| Quantities (section 5.3) | 4 bytes (`Float32`) | Except `Duration`: 8 bytes, `Int64` nanoseconds |
| `Instant` | 8 bytes, `Int64` nanoseconds since system start | `clock.now()`. `Instant - Instant = Duration`, `Instant + Duration = Instant` |
| `[T; N]` | N × size(T) | `N` is a constant |
| `&T`, `&var T` | 8 bytes | `&[T]`: 16 bytes |
| `(A, B, ...)` | Fields in order, naturally aligned | |
| `()` | 0 bytes | |
| `T?` | `Option<T>` | |
| `Option<T>`, `Result<T, E>` | Tag + payload | Ordinary enums with built-in definitions |
| `Full<T>` | as `T` | Returned by `send` and `push` when full; pattern `Full(x)` |
| `Vec<T, N>`, `Ring<T, N>` | N × size(T) + 8 | Fixed capacity; Appendix A |
| `Channel<T, capacity = N, overflow = P>` | Section 7.2 | Only in a system's `channel` items |
| `Pool<T, N>`, `Owned<T>` | Section 7.3 | `Owned<T>` is 8 bytes |
| SimSat peripheral types | Built in | Appendix B |

**Layout:** in M1, struct fields stay in declaration order, with natural alignment and tail padding. The compiler does not reorder them. Memory reports use these sizes.

- **Enums**, `Option` and `Result` are a tag followed by the largest payload, at the payload's alignment, then tail padding. The tag is the `@repr` type, or `UInt8` (`UInt16` past 256 variants); `Option` and `Result` use `UInt8`. A variant's payload is laid out like a tuple.
- **`Vec<T, N>` and `Ring<T, N>`** align to the larger of 8 and `T`'s alignment, and their size rounds up to it.
- **Peripheral types** (`Adc`, `Pin`, …) are 8-byte handles.

**Asking an option or result** (from sitting 127): `o.is_some()`, `o.is_none()`, `r.is_ok()` and `r.is_err()` borrow it and give a `Bool`. `x.unwrap_or(d)` takes `x` and `d` and gives the `Some` or `Ok` value, or `d`; whichever isn't given back is dropped. `or_raise` is in section 8.3.

The only generic types in M1 are the built-in ones in the table above. User-written generic structs and enums came after M3 (Appendix F.2).

## 5. Types and expressions

### 5.1 Inference and conversions

- Local types are inferred from initializers and uses. Function signatures, struct fields, constants with non-literal initializers, task `state` and system items need written types.
- An integer literal takes the type its context expects: any integer type, any float type, or `Size`. If nothing constrains it, it is `Int`. A float literal does the same with float types, defaulting to `Float`.
- There are **no implicit numeric conversions**. `x + y` with `x: UInt8` and `y: UInt16` is `E0201`.
- `as` converts between numeric types only when no value can be lost: widening integer to integer, and integer to float when the float holds every value exactly, so up to 24 bits into `Float32` and 53 into `Float64`.
  - The source's range type counts: a `Size range 0..=10` can be cast `as UInt8`.
  - Float to int is not done with `as`. Use `x.round()`, `x.floor()` or `x.ceil()`, which return `Int`, saturating: a value past `Int`'s limits becomes the limit, with no error. To check the range, round and then use `try_from`: `Int16.try_from(x.round())`. A saturated value fits `Int` and wider types, so for those, compare `x` with the limits first.
    - From sitting 149, the `E0205` has a note that rounding saturates, and a help with the form for its target: `try_from` after rounding for an integer type that doesn't hold every `Int`, `x.round() as Int64` for `Int64`. In a constant, where methods can't be called, the help is to write the integer.
  - A `Char` converts to its code (from sitting 126) with `as`, into an integer type that holds every code up to `0x10FFFF`: `UInt32`, `Int32`, `UInt64`, `Int64` or `Size`. Narrower types and floats are `E0205`, with a help to go through `UInt32` and `try_from`.
- Floats also have `x.abs()`, `x.sqrt()`, `x.sin()` and `x.cos()` (radians), each giving the same float type. They follow IEEE 754 where it defines the result (`sqrt` of a negative number is NaN); `sin` and `cos` may differ in the last bit between targets. In a web page they are the browser's `Math.sin` and `Math.cos`.
  - Other uses of `as` are `E0205`.
  - Casting into a range type follows section 5.4.
- `T.try_from(x) -> Result<T, RangeError>` converts with a runtime check, and `T.clamp(x) -> T` converts to the nearest value of `T`. Both are available for every integer and range type, and take any integer. `RangeError` is a prelude enum with one variant, `OutOfRange`.

### 5.2 Operators

Precedence, highest first. Every binary level is left-associative, except comparison, which doesn't associate: `a < b < c` is `E0101`.

| Level | Operators |
| --- | --- |
| Postfix | call `f(x)`, method `x.m()`, field `x.f`, index `x[i]`, slice `x[a..b]`, `?` |
| Prefix | `-x`, `not x`, `~x`, `&x`, `&var x`, `*x` |
| Cast | `x as T` |
| Multiplicative | `*`, `/`, `%` |
| Additive | `+`, `-` |
| Shift | `<<`, `>>` |
| Bitwise | `&`, then `^`, then `\|` |
| Comparison | `==`, `!=`, `<`, `<=`, `>`, `>=` |
| Logical | `and`, then `or` |

- `and` and `or` short-circuit, and take and give `Bool`.
- Bitwise and shift operators apply to integers only.
- `==` and `!=` need `@derive(Eq)` on user types. On two references they compare the values referred to, not the addresses. Ordering comparisons apply to numbers and same-type quantities.
- Assignment (`=`, `+=`, `-=`, `*=`, `/=`) is a statement, not an expression.
- Integer arithmetic is checked: overflow raises `ArithmeticFault` (8.3). The one check the compiler leaves out, since it can't fail, is a loop counter's (from sitting 137):
  - **The shape:** a `var c = 0` of an unsigned type, followed in the same block, with nothing between using `c`, by a `for` whose body changes `c` only by one `c += 1`. That `+= 1` isn't inside a loop or closure of the body, and nothing in the body borrows `c` with `&var`.
  - **Why it can't overflow:** `c` never passes the number of iterations.
  - **The type:** `c`'s type must count every iteration. For a range, it's at least as wide as the range's type, and wider for `..=`, since `0..=255` has 256 elements. For an array, slice or other collection, it's a `Size` or `UInt64`. `Size` counts as 32 bits for the counter and 64 for the range, so the rule holds on every target.
  - **Which loops:** not `par for`, a channel's `drain`, or an iterator chain.
  - **What it gains:** with no check, LLVM can turn `if x { c += 1 }` into code without branches and vectorise the loop. `tests/ui/native/loop-counters.ae` and an AIR test cover it.
- A quantity literal is one token, so `1.0 / 10 Hz` is `1.0 / (10 Hz)`.
- Ranges (`a..b`, `a..=b`) appear only in `for`, slices, patterns and range types.
- `e?` on `Result<T, E>` gives `T`, in a function that returns `Result<_, E>` with the same `E`, since errors aren't converted. On `T?` it gives `T`, in a function that returns an option. Anything else is `E0201`.

### 5.3 Quantities and dimensions

Every quantity type has a dimension vector over eight base dimensions: time, length, voltage, current, temperature, angle, data and mass. M1 uses voltage and current as base dimensions instead of charge, which keeps electrical code readable. Mass (from sitting 147) is only used by the mechanical quantities, so electrical and mechanical dimensions don't meet: `Newton * MeterPerSecond` is a power in SI but is not `Watt` here (`E0190`).

| Expression | Result |
| --- | --- |
| `a + b`, `a - b`, comparison | Both must have the same quantity type, otherwise `E0203` |
| `a * b`, `a / b` | Dimensions add or subtract; the result type is the named quantity with that dimension, or `Float` if dimensionless |
| `q * x`, `x * q`, `q / x` with `x` a float | Same type as `q` |
| `x / q` | The inverse dimension (`1.0 / 10 Hz` is a `Duration`) |

- **Named results:** `Volt * Ampere` gives `Watt`, and `Meter / Duration` gives `MeterPerSecond`. From sitting 147: `MeterPerSecond / Duration` gives `MeterPerSecondSquared` and `MeterPerSecondSquared * Duration` gives `MeterPerSecond`; `Kilogram * MeterPerSecondSquared` and `NewtonSecond / Duration` give `Newton`; `Newton / Kilogram` gives `MeterPerSecondSquared`; `Newton * Duration` gives `NewtonSecond`; and `NewtonSecond / Kilogram` gives `MeterPerSecond`. `Newton + NewtonSecond` is `E0203`.
- **Unnamed results:** a product with no named quantity in the table is `E0190` in M1, with a note naming the dimension. User-declared units come later.

**Temperatures are affine.**

| Expression | Result |
| --- | --- |
| `Celsius - Celsius` | `TempDelta` |
| `Celsius ± TempDelta` | `Celsius` |
| `TempDelta ± TempDelta` | `TempDelta` |
| `Celsius + Celsius` | `E0203`, with a note to subtract them or add a `TempDelta` |
| `Celsius` multiplied or divided by anything | `E0203` |

**Durations** are `Int64` nanoseconds. Arithmetic that produces a `Duration` from floats is done in `Float64` seconds and rounds to the nearest nanosecond. If the result doesn't fit in `Int64`, or isn't a number (`d / 0.0`), it raises `ArithmeticFault`, as integer overflow does. Through `Float64`, a duration over about 104 days (2^53 ns) loses its last nanoseconds.

**Built-in quantity functions:**

- `Volt.from_counts(raw: UInt16, full_scale: Volt, bits: UInt8) -> Volt`, which is `raw / (2^bits - 1) * full_scale`. It's pure.
- `q.value_in(unit)`, giving a `Float` in the named unit, for example `v.value_in(mV)`. The argument is a unit symbol of the same quantity, not a value (`E0201` otherwise).

### 5.4 Range types

`T range lo..hi` or `T range lo..=hi`, where `T` is an integer type and the bounds are constants. A range type has the same representation as `T`.

Every integer expression has a **known interval**, computed by the following rules:

| Expression | Interval |
| --- | --- |
| A constant | Exactly its value |
| A value of a range type | That range |
| A value of a plain integer type | That type's full range |
| `len()` of a fixed-capacity collection | `0..=N` |
| Arithmetic | The interval of the result: `+`, `-` and `*` combine their operands' intervals; `/` and `%` do so when the divisor's interval doesn't contain 0. The result stays within its type |
| `x as T` | The interval of `x` |
| Anything else | The full range of its type |

There is no flow sensitivity in M1. A test like `if x < 10` doesn't narrow `x`.

- **Into a range type:** a value converts implicitly, at assignment, argument passing and return, or with `as`, only if its known interval lies inside the range. Otherwise it's `E0802`, with help suggesting `T.try_from(x)` or `T.clamp(x)`.
- **Out of a range type:** a range type converts freely to its base type.
- **Arithmetic** on range types gives the base type.

### 5.5 Indexing and slicing

- `a[i]` and `a[lo..hi]` on arrays and slices need `Size` (or range-of-`Size`) indices.
- `a.len()` is the length of an array or slice, as `Size` (from sitting 92).
- If the known interval proves the access is in bounds, no check is generated. Otherwise a runtime check is inserted, and a failure raises `ContractFault` in the current task.
- This is a deliberate M1 simplification of the guide's `E0801` (section 13). The compiler reports `E0801` only for a constant index past the end of an array constant inside a constant expression (section 3.2).

### 5.6 `@derive`

| Derive | Effect |
| --- | --- |
| `Copy` | Values copy instead of moving. Every field must be `Copy` (`E0304`). Peripherals, channel endpoints, `Owned<T>`, `Vec` and `Ring` are never `Copy` |
| `Eq` | Enables `==` and `!=`, comparing field by field. Every field must be `Eq` (`E0304`) |
| `Debug` | Enables `{x:?}` in log formats. Every field must be `Debug` (`E0304`) |

- **Built in:** numbers, quantities, `Bool`, `Char`, `Str`, `Instant` and range types are `Copy`, `Eq` and `Debug`, and so are the SimSat error enums, `RangeError`, `EncodeError` and `DecodeError`. Tuples, arrays, options, results and `Full` are whatever their parts all are. `&T` is `Copy`, and `Eq` or `Debug` if `T` is; `&var T` isn't `Copy`. `Vec`, `Ring`, slices and `Owned<T>` are `Debug` if `T` is. Peripherals, channels, endpoints and pools are none of the three.
- **Uses:** `==` or `!=` on a type that isn't `Eq`, `{x:?}` on one that isn't `Debug`, and `get` on a `Vec` whose element isn't `Copy` are `E0201`, with help to add the derive.

## 6. Statements, blocks and control flow

### 6.1 Blocks and values

A block is `{ statement* }`. If its last statement is an expression with no newline-terminated statement after it, that expression is the block's value. Otherwise the value is `()`.

**Unused values:** an expression statement whose value is neither `()` nor `!` (never) is `E0206`. This covers results from `send` on a `reject` channel, from `push`, and from any call. Use the value, or discard it explicitly with `let _ = expr`. Nothing is dropped silently. The last expression of a block whose value isn't used counts too: the body of a function returning `()`, a loop body, or a branch or `match` arm in statement position.

### 6.2 Bindings

```aether
let x = 5            // immutable
var n: UInt32 = 0    // mutable
let _ = frames.tx.send(f)
let (a, b) = pair
let Some(frame) = pool.take(init) else { return }
```

- Assigning to a `let` binding, or through a `&` borrow, is `E0305`.
- Shadowing is allowed.
- In `let ... else`, the `else` block must not complete normally: it must end with `return`, `break`, `continue` or `raise`, otherwise `E0201`.

### 6.3 Control flow

| Form | Notes |
| --- | --- |
| `if c { } else if c { } else { }` | An expression; `c` must be `Bool`. Struct literals are not allowed directly in `c` |
| `if let p = e { } else { }` | |
| `match e { p => e ... }` | Arms are separated by newlines; section 6.4 |
| `for x in e { }` | `e` is a range of integers, an array, `&array`, `&Vec`, `&Ring` or `ch.rx.drain()`. Iterating `&c` yields `&T` |
| `while c bound N { }` | `N` is a constant. The expression's value is `true` if the loop ended because `c` became false, and `false` if it hit the bound |
| `while c { }` | Unbounded |
| `loop { }` | Unbounded. `break value` gives the loop a value |
| `break`, `continue`, `return [e]` | `break value` only in `loop` |

### 6.4 Patterns

| Pattern | Notes |
| --- | --- |
| Literals: integers, `true`/`false`, characters | |
| Integer ranges `a..=b`, `a..b` | |
| `x`, `var x`, `_` | `var x` binds mutably. A plain name that is a constant or a prelude variant (`None`) matches that value instead of binding |
| `.Variant`, `.Variant(p, ...)`, `Enum.Variant(...)` | `.Variant` needs a known type |
| `(p, q)` | |
| `Name { field, field: p, .. }` | Struct patterns |
| `Full(p)`, `Some(p)`, `None`, `Ok(p)`, `Err(p)` | |
| `p \| q`, `p if cond` | |

Quantity range patterns and slice patterns are not in M1.

**Exhaustiveness:** a `match` must cover every value, or it's `E0207`, with the missing patterns listed. Integers and characters are never fully covered by literals and ranges in M1, so they need a `_` arm. Arms with a guard don't count. The patterns of `let` without `else`, and of `for`, must also cover every value (`E0207`); `if let`, `while let` and `let ... else` take any pattern.

**Moves:** matching a non-`Copy` payload moves it. Matching on `&e` borrows it.

## 7. Systems

```text
system      = { attribute } "system" ident "{" { system_item } "}"
system_item = "board" "=" expr
            | "channel" ident ":" type
            | "pool" ident ":" type
            | { attribute } "task" ident task_release { task_clause } block
task_release = "every" expr | "on" path "min_interval" expr
task_clause  = "deadline" expr | "priority" expr
             | "owns" ident "=" expr | "state" ident ":" type "=" expr
             | "on" "fault" ( "restart" | "ignore" )
```

The clauses after the release may come in any order. `deadline`, `priority` and `on fault` may each appear once, and `owns` and `state` any number of times. Struct literals are not allowed in header expressions, so the `{` that follows always starts the body. `board` is a keyword, but it can be used as a value in expressions, as in `owns adc = board.adc1`.

**Not in M1** (`E0190`): `async task`, `interrupt`, `shared`, `mode`, `initial`, `supervise`, `topic`, `link`, `bus`, `network` and `params`. `priority background` is also out, since there are no async tasks.

### 7.1 Board and tasks

- **`board = SimSat.take()`** must be the first system item, given once, and `take()` is only valid there (`E0190` elsewhere). A `board` that isn't first, a second `board`, or `owns` using `board` in a system without one is `E0704`. `board` has the fields `adc1: Adc`, `uart1: Uart`, `uart2: Uart` and `pins: Gpio`.
- **Constants in headers:** `every`, `deadline`, `min_interval` and `@wcet` take `Duration` constants. The first three must be at least 1 ns (`E0102`). `priority` takes a constant `UInt8`; a higher number means a higher priority.
- **Default deadline:** the period, or the `min_interval` for sporadic tasks. A deadline longer than the period is `E0605`.
- **Default priorities:** if any task omits `priority`, the compiler assigns deadline-monotonic priorities to the tasks without one, below every explicit priority. Shorter deadlines get higher priorities, and ties go by declaration order.
- **`owns x = expr`** runs once at system start, in task declaration order. `expr` is evaluated with `board` in scope. It usually moves a peripheral out of `board`, possibly through a method such as `into_output()`.
- **`state x: T = expr`** holds task-local state, initialised at start and kept between activations. `expr` must be a constant expression or a call to a pure associated function, such as `Ring.new()`; otherwise it's `E0131`.
- **Inside a task body**, these are in scope: the task's `owns` and `state` names (mutable), the system's channels and pools, `log`, `clock` and `fault_log`. Using `board` is `E0190` in M1; take peripherals with `owns`.
- **Sporadic tasks** (`on ch.rx min_interval T`) are released when a message arrives, at most once per `T`. In the body, `ch.rx.take()` returns the message that released the task. `take()` anywhere else is `E0604`.

### 7.2 Channels

`Channel<T, capacity = N, overflow = P>` with `P` one of `drop_oldest`, `reject` or `block`.

| Operation | Type | Notes |
| --- | --- | --- |
| `ch.tx.send(x)` | `()` for `drop_oldest`; `Result<(), Full<T>>` for `reject`; `()` with effect `block` for `block` | |
| `ch.tx.try_send(x)` | `Result<(), Full<T>>` | Never blocks |
| `ch.rx.try_recv()` | `T?` | |
| `for x in ch.rx.drain()` | | At most `N` iterations |
| `ch.rx.take()` | `T` | Sporadic tasks only (section 7.1) |

- **Endpoint ownership:** each of `ch.tx` and `ch.rx` may be used by at most one task, otherwise `E0601`. A task released by `on ch.rx` uses `ch.rx`. `senders = many` is not in M1.
- **Message type:** passing a value whose type isn't `T` to `send` or `try_send` is `E0602`, a specialised form of `E0201`.
- **Static size:** N × size(T) + 16 bytes of header.

### 7.3 Pools

`pool p: Pool<T, N>`.

- `p.take(init: T) -> Owned<T>?` moves `init` into a free slot, or returns `None` with `init` dropped. It has the effect `alloc(p)`.
- `Owned<T>` gives field access and method calls on the `T` inside, both automatically. Dropping it returns the slot to its pool. It moves, and is never `Copy`.
- **Pool size:** N × size(T) + 8 × ceil(N / 64) bytes (the slots plus a free-slot bitmap). This counts toward the `pool` budget.

## 8. Effects and faults

### 8.1 Effects

| Effect | Produced by |
| --- | --- |
| `hw` | Calls to SimSat peripheral methods |
| `block` | `send` on a `block` channel; any call to a function with unbounded `block` |
| `block(t)` | Calls to functions declaring `block(t)`, such as `adc.read` (`block(50 us)`) |
| `alloc(p)` | `p.take(...)` |
| `raise(F)` | `raise F.X`, `.or_raise(F.X)`, and calls to functions with `raise(F)` |

- **Inference for private functions:** effects are computed from their bodies. A private function may still declare `uses`, and a declaration is checked the same way as on a public one.
- **Bounded blocking adds up.** Sequential `block(a)` and `block(b)` give `block(a + b)`. A `block(t)` inside a loop with a known bound `N` gives `block(N × t)`. Known bounds come from `for` over constant ranges, arrays and collections (their capacity), `drain()` (the channel capacity), and `while … bound N`. Inside a loop without a known bound, `block(t)` becomes unbounded `block`.
- **Public functions** must declare their effects with `uses`. An undeclared effect is `E0401`. Declaring `block(t)` when the inferred bound is larger is also `E0401`, with both bounds in the note.
  - The label at the function's name gives the whole inferred clause ("inferred: `uses hw, block(100 us), raise(SensorFault)`").
  - The help gives the signature with the clause added, or "change the clause to `uses …`" when there is one.
  - Declaring more than the body does is allowed.
- **Through calls:** a call to a function with a declared `block(t)` counts as `block(t)`. One with a declared `block` and no bound counts as unbounded `block`. Otherwise the callee's inferred effects count. A recursive cycle adds nothing more in M1.
- **Branches:** blocking in branches (`if`, `match`, `let … else`) counts the longest branch.
- **The `uses` clause:**
  - an unknown effect is `E0111`;
  - `hw` with arguments, or `block` with more than one, is `E0202`;
  - `raise(T)` where `T` isn't a `@fault` enum is `E0201`;
  - `block(t)` needs a `Duration` constant;
  - `io` and `net` are `E0190` (`await` is allowed in async functions from M2, D.4).
  - `alloc(h)` names heaps or pools (from M3, E.3).
- `log`, `clock` and `fault_log` have no effects in M1.

### 8.2 Context rules (profile `realtime`)

Every M1 task is a real-time task.

| Rule | Error |
| --- | --- |
| A task body, or any function it calls, has an unbounded `block` | `E0402`, pointing at the call in the task body, with a note naming the blocking operation |
| A task body, or any function it calls, contains `loop` or `while` without `bound` | `E0504`, pointing at the loop if it's in the body, or at the call with the path to the loop |

- **`E0402` through a call:** the label is "`f` may block without a bound", and a note names the blocking operation and the path to it.
- **`E0402` and `E0504` together:** blocking that's unbounded only because it sits inside a loop without a bound is reported once, as `E0504`.
- **Functions no task calls** aren't checked against these rules.

Each task's total blocking bound is used by the schedule analysis (section 10).

### 8.3 Faults

- **Fault types:** an enum marked `@fault` is a fault type.
- **Raising:** `raise e`, where `e` is a fault value, ends the current activation. Its type is `!`.
  - Values owned by the activation are dropped, so pool slots return.
  - `owns` resources and `state` keep their values.
- **`r.or_raise(f)`** on `r: Result<T, E>` gives `T`, or raises `f`. From M2 (sitting 69) it works on `r: T?` too, giving the `Some` value.
- The value given to `raise` or `or_raise` must be a variant of a fault type, otherwise `E0201`.
- **Per-task policy:**
  - `on fault restart`: reset the task's `state` to its initial values, and release it again at its next period.
  - `on fault ignore`: skip the rest of this activation and keep the state.

  Either way the fault is recorded in the fault log.
- **Handlers are required:** a task that can raise any user fault type (through its body or anything it calls) needs an `on fault` clause, otherwise `E0901`, which lists the fault types and where each is raised.
  - With one fault: "fault `F.X` raised by `t` has no handler", labelled at the task's name "may raise F.X (file:line)".
  - With several: "faults raised by `t` have no handler", with a note for each.
  - The help suggests `on fault restart` or `on fault ignore`.
- **Runtime faults:** the runtime raises `ContractFault` (a failed index or slice check), `ArithmeticFault` (integer overflow or division by zero; always checked in M1) and `TimingFault` (an activation still running at its deadline, in the simulator). From M3, `MemoryFault.Exhausted` too (Appendix E.4).
  - A task with `on fault` handles these too.
  - A task without one **stops the simulation** with a message naming the fault and the task. M1 has no `supervise` yet.

## 9. Ownership and borrowing

### 9.1 Moves

Values of non-`Copy` types move on assignment, argument passing, `send`, `return` and pattern binding.

- Using a moved value is `E0301`, with a secondary label at the move ("value moved into channel `a` here" for `send`). For a user type, a help suggests `@derive(Copy)`.
- **What moves:** a local, parameter or `self`, or a field path of one (`r.temp`), whose type isn't `Copy`, used as a value: a `let` initializer, an assigned value, an argument, a `return`, `break` or block value, a struct, tuple or array element, the receiver of a method taking `self`, the operand of `?`, and a matched value whose pattern binds a non-`Copy` part.
- **What doesn't:** `&x` and `&var x`, a receiver taken as `&self` or `&var self`, operator operands, `let _ = x`, and the paths in `log` formats.
- **Fields:** moving `r.v` moves only that field. Using `r` afterwards is `E0301` ("use of partly moved value"); other fields stay usable.
- **Branches:** a value moved in one branch of an `if` or `match` counts as moved after it, unless that branch never finishes (`return`, `break`, `continue`, `raise`).
- **Loops:** moving inside a loop a value declared outside the loop is `E0301`, pointing at the second iteration's use, unless the move is always followed by leaving the loop. A `let` inside the loop is a new value each time round.
- **Re-initialising:** assigning to a moved `var` makes it usable again.
- **Tasks:** a task's `owns` and `state` stay with it between activations, so moving one out is `E0306`; borrow it instead.

### 9.2 Borrows (lexical in M1)

- A borrow `&x` or `&var x` that is passed directly as an argument lasts for the call.
- A borrow bound to a name with `let` lasts until the end of that name's block.
- `for x in &c` borrows `c` for the whole loop. The borrow in the head of a `match`, `if let` or `while let` lasts for the whole construct.
- Any other borrow lasts for its statement.
- At any point a value has one `&var` borrow or any number of `&` borrows. A conflict is `E0302`. While a borrow is live, the value can't be moved (`E0302`).
- **What conflicts:** while a `&` borrow is live, the value can't be borrowed with `&var`, assigned to, or moved. While a `&var` borrow is live, it can't be used at all, except through that borrow. A borrow of `x.a` and a use of `x.b` don't conflict. Borrowing an element borrows the whole array.
- **`E0302`'s form:** the primary label is at the conflicting use ("exclusive borrow needed here", "shared borrow needed here", "used here", "assigned here" or "value moved here"). The secondary label is at the live borrow, and says how long it lasts.
- **Receivers:** a `&var self` method borrows its receiver for the call, after the arguments are worked out, so `v.push(v.len())` is accepted.
- **Fields through borrows:** reading a field through `&T`, `&var T` or `Owned<T>` copies it if its type is `Copy`. Moving a non-`Copy` field out of a borrow is `E0306`.
- **Reborrowing:** passing a `&var T` binding to a `&var T` parameter reborrows it for the call. The binding stays usable afterwards.
- **Method receivers** borrow automatically, as `&self` or `&var self`. The receiver must be a `var` binding, a `&var` borrow, or `Owned<T>` reached through one of those, otherwise `E0305`.
- **Not in M1:** returning borrows, and borrows kept in structs, enums, packets, tuples, arrays, `Option`, `Result`, collections, channels, pools or task `state` (`E0190`). A borrow can be a parameter or a binding by itself. Matching on `&o` still binds each part as a borrow.

Some valid programs are rejected because borrows are lexical. Flow-sensitive borrows come after M3 (`PLAN.md`).

### 9.3 Peripherals and `owns`

`board` is a struct of peripherals. `board.adc1` moves the ADC out of it, and `board.pins.pa5` moves one pin out of `pins`.

Taking the same peripheral path twice, or a path and its parent (`board.pins` after `board.pins.pa5`), is **`E0702`**. The error has a secondary label on the first `owns` that took it.

- **What counts:** paths are compared across every `owns` of a system, in task declaration order, within one task as well as between tasks. A path is taken when an `owns` initializer moves it: by itself, as an argument, or as the receiver of a method taking `self` (`into_output()`). A receiver borrowed for a call isn't taken.
- **Messages:**
  - "peripheral `P` is already owned" when the same path is taken again;
  - "… already owned, as part of `Q`" when a parent was taken first;
  - "… already partly owned" when a part was taken first (the primary label then says "taken whole by task `t`").
  - The help names the peripheral by its type (the pin, the ADC, the UART, the pins): "give the pin to one task, and send that task commands through a channel".

### 9.4 Ambient services

- `log.debug(fmt)`, `log.info(fmt)`, `log.warn(fmt)` and `log.error(fmt)` take a string literal.
  - `{path}` interpolates a local, a field path or a `state` name. `{path:?}` uses `Debug`. Other placeholder forms are `E0190`; an unclosed `{` is `E0102`, and `{{` is a literal brace.
  - A placeholder reads what it names, so a moved value is `E0301` there as anywhere else (from sitting 85).
  - `{x}` on a type that isn't printable is `E0201`. The help suggests `{x:?}` if the type is `Debug`, or deriving `Debug` for a struct or enum.
  - Printable without `:?` are integers (range types included), floats, `Bool`, `Char`, `Str` and quantities. Anything else is `E0201`, with help to use `:?`.
  - **Quantities** print in their base unit with up to 3 decimals, trailing zeros trimmed, and a space before the symbol: `3.95 V`, `21.48 °C`, `100 ms`. The mechanical quantities print the symbol as it is written in a literal: `66000 N*s`, `4.4 m/s^2`, `0.25 kg`. Durations use the largest of `ns`, `us`, `ms`, `s` that gives a value of at least 1. A zero duration prints as `0`.
  - **`{x:?}`** prints like Rust's `{:?}`: `Point { x: 5, y: -2 }`, `Rect(2, 5)`, `Some(8)`, `Err(TooBig)`, `(1, "two")`, `[1, 2, 3]`, `"obc"`, `Ok(())`. Floats inside print as with `{x}` (`2`, not `2.0`). A quantity prints with its unit, as with `{x}`, on its own and as a struct's or packet's field (`Reading { temp: 21.5 °C, after: 1.5 s }`, from sitting 121). Inside a tuple, array, `Option` or enum payload it still prints as a plain number in its base unit, and `Instant` prints as nanoseconds.
- `clock.now() -> Instant`.
- `fault_log.count() -> UInt16` returns the number of faults recorded since start, saturating.

## 10. Analyses and their errors

### 10.1 Memory budgets

- **Static memory** is the sum of all channel buffers and all task `state`. **Pool memory** is the sum of all pool sizes, bitmaps included. These follow the sizes in sections 4 and 7.
- Pool memory over `@budget(pool = …)` is `E0502`. Static memory over `@budget(static = …)` is `E0505`. The label is on the largest contributor, with a note listing every contributor.
  - The message is "static (or pool) memory of system `S` exceeds its budget". The primary label is at the largest contributor's name ("`c` is the largest part: 272 B"), and a secondary label is at `@budget`.
  - The note gives the total and the budget, then the contributors as a table (section 12.2). When the total and the budget print the same after rounding, they're given in exact bytes.
  - A task's `state` counts as one contributor, laid out like a struct of its names.
- **Stack** (`E0501`) is checked after code generation, by `aether build` and `aether report memory`, from the frame sizes LLVM gives each function.
  - A call uses its return address (8 bytes), the callee's frame, and the deepest call the callee makes. Calls into the runtime count as nothing: the runtime's own frames aren't measured in M1.
  - A task's stack is the most its `owns` setup, its `state` initialisation or its body uses.
  - The system's stack is the sum over all tasks. M1 runs every task on its own stack in the simulator; there are no interrupts.
  - Stack use depends on optimisation: `aether build` checks the build it makes, and `aether report memory` reports the debug build.
  - Over `@budget(stack = …)` is `E0501`, in the same form as `E0502` ("stack memory of system `S` exceeds its budget"), labelled at the task with the largest stack.

### 10.2 Schedule (response-time analysis)

For each task `i`:

| Symbol | Meaning |
| --- | --- |
| `Cᵢ` | `@wcet` |
| `Sᵢ` | The total blocking bound from section 8.1 |
| `Tᵢ` | The period (`every`), or `min_interval` for sporadic tasks |
| `Dᵢ` | The deadline |

`hp(i)` is the set of tasks with priority greater than or equal to `i`'s, excluding `i`. Including equal priorities is pessimistic, and safe.

```text
R⁰ = Cᵢ + Sᵢ
Rⁿ⁺¹ = Cᵢ + Sᵢ + Σⱼ∈hp(i) ⌈Rⁿ / Tⱼ⌉ · (Cⱼ + Sⱼ)
```

- **Iteration:** repeat until `Rⁿ⁺¹ = Rⁿ` (the result), or until `Rⁿ > Tᵢ`, which reports the response time as "more than Tᵢ".
- **Arithmetic** is in whole nanoseconds.
- **Missed deadlines:** `R > D` is **`E0603`**. The primary label is on `deadline …` in the task header, or on the period if no deadline was written.
  - The note starts `worst-case response time is R:` and then breaks `R` down as a table (section 12.2), indented two spaces inside the note.
  - The table has one row per non-zero term: `own execution` with `(@wcet, file:line)`, `own blocking` with `(uses block(t))`, and `interference <task>` with `(higher priority, N releases)`, or `1 release`.
  - The help says: "relax the deadline to at least R, or reduce the execution time of `i` or of higher-priority tasks".
  - `tests/ui/m1/e0603-deadline-miss.stderr` is the reference.
- **Priorities:** written priorities are used as given. Tasks without one are ordered deadline-monotonically below every written priority (section 7.1).
- **Labels and notes:**
  - Without a written deadline, the `E0603` label is on the period ("deadline 20 ms (the period)"), or on `min_interval` for a sporadic task.
  - An interfering task of equal priority is listed as `(same priority, N releases)`.
  - When the response time passes the period before settling, the note says "worst-case response time is more than T:", and the help asks to reduce execution times, since relaxing the deadline can't help.
- **Tasks without `@wcet`** are not analysed by `check`. A task with any higher-priority unanalysed task is also unanalysed. `aether report schedule` fills them in with an estimate from the simulator (section 12.3), which never makes an error; otherwise they are listed as assumptions with `?` in place of numbers.
  - **`W0606`** (from sitting 149): a system where some tasks have `@wcet` and others don't gets one warning from `check` and `build`, "the deadlines of system `S` are only partly checked: `a` and `b` have no `@wcet`", with a label "not analysed" at each of those tasks' names. A note names the tasks with `@wcet` that aren't analysed either, because a task without one can delay them. The exit code stays 0. A system with no `@wcet` at all gets no warning, and async tasks don't count. `tests/ui/m1/w0606-partly-checked.stderr` is the reference.
- **A wrong `@wcet`:** the analysis takes each `@wcet` on trust. The simulator reports an activation that runs for longer than its task's (section 11.1), and so does `aether report schedule` (section 12.3).

## 11. Command line

| Command | Does |
| --- | --- |
| `aether --version`, `aether --help` | As in sitting 1 |
| `aether check <file.ae>` | Parse, resolve, type-check and run every analysis except stack. Prints diagnostics to stderr |
| `aether check --message-format json <file.ae>` | The same check, printing diagnostics to stdout as JSON lines (section 12.1), for editors |
| `aether report memory <file.ae>` | Runs `check`, compiles the debug build in memory to measure stacks (section 10.1), then prints the memory report to stdout |
| `aether report assumptions [<file.ae>]` | Check, then list what the program takes on trust: for now each `fs.Durable.by_policy` (E.15). Exit 0 |
| `aether report size [<file.ae>]` | For a web page: builds the release module in a temporary directory and prints its download size and where the module's bytes go (D.9). Exit 1 with `E0507` after the report if it's over the budget; exit 2 for a program that isn't a web page |
| `aether report schedule <file.ae>` | Runs `check`, then prints the schedule report to stdout. Runs the program on the simulator, to estimate tasks without `@wcet` and to compare the declared ones with a run (section 12.3). For a Shrike-Lite program, times `aether monitor` saved from the board are used instead, when there are any, marked "measured on the board" |
| `aether build [--release] [--sim] [--out-dir <dir>] [--no-link] <file.ae>` | Runs `check`, compiles the program with the LLVM backend into `<dir>/<name>.o` (default `build/`), and links it with the runtime into the simulator program `<dir>/<name>`. From sitting 89, a native program (Appendix E.10) is linked into a Linux program instead, unless `--sim` asks for the simulator. `--no-link` stops at the object file. A program without a `system` has nothing to run, so linking it is an error. A program for the Shrike-Lite (Appendix B.2) is compiled for the RP2040 and linked into `<dir>/<name>.elf` and `<dir>/<name>.uf2` instead, and one for a web page (Appendix D) into `<dir>/<name>.wasm` and its loader `<dir>/<name>.js`. From sitting 98, a debug build carries debug information for a debugger, except for a web page (Appendix E.17) |
| `aether build --target windows [--release] [--out-dir <dir>] <file.ae>` | From sitting 141: builds a native program (`@profile(native)`) for Windows, as `<dir>/<name>.exe`, from Linux or WSL. It links with lld's MinGW driver, the Windows runtime (`cargo build-windows`) and MinGW-w64's libraries, from a release or as DEVELOPING.md says (`AETHER_MINGW_DIR` overrides); from sitting 145, no Visual Studio is needed. Any other program is a usage error. The program behaves as on Linux, except that sockets aren't there yet (`net.tcp` calls fail with `Failed`), and it runs on one core. Releases wait on a high-resolution waitable timer; Ctrl-C, Ctrl-Break and closing the console stop it between steps, like SIGINT and SIGTERM on Linux (WINDOWS.md) |
| `aether flash [--release] <file.ae>` | Builds a Shrike-Lite program like `build`, then copies the `.uf2` file to the board in USB boot mode (the `RPI-RP2` drive), waiting up to 2 minutes for it to appear. A board already running an Aether program is first restarted into boot mode over USB serial (opening its port at 1200 baud); otherwise hold BOOTSEL while plugging it in. A SimSat program is a usage error, and so is `aether sim` of a Shrike-Lite program |
| `aether monitor [--for <duration>] [--from <file>] <file.ae>` | The ground station for a program on the board (Appendix B.2): reads the board's USB serial port (in WSL, through PowerShell), prints its log and fault lines, and decodes the packets it writes to `usb` as `aether sim`'s ground side does (`[t] ground usb: …`). The board's measured times are saved, not printed, in `target/rp2040/timing.txt` (outside a project, `build/<file>.timing.txt`) for `report schedule`. `--for` stops after that much wall time; `--from` reads a saved capture of the port instead |
| `aether sim [--for <duration>] [--script <file>] [--trace] [--trace-file <path>] [--bridge <port>] [--link <port>] [--timing] [--jit] [--release] <file.ae>` | Runs `check`, builds the program in a temporary directory, and runs it on the simulator with `--summary` (section 11.2), passing on the other options. `--for` defaults to `10s`. Its output and exit code are the simulator's. `--jit` runs it in LLVM's JIT instead of building it (section 11.4) |
| `aether new <name>` | Creates a project (section 11.3) |
| `aether explain <code>` | Prints a longer explanation of a diagnostic code (section 14), with an example for the codes the demo shows. An unknown code is a usage error |

**Project mode:** `check`, `report`, `build` and `sim` may leave out the file inside a project (section 11.3).

**Exit codes:** 0 for success (warnings allowed), 1 if the program has errors, 2 if the command was used wrongly. The `report` commands print nothing to stdout if `check` finds errors.

### 11.1 The simulator program

This is the simulator as of the end of M1's runtime and demo rows.

- **Command line:** `<program> [--for <duration>] [--script <file>] [--timing] [--summary]`. A duration is one or more number-unit pairs, added up, with units `ns`, `us`, `ms`, `s`, `min` and `h`, spaces optional (`500ms`, `1.5 s`, `2 min 30 s`); `--for` defaults to `1s`. The program runs from time 0 until that time, exclusive.
- **`--script`:** runs a simulation script (section 11.2).
- **`--trace`:** prints scheduling events among the output, one line each: `[t] trace task: start`, or `start, D after its release` when it started late; `preempted`; `resumed`; `end, response R` (from its release); and `still running when the run ends`.
- **`--trace-file <path>`:** writes the run to `path` in the Chrome trace event format (JSON), which ui.perfetto.dev and chrome://tracing show as a timeline. Each task is a row, in the scheduler's order, with a bar for each stretch it ran; a last row, `ground`, has a mark for each packet received, and faults are marks on their task's row. Times are in microseconds.
- **`--bridge <port>`:** runs in real time and sends each packet the ground side receives to WebSocket clients on `127.0.0.1:<port>` (D.8).
- **`--link <port>`:** runs in real time and sends the same packets as bytes to TCP clients on `127.0.0.1:<port>`; what they send goes up the uplink (E.18).
- **`--summary`:** ends the output with `[time] finished|stopped early · N deadline misses · N faults · N packets received · N writes refused as busy`, where `time` is when the run ended and `stopped early` means a fault or error stopped it. A count of 1 is singular (`1 fault`). If any task ran for longer than its `@wcet`, the line also ends with ` · N tasks over their @wcet` (`1 task over its @wcet`). Script results come after it.
- **`--timing`:** at the end, whether the time ran out or the program stopped, one line per task in declaration order: `timing <system> <task> <activations> <longest> <own>`. `system` is qualified (`main.Obc`), and `longest` is the most processor time a finished activation took, in nanoseconds: only the time it ran, including a restart after a fault, not time spent waiting or preempted. `own` (from sitting 149) is the same without the time spent blocked in `Adc.read`, which is what `@wcet` declares; the board's lines (Appendix B.2) don't have it. This is the interface `report schedule` reads; it isn't meant for people.
- **Start:** each task's `owns`, then its `state`, in declaration order.
- **Releases:** a periodic task is released at 0 and every period after. A task released by `on ch.rx` is released when the channel has a message and `min_interval` has passed since its last release, at most once per instant; a message sent at an instant can release it at that instant.
- **Order:** released tasks run one at a time, highest priority first.
- **Time:** an activation takes simulated time from a cost model, not a measurement of any processor. Each AIR block costs its statement count plus one, at 10 ns each (100 MHz), so debug and release builds take the same time. An `Adc.read` takes 50 us; other runtime operations take none. Start takes no time.
- **Deadlines:** an activation still running at its deadline (its release plus the task's deadline, section 7.1) raises `TimingFault`: at its next loop iteration, or when it ends, if it ends later. The handler deals with it as with any fault, and it prints as `TimingFault`. A task released by a channel without `min_interval` has no deadline.
- **A wrong `@wcet`** (from sitting 149): when an activation's own execution passes its task's `@wcet`, the simulator prints `[time] warning task: ran for D, longer than its @wcet(C)`, once per task, at the end of the first such activation or of the run. Own execution is time on the processor, without preemption and without blocking: the time in `Adc.read` is `Sᵢ` in section 10.2, not `Cᵢ`. It isn't a fault, and the exit code doesn't change. The times are the cost model's above, so silence isn't proof that a `@wcet` holds on the processor that will run the program.
- **Preemption:** the start of each loop iteration, each `send` and `try_send`, and each `Adc.read` are preemption points. At one, if a task of higher priority has been released, it runs first, and the preempted task carries on afterwards. So a preemption happens at the first preemption point after the release. A periodic release that comes while the task's previous activation is still running is skipped.
- **Output,** on stdout, one line each:
  - a log call: `[time] level task: message`;
  - a fault: `[time] fault task: Type.Variant, what`, where `what` is `restarting`, `ignored` or `no handler; stopping`. Runtime faults print as `ArithmeticFault`, `ContractFault` or `TimingFault`;
  - an error the simulator can't go on from, such as a `block` channel that is full: `[time] error: why`.
  - `time` is a duration as in section 9.4.
- **After a fault:** `on fault restart` drops the task's `state` and makes it again; `on fault ignore` keeps it. Either way the fault counts in `fault_log`. A fault without a handler stops the program.
- **Exit codes:** 0 when the time runs out, 1 when a fault or error stops it, 2 for a bad command line or script, 3 when the time runs out but a script's expectation wasn't met.
- **The ADC:** `adc1` reads each channel's level at the pin as `round(v / 3.3 V × 4095)`, clamped to 0…4095, plus a step of one count every 100 ms that repeats every 1.6 s. Without a script, channel 0 is about 1.97 V, channel 1 about 1.62 V and the others half scale. Pins keep their level without showing it.
- **The UART link:** each UART has a 1 KiB transmit buffer that drains at 115 200 baud, 8N1: one byte every 86 805 ns. A write queues all its bytes, or returns `Busy` if they don't fit; while the link is down it returns `Disconnected`. Each byte reaches the ground side when it has been sent; a byte that arrives while the link is down is lost, along with the packet it belonged to.
- **The uplink** (from sitting 80): the ground side sends bytes up a UART, from a script's `send` (11.2) or the bridge (D.8). They travel at the same rate, one after another, and wait in a 256-byte receive buffer until `Uart.read` takes them. A byte that arrives while the link is down is lost. Bytes that don't fit when they're sent aren't sent, with a line that says so.
- **The ground side** reads each UART's bytes as CCSDS packets (section 3.10), using the length in the primary header, and prints a line at each packet's last byte:
  - a packet the program declares: `[time] ground uart1: Name seq=N field=value …`, fields in order. A quantity prints as in section 9.4 (`temp=21.48 °C`), an enum as its variant's name, and an integer as is;
  - a packet with a bad CRC: `[time] ground uart1: a packet for APID 0x042 with a bad CRC`;
  - an APID and kind no packet has: `[time] ground uart1: N bytes for APID 0x123, not a packet this program declares`;
  - a packet longer than 1024 bytes is skipped, with a line that says so;
  - what it sends up, as it sends it: `[time] ground uart2: sent Name seq=N field=value …`, or `sent` followed by the lines above for a bad CRC or an unknown APID, or `sent N bytes, too few for a packet`.

### 11.2 Simulation scripts and `aether sim`

A script is a text file of events and expectations, one per line; `#` starts a comment. Times are durations as in section 11.1, from the start of the run.

```text
at 0 s       adc1.ch0 = 1.975 V           # the voltage at the pin
at 2 s       adc1.ch0 ramp to 1.6 V over 4 s
at 5 s       uart1 disconnect
at 6 s       uart1 reconnect
at 7 s       adc1 stuck for 300 ms
at 8 s       adc1 fail for 250 ms
expect by 2 s   frames 2
expect by 6 s   fault PowerFault.LowBattery
expect by 9 s   log "downlink failed"
expect never    deadline_miss
expect never    fault SensorFault.Implausible
```

**Events,** `at <time> <event>`; at the same time, later lines win:

- `adc1.chN = V`: channel `N` (0 to 18) holds `V` at the pin, in `V` or `mV`.
- `adc1.chN ramp to V over T`: from its level then, linearly.
- `adc1 stuck for T`: reads repeat what they would have read at the start.
- `adc1 fail for T`: reads return `Err(.Timeout)`.
- `uartN disconnect`, `uartN reconnect`, for `uart1` and `uart2`.
- `uartN send Name field=value …` (from sitting 80): the ground sends the packet `Name`, which the program must declare, up the UART. Each field is given once, with no spaces: a quantity as a number in the unit the ground prints it in (`battery=3.95` for a `Volt` field `per 1 mV`), an enum by its variant's name, an integer as is. It's encoded as `encode` would (3.10), with the script's own sequence count, which starts at 0. A packet the program doesn't declare, a missing or unknown field, or a value that isn't one or doesn't fit, is a line `[time] ground uartN: can't send Name: why` at that time, and nothing is sent.

**Expectations,** `expect by <time> <what>` (seen by then) or `expect never <what>`:

- `deadline_miss`: a `TimingFault`.
- `fault [Name]`: a fault whose printed name starts with `Name`, or any fault.
- `log "text"`: a log line containing the text.
- `frames N`: at least `N` packets received by the ground side.

After the run, and after the summary line, each expectation prints `expect line L: met`, `expect line L: met at T`, or `expect line L: failed: why`. A script that can't be parsed is an error on stderr naming the line, with exit code 2.

**`aether sim`** prints what the simulator prints. `examples/obc/test/eclipse.sim` is the demo's script.

### 11.3 Projects

A project is a directory with a manifest, `aether.toml`, and an entry file, `src/main.ae`. Without a file, `check`, `report`, `build` and `sim` look for `aether.toml` in the current directory and then each directory above it, and use the nearest one's `src/main.ae`. Paths in diagnostics are relative to the current directory when the project is inside it. With neither a file nor a project, the command is a usage error.

```toml
[package]
name = "obc"            # letters, digits and `_`, starting with a letter
version = "0.1.0"

[target]
profile = "realtime"
arch = "host"
board = "SimSat"
```

- `[package] name` is required; `version` and `edition` are optional strings.
- `[target]` keys are optional, but if given must be the values above, or `arch = "rp2040"` and `board = "ShrikeLite"` for the Shrike-Lite (Appendix B.2). The program's `import boards.X` decides what it's built for; the manifest only describes it.
- **Build output:** a Shrike-Lite program goes in `target/rp2040/debug/` (`release`), as `<name>.elf` and `<name>.uf2`; a web page in `target/wasm32/debug/`, as `<name>.wasm` and `<name>.js`. A web page's manifest says `profile = "wasm-browser"` and `arch = "wasm32"`.
- **`[dependencies]`** (from sitting 75) lists other projects as `name = { path = "dir" }`, the path relative to the manifest. `import name.a.b` then loads the file `dir/src/a/b.ae`, and that file's own imports are found in `dir/src/` as well. Its modules are named `name.a.b`. A dependency written another way (a version string, say) is an error. The program is still one program: the dependency's modules are checked with the profile of the program that imports them.
- **`[budget] download`** (from sitting 76) is a web page's download budget, as a quoted whole number of `B`, `KiB` or `MiB` (`"150 KiB"`); D.9 says what it counts. The guide's other budget keys (`memory`, `flash`, `ram`) get a warning and are ignored.
- Other keys in these sections, and other sections (the guide's `[report]` and so on), get a warning on stderr and are ignored. Comments start with `#`. Values are strings in double quotes.
- **`build` in a project** names the program after the package and writes it to `target/host/debug/` (`target/host/release/` with `--release`) unless `--out-dir` is given. It then prints `Built <path>` on stderr.
- **`aether new <name>`** creates `<name>/aether.toml`, `<name>/src/main.ae` (the heartbeat from the guide's "Hello, Satellite", in a system named after the project: `hello_sat` gives `HelloSat`), and `<name>/.gitignore`. It prints `Created project ...` on stderr. An invalid name, or a directory that already exists, is an error.

### 11.4 Running in the JIT: `aether sim --jit`

From sitting 104. A tool for development: `aether sim --jit` runs a simulator program without writing or linking it. Programs are still compiled ahead of time for everything else; nothing in the language depends on the JIT.

- **What it does:** checks the program as `sim` does, compiles it into an LLVM module in memory, and measures its stacks from object code written to memory, so `E0501` is reported as usual and an over-budget program never runs. Then it runs the program's `main` in LLVM's JIT (MCJIT), in the `aether` process, with the same command line `aether sim` would give the built program.
- **The runtime** is the simulator's static library (`AETHER_RT_LIB`, or where `cargo build` leaves it), linked once into a shared library, `libaether_rt_jit.so`, next to it, and again whenever the static library is newer. The JIT loads it and finds the runtime's functions there.
- **Output and exit codes** are the linked simulator's. A test runs the demo with its eclipse script and a program a fault stops both ways and compares them.
- **Time:** the demo's `aether sim --for 10ms` took about 0.12 s with `--jit` and 0.45 s without, most of the difference being the link, on the development machine in WSL. The first run after the runtime changes takes about 2 s more, for the shared library.
- **Only on x86-64 Linux** so far, where the runtime's static library is position-independent.
- **Where it's used** (from sitting 105):
  - **`report schedule`** runs its estimating run this way (section 12.3), in a process of its own so the program's output doesn't mix with the report.
  - **The UI tests:** `run-pass` tests run their debug build with `aether sim --jit` and their release build linked, which must give the same output. So every such test also compares the JIT with a linked program.
- **`--timing`** on `aether sim` passes the simulator's `--timing` on (section 11.1), for tools such as `report schedule`.

## 12. Output formats

### 12.1 Diagnostics

```text
error[E0702]: peripheral `board.pins.pa5` is already owned
  --> tests/ui/m1/e0702-peripheral-owned-twice.ae:21:20
   |
12 |         owns led = board.pins.pa5.into_output()
   |                    -------------- first taken by task `heartbeat`
...
21 |         owns led = board.pins.pa5.into_output()
   |                    ^^^^^^^^^^^^^^ taken again by task `blink_fast`
   |
help: give the pin to one task, and send that task commands through a channel
```

1. **Headline:** `error[CODE]: message` or `warning[CODE]: message`.
2. **Location:** if the diagnostic has a location, `{pad}--> file:line:column` comes next, where `pad` is spaces as wide as the widest line number shown. Columns count characters from 1. `file` is the path as given on the command line, or for imported files, that path's directory joined with the import path. `/` is the separator on every platform.
3. **Snippet:** if there are labels, an empty gutter line `{pad} |` comes first. Then each labelled source line follows, in line order, as `{n:>pad} | {text}` with trailing whitespace removed.
   - Under each source line comes one row per label on that line, in column order: `{pad} | {spaces}{marks} {text}`.
   - The primary label's marks are `^` and secondary marks are `-`. There's at least one mark, and the space and text are left out if the label has no text.
   - **Gaps:** if two shown lines are 2 apart, the line between them is shown with no labels. If they are further apart, a line containing only `...` goes between them.
4. **Notes and help:** if there are any notes or help, an empty gutter line comes first (or nothing, if there's no snippet). Then come the notes, as `note: text`, then the help, as `help: text`. In multi-line text, each continuation line is indented by 6 spaces.
5. **Spacing:** each diagnostic ends with a newline, and multiple diagnostics are separated by one blank line.
6. **Order:** diagnostics are ordered by file, then line and column of the primary label. Files come in load order: the entry file, then imported files in the order their imports are first reached.
7. **Stopping:** after 20 errors the compiler stops and prints `error: too many errors; stopping after 20`.
8. **No wrapping:** the renderer never wraps lines. A message spans several lines only when its text contains newlines.
9. **Cascades:** an expression that already has an error has an error type. The error type is compatible with everything, so one mistake produces one diagnostic.

**JSON form.** With `--message-format json`, each diagnostic is one line on stdout:

```text
{"severity":"error","code":"E0111","message":"cannot find `totl` in this scope","file":"src/main.ae","labels":[{"line":3,"column":5,"width":4,"text":"not found","primary":true}],"notes":[],"help":["a similar name exists: `total`"]}
```

`code` and `file` may be `null`. Lines and columns count as in the text form, from 1, with columns in characters. The order is the same as the text form's, and there's no cap of 20.

The expected `.stderr` files in `tests/ui/m1/` are the reference examples. `compiler/aether_diag/tests/m1_examples.rs` checks that the renderer reproduces each one exactly.

### 12.2 Tables in reports

- Each column is left-aligned and padded to its widest cell, and columns are separated by two spaces.
- Table rows are indented two spaces, and trailing spaces are removed.
- **Sizes** print as `N B` below 1 KiB, and otherwise in KiB or MiB with one decimal: `1.0 KiB`, `16.3 KiB`.
- **Durations** print as in section 9.4.
- **Percentages** print with one decimal.

### 12.3 `aether report schedule`

```text
Schedule report · system Two · profile realtime

  task  prio  period  deadline  wcet  blocking  response  slack
  fast  3     5 ms    5 ms      1 ms  0         1 ms      4 ms
  slow  2     20 ms   20 ms     4 ms  0         5 ms      15 ms

  utilisation 40.0 % · all deadlines met

  assumptions (2):
    fast  @wcet(1 ms)  tests/ui/m1/report-schedule.ae:10
    slow  @wcet(4 ms)  tests/ui/m1/report-schedule.ae:13
```

**Rows:**

- Tasks are sorted by priority, highest first; ties go by declaration order.
- `period` is written `≥ T` for sporadic tasks.
- `prio` is the written priority, or `auto` for a task whose priority is assigned (section 7.1).
- `slack` is `D − R`.
- An unanalysed task shows `?` for `wcet`, `response` and `slack`.

**Summary line:**

- `utilisation` is Σ (Cⱼ + Sⱼ) / Tⱼ over analysed tasks.
- The line ends with `all deadlines met`, or with `N task(s) not analysed` when some aren't. (A missed deadline is an error, so it never reaches the report, unless it rests on an estimate.)

**Assumptions:** the section lists every `@wcet` and every task without one (`no @wcet`). It's left out if there are none.

**Estimates.** If a task has no `@wcet`, the command runs the program (debug) on the simulator for 10 s with `--timing` (section 11.1): in the JIT, as `aether sim --jit --timing` in a process of its own (from sitting 105, section 11.4), or for a program for a board, built for the simulator and linked. It uses each such task's longest measured activation as its execution time:

- The estimate, and every response and slack that depends on one (the task's own, or an interfering task's), is written with a leading `~`. A response that passes the period is written `> ~R`, with slack `< 0`.
- A task that was never released in the run stays unanalysed.
- **Declared `@wcet`s** (from sitting 149) are compared with the same run, so a program whose tasks all have `@wcet` is run too, unless it's native (a run reads and writes real files). On the simulator, `@wcet` is compared with the task's longest own execution (section 11.1). Times from a board include blocking, so they're compared with `@wcet` plus the task's blocking bound. For a board program without times from its board, nothing is compared, since the simulator's cost model isn't that processor's.
  - If one was exceeded, the summary line says `N @wcet(s) exceeded, so the responses don't hold` instead of `all deadlines met`. The assumption row reads `@wcet(C) exceeded: D measured, the longest of N activations in 10 s`, and the section ends with a line that says where the times came from. The table still shows the declared figures, and the exit code is 0. `tests/ui/m1/report-schedule-exceeded.stdout` is the reference.
- The summary line lists, joined by ` · `: `N deadline(s) missed by estimate`, `N task(s) not analysed`, or else `all deadlines met`; then `N execution time(s) estimated`.
- The assumption row reads `no @wcet; ~C measured, the longest of N activations in 10 s`, and the section ends with `(~: from the simulator's cost model, not a bound; add @wcet for a proof)`.
- An estimate never makes an error: `E0603` comes only from `@wcet`. If the program can't be built or run, a warning goes to stderr and the report is printed without estimates. `tests/ui/m1/report-schedule-estimates.stdout` is the reference.

### 12.4 `aether report memory`

```text
Memory report · system Mem · profile realtime

  stack   size
  sample  48 B
  total   48 B
  (debug build, compiled Aether code only; the runtime's own frames aren't counted)

  pools   slots  slot size  bitmap  total
  frames  8      128 B      8 B     1.0 KiB
  total                             1.0 KiB of 4.0 KiB

  static      item      size
  channel     readings  144 B
  task state  sample    4 B
  total                 148 B of 2.0 KiB
```

- Each `total` row ends with `of <budget>` when a budget is declared.
- The static table lists each channel (with its N × size(T) + 16 bytes) and each task's state. A pool's bitmap is included in its pool row, not here.
- Sections with nothing in them are left out.
- The stack table lists each task's stack (section 10.1) in declaration order. A system without tasks has no stack table.

### 12.5 `aether query`

From sitting 128, for editors. `aether query hover <file.ae> <offset>`, `aether query definition <file.ae> <offset>` and `aether query complete <file.ae> <offset>` answer for the byte `offset` of the file, with one line of JSON on stdout, or `null` when there's nothing to say. With `--stdin`, the file's text comes from standard input instead of the disk, so an unsaved buffer can be asked about; imported files are still read from disk.

- **Errors don't stop it:** the file is loaded, resolved and type-checked as far as each stage gets, and the answer uses what they found. A query exits 0 unless it's used wrongly (exit 2).
- **Ranges** are `{"start": [line, column], "end": [line, column]}`, 1-based, with columns in characters.
- **`hover`** gives `{"contents": markdown, "range": ...}`.
  - **A name of an item:** its declaration in an `aether` code block, without a function's body. A method or trait method also names its type or trait. Then the item's `///` lines, if any.
  - **A local:** `let`, `var`, `parameter` and the like, with its name and type.
  - **A built-in name or a module:** what it is.
  - **A method call:** the method's. A built-in method (`len`, `push`, ...) shows its signature and the receiver's type (from sitting 129).
  - **A field,** after `.` or in a struct literal: its declared type, its struct, and its own `///` lines.
  - **A keyword,** or a word that is one only in its place (`every`, `deadline`, `priority`, ...): what it does, in a line.
  - **Other expressions:** the type of the innermost one at `offset`.
- **`definition`** gives `{"file": path, "range": ...}` for the name where the item, local or field is declared. Standard modules (`net.tcp`, ...) are part of the compiler, not files, so their items give `null`.
- **`complete`** (from sitting 130) gives a list of `{"label", "kind", "detail", "docs", "group"}`: what could be typed at `offset`. The editor filters it by the word being typed.
  - **After `.`:** the members of what's before it.
    - **A value:** its fields, then its methods (with the default methods of the traits its type implements) and built-in methods, with types and signatures. Another module's private fields and `extend` methods are left out. References, owning pointers and `Slot`s are looked through.
    - **Other values:** a type parameter gives its bounds' methods, a channel `tx` and `rx`, `board` its peripherals, a `Gpio` its pins, and an iterator its methods. An enum gives its variants, and a type its functions without `self`. A type with `@derive(Default)` or `impl Default` also gives `default`. A service gives its functions (`log.` gives `debug`, `info`, `warn` and `error`), and a built-in type its own (`Vec.new`, `UInt8.clamp`). A module gives its items, or only its `pub` ones when it's another module.
  - **Anywhere else:** the names in scope. These are the locals declared before `offset` whose block (or loop, `match`, `if`, closure, function or task) holds it, nearest first, with a later one hiding an earlier one of the same name. A `let` doesn't see its own names. Then the module's items and imports, the built-in names, and the keywords. `group` is 0 to 3 in that order.
  - **A field's name in a struct literal:** the struct's fields not written yet.
  - **Half-typed code:** when nothing has been typed at `offset`, a placeholder name is put there before checking, so `reading.` and `let y =` parse. After `.`, if that gives nothing, the name is tried as a method call, which types what's before it even when it can't be kept (an iterator).
  - **Comments and literals:** in a `//` comment or inside a string or character literal, the list is empty.
  - **`kind`** is one of `field`, `method`, `function`, `variable`, `constant`, `struct`, `enum`, `enumMember`, `interface`, `module`, `keyword`, `typeParameter` and `value`.
- **`symbols`** (from sitting 138): `aether query symbols <file.ae> [--stdin]`, with no offset, gives the file's outline, for an editor's outline, breadcrumbs and "go to symbol".
  - **What it is:** a list of `{"name", "kind", "detail", "range", "selection", "children"}`. `range` covers the declaration and `selection` its name.
  - **The tree:**
    - the file's items;
    - a struct's or packet's fields, and an enum's variants;
    - the methods of an `extend` or `impl` block (named `extend Reading` or `impl Shape for Square`) or a trait;
    - a system's channels, pools, heaps, executor and tasks;
    - a device's registers and their fields;
    - a board's peripherals and settings.
  - **`kind`** is one of `function`, `method`, `struct`, `field`, `enum`, `variant`, `constant`, `type`, `trait`, `extend`, `system`, `task`, `channel`, `pool`, `heap`, `executor`, `device`, `register`, `board`, `peripheral` and `packet`.
  - **`detail`:** a function's parameters and result (`(&self, n: Size) -> Bool`), a field's or member's type as written, or a task's release (`every 100 ms`, `on to_health.rx`, `async`).
  - **Broken files:** it only parses, so a file with type errors has its outline too, and an item the parser skipped is left out.


### 12.6 `aether fmt`

From sitting 139. `aether fmt <file.ae|folder>...` lays files out in one style and rewrites the ones that change, naming each. `--check` changes nothing: it names the files that would change and exits 1 if there are any, for CI. `aether fmt --stdin` prints the text on standard input laid out, for editors.

- **What it keeps:** every token, every line break and every comment. Lines are neither joined nor split, so a layout can't change what a program means (2.6).
- **What it changes:**
  - **Indentation:** four spaces a level. One more inside each bracket, however many open on one line. One more for a line that carries on the line before, after a line ending in an operator, `=`, `=>`, `:`, `.` and the like (not `>`, which almost always ends a type). And one more for the lines of a task's or function's header before its `{`.
  - **Spaces between tokens:**
    - **None:** inside `( )` and `[ ]`; before `,`, `;`, `:` and `?`; around `.` after a value.
    - **One:** after `,`, `;` and `:`; around `=`, `==`, `!=`, `<=`, `>=`, `=>`, `->`, `+`, `/`, `%`, `||` and the assignment operators; inside `{ }`, except an import's `a.{B, C}`.
    - **As written:** where a token has two uses (`a - b` and `-b`, `Channel<T>` and `a < b`, `@derive` and `reg SR @ 0x00`, `a * b` and `*p`), a space stays if there was one.
  - **Blank lines:** a run of them becomes one; none at the start or end of the file, or just inside `{ }`.
  - **Comments:** a comment line takes the indentation of the code after it (one level in, before a `}`). A comment after code keeps its column, so lined-up comments stay lined up, unless the code now reaches it; then it and the comments lined up with it on the lines next to it move to one space after the longest line.
  - **Line endings** become LF, and a byte-order mark goes.
- **What it refuses:**
  - **A file with syntax errors** is left as it is, with an error that says so (`aether check` shows them).
  - **As a check,** the result is lexed again. Unless it has the same tokens and comments, the file is left alone with an error, which is a bug in `aether fmt`.
- **Line length:** lines aren't wrapped; that's for a later sitting.
## 13. Differences from the guide in M1

| Area | Guide | M1 |
| --- | --- | --- |
| Index out of bounds | `E0801` unless provable | Runtime check raising `ContractFault` (section 5.5) |
| Contracts (`requires`, `ensures`, `invariant`, `assume`) | Proven, checked or assumed | Not in M1. `requires` and `ensures` on a function, and `assert` as a statement (from sitting 149), are `E0190`, with help to check the condition in the body and raise a fault, or to use a range type |
| Closures, iterators, user generics, traits, `impl` | Yes | Not in M1. Use `for` loops. Generics, traits, closures and iterators came after M3 (Appendix F) |
| `async` tasks, `await` | Yes | Not in M1. The demo's `downlink` is a low-priority periodic task |
| `shared`, modes, `supervise` | Yes | Not in M1 (buffer goal). Per-task `on fault restart` or `ignore` only |
| Register access, `E0701` | Yes | `device` is parsed and validated; SimSat peripherals are built-in types |
| `restart` | Also re-initialises owned peripherals | Resets `state` only |
| Integer overflow | A fault in debug, checked statically where possible | Always a runtime `ArithmeticFault` (new name) |
| Struct layout | May reorder fields | Declaration order |
| `Duration` representation | Not stated | `Int64` nanoseconds |
| `Kelvin` (absolute) | Listed | Not in M1. `K` literals are `TempDelta` |
| Keywords as names | Examples use `mode` as a field and parameter name, though `mode` is reserved | Reserved keywords are never names. The demo's `mode` field and parameter are `op_mode` |
| Unknown WCET | Host-simulator estimate | Task not analysed until the simulator exists |
| Packet CRC | "Per format" | Always CRC-16/CCITT-FALSE after the fields |
| Fault count in telemetry | `log.count()` (packets chapter) | `fault_log.count()` |
| `E0603` headline | "... in mode `nominal`" | No mode in M1 |
| Notes and help | `= note:` style in places | Always `note:`/`help:` at column 0 |

## 14. Diagnostic codes in M1

`aether explain <code>` explains every code the compiler emits; a test checks none is missing.

Codes the guide already defines: `E0110` (from M2: a board module imported in a web page, Appendix D), `E0403` (from M2), `E0203`, `E0207`, `E0301`, `E0302`, `E0401`, `E0402`, `E0501`, `E0502`, `E0503`, `E0504`, `E0507` (from M2, Appendix D.9), `E0601`, `E0602`, `E0603`, `E0702`, `E0801` (from sitting 81: a constant index past the end of an array constant, section 3.2), `E0802`, `E0901`, `E1201` (from M2, Appendix D.5).

New codes this spec adds. Except the internal `E0001`, they are listed in the guide's diagnostics index (`docs/src/appendix/diagnostics.md`) too.

| Code | Message |
| --- | --- |
| `E0001` | Not implemented yet. Internal; no longer emitted since `aether check` became complete in sitting 25 |
| `E0101` | Syntax error: unexpected token, or a missing token |
| `E0102` | Invalid literal: too large, a bad escape, an unknown unit, or an out-of-range discriminant, APID or task duration |
| `E0103` | Unterminated string or character literal |
| `E0111` | Unresolved name |
| `E0112` | Unresolved import or module |
| `E0113` | Duplicate definition |
| `E0114` | Item, field or function is private |
| `E0115` | Attribute not allowed here, given twice, or required and missing |
| `E0116` | A type alias or constant refers to itself |
| `E0130` | `comptime assert` failed |
| `E0131` | Not a constant expression |
| `E0190` | Not supported yet. Names the feature and the milestone that adds it |
| `E0201` | Mismatched types |
| `E0202` | Wrong arguments or struct fields: count, unknown name, duplicate name, or a missing one |
| `E0204` | No such field, variant, method or associated function; or a method called through its type, or an associated function called on a value; or a method that can't be called through `dyn` (Appendix F.12) |
| `E0205` | Invalid `as` conversion |
| `E0206` | Unused value |
| `E0208` | `.await` outside an async function or task, or `uses await` on a function that isn't async (M2, Appendix D.4) |
| `E0209` | A value awaited that can't be, or an async call, `sleep` or `recv()` not awaited (M2, Appendix D.4) |
| `E0210` | An async function awaits itself, directly or through others (M2, Appendix D.4) |
| `E0211` | An `impl` that doesn't match its trait: a missing or extra method, a different signature, or more effects than the trait declares (Appendix F.5) |
| `E0212` | A type argument that doesn't implement a trait its parameter is bounded by (Appendix F.6) |
| `E0213` | A `spawn` on a task group whose argument isn't one call of an async function, or whose function returns a value or takes a reference (Appendix E.19) |
| `E0304` | A derive on a type with a field that doesn't support it |
| `E0305` | Cannot assign or mutably borrow through an immutable binding |
| `E0306` | Cannot move out of a borrow, a box, an array element, or a task's `owns` or `state` |
| `E0406` | `priority`, `deadline` or `@wcet` in a profile without real-time tasks (`wasm-browser`, from M2) |
| `E0407` | A misused executor: a second one in a system, a type other than `ThreadPerCore<cores = N>` (`N` from 1 to 1024, or `all`), `@executor` that doesn't name the system's executor or is on a periodic task, or a plain channel or pool in a system with an executor (Appendix E.20). A misused channel between cores: `PerCore` of something other than a channel or reply slots, in a system without an executor, with `overflow = block`, or with items that hold references, heap values or function values (E.21). Reply slots outside `PerCore` (E.22) |
| `E0505` | Static memory exceeds the budget |
| `E0506` | A value too big for its `Slot` (Appendix F.15) |
| `E0604` | `rx.take()` outside a task released by that channel |
| `E0605` | Deadline longer than the period |
| `W0606` | A warning: some of a system's tasks have no `@wcet`, so its deadlines are only partly checked |
| `E0703` | Malformed device declaration |
| `E0704` | A system's `board` isn't its first item, is given twice, or is missing where `owns` takes a peripheral |
| `E1202` | `extern "js"` or `@export(js)` in a program whose system isn't for a web page (M2, Appendix D.5) |
| `E1203` | `import net.tcp`, `net.ws_server` or `io.fs`, or `par`, `thread.scope` a task group's `spawn` or an executor, in a program whose system isn't native (M3, Appendix E.12, E.16, E.19, E.20, F.11) |
| `E1501` | A `par` body or spawned thread uses a value that isn't `Share`, or moves a value from outside into its threads; a spawned thread copying a value that isn't `Copy` (M3, Appendix E.16, F.11) |
| `E1502` | A value mutated from several threads of a `par` or a `thread.scope` at once, or a spawned thread changing its copy (M3, Appendix E.16, F.11) |
| `E1505` | A `Pending` write where a `Durable` one is needed (M3, Appendix E.15) |
| `E1506` | `return`, `break`, `continue` or `?` leaving a `par` body, or a `let` at the top of `par { }` (M3, Appendix E.16) |
| `E1507` | A `par` body or spawned thread that waits, blocks, allocates or uses hardware (M3, Appendix E.16, F.11) |

## 15. Open questions

1. **`ArithmeticFault`** is a new name. The guide says overflow is "a fault" without naming it. Keep it, or fold overflow into `ContractFault`?
2. **Fault count in telemetry:** `fault_log.count()` is new API, needed because `shared` isn't in M1. Is the name right?
3. **Report formats:** sections 12.3 and 12.4 add a `blocking` column, and a memory layout that differs slightly from the guide's illustrative examples. Should the guide be updated to match once these are built? Since sitting 49, the guide's "Hello, Satellite" page shows M1's real output, including the schedule report; the reports page (`docs/src/targets/reports.md`) and the onboard computer's reports are still the guide's illustrative versions.

## Appendix A. Collections in M1

| Type | Members |
| --- | --- |
| `Vec<T, N>` | `Vec.new()`, `push(&var self, x: T) -> Result<(), Full<T>>`, `len(&self) -> Size range 0..=N`, `get(&self, i: Size) -> T?` (needs `T: Copy`), iteration with `for x in &v` |
| `Ring<T, N>` | `Ring.new()`, `push_overwrite(&var self, x: T)` (drops the oldest when full), `len(&self) -> Size range 0..=N`, iteration with `for x in &r` (oldest first) |

`get` returns a copy because M1 can't return borrows. The guide's `&T?` form arrives with returned borrows.

## Appendix B. Boards

A program imports one board module. Its board decides what `aether build` makes: a simulator program for `SimSat`, an RP2040 image for `ShrikeLite`.

### B.1 `boards.SimSat`

The module `boards.SimSat` declares the board below, its peripheral types, and a built-in `take()` that is valid only as `board = SimSat.take()` in a system. After `import boards.SimSat`, `SimSat` names the module, so `SimSat.take()` and `SimSat.Adc` resolve through it.

```aether
board SimSat {
    adc1: Adc           // channels 0 to 18, 12-bit, 3.3 V full scale
    uart1: Uart
    uart2: Uart
    pins: Gpio          // pa0 … pa15, pb0 … pb15
}
```

| Type | Members |
| --- | --- |
| `Adc` | `read(&var self, ch: UInt8 range 0..19) -> Result<UInt16, AdcError> uses hw, block(50 us)` |
| `AdcError` | `Timeout`, with `@derive(Copy, Eq, Debug)` |
| `Uart` | `write(&var self, bytes: &[UInt8]) -> Result<(), UartError> uses hw`. Never blocks: it queues bytes on the simulated link (115 200 baud) and returns `Err(.Busy)` if they don't fit in the 1 KiB transmit buffer |
| | `read(&var self, buf: &var [UInt8]) -> Result<Size, UartError> uses hw` (from sitting 80). Never blocks: it moves the bytes that have arrived from the ground (11.1) into the start of `buf`, as many as fit, and returns how many, 0 if none. `Err(.Disconnected)` while the link is down. Bytes are a stream: a packet can take several reads |
| `UartError` | `Busy`, `Disconnected`, with `@derive(Copy, Eq, Debug)` |
| `Gpio` | Fields `pa0` … `pa15` and `pb0` … `pb15` of type `Pin` |
| `Pin` | `into_output(self) -> OutputPin uses hw` |
| `OutputPin` | `set_high(&var self)`, `set_low(&var self)`, `toggle(&var self)`, all `uses hw` |

### B.2 `boards.ShrikeLite`

The Vicharak Shrike-Lite: an RP2040 microcontroller (Cortex-M0+, 264 KB of RAM, 2 MB of flash) beside a small FPGA, which Aether doesn't use. Added after M1's planned work, from sitting 51.

```aether
board ShrikeLite {
    adc1: Adc           // channels 0 to 3 on GPIO 26 to 29, 4 the chip's temperature sensor
    usb: Uart           // the USB serial port
    pins: Gpio          // gpio0 … gpio29; the user LED is on gpio4, active high
}
```

The peripheral types and error enums are B.1's. As of sitting 57:

- **Pins:** work as on SimSat.
- **`Adc.read(ch)`:** channels 0 to 3 read GPIO 26 to 29, and 4 the chip's temperature sensor, as 12-bit counts of 3.3 V. Other channels, a conversion error or no result within 100 us return `Err(.Timeout)`.
- **The USB serial port:** the board shows up on the PC as a serial port (USB ID `2e8a:000a`). Everything it sends is lines of text, buffered in 4 KiB until the PC reads them:
  - log and fault lines, as `aether sim` prints them;
  - bytes written to `usb`, as `#<ns> <hex>`: when they were written, and the bytes;
  - every 10 s, each task's measured time, as `timing <system> <task> <activations> <longest ns>`.

  `usb.write` returns `Err(.Busy)` when the bytes don't fit in the buffer, as a full UART does on SimSat; with no PC reading, the buffer fills. A log line that doesn't fit is dropped. Opening the port at 1200 baud and closing it restarts the board into its USB boot loader. `usb.read` (from sitting 80) returns what the PC has sent, kept in a 256-byte buffer, the rest dropped when it's full; `aether monitor` doesn't send anything yet, and this hasn't been tried on the board.
- **Scheduling:** releases as in section 7, on the chip's 1 MHz timer. A released task of higher rank preempts the running one straight away, not at a loop iteration as on the simulator. Activations nest on one stack. Runtime operations on shared state (channels, pools, log lines, sequence counts) hold preemption off until they finish.
- **Deadlines:** as on the simulator, an activation still running at its deadline raises `TimingFault` at its next loop iteration, or when it ends, and then its `on fault` applies.
- **Measured times:** each activation's time on the processor, less the activations that preempted it. Interrupt handlers (USB, the timer) aren't taken off.
- **A panic or a hard fault in the runtime:** blinks the LED about 8 times a second. The LED is lit from reset until the program's first task changes it.

Not yet: a guard below the stack (an overflow runs into the runtime's statics), the runtime's own frames in `report memory` (about 290 bytes per preemption level in the debug runtime), and any peripheral beyond the board itself.

## Appendix C. The M1 demo program

This is the satellite onboard computer from the guide, cut to M1. The source lives in `examples/obc/`. The cuts are:

- **`downlink`:** a periodic task at the lowest priority instead of `async`.
- **`summarise`:** a `for` loop instead of an iterator chain.
- **Mode in telemetry:** always `Mode.Nominal`, since there are no modes yet.
- **Fault count:** read from `fault_log` instead of `shared` status.
- **Fault handling:** per-task `on fault` policies instead of `supervise`.

The `summarise` loop averages temperatures as differences from 0 °C, because absolute temperatures can't be added (section 5.3). It's a small, honest demonstration of affine units.

See `examples/obc/src/*.ae` for the full text, which `aether check` must accept by the end of sitting 27.

## Appendix D. Web pages (M2)

From sitting 58. A program whose systems have `@profile(wasm_browser)` is built as WebAssembly for a web page. The design is the guide's ("WebAssembly and the browser"); this appendix says what the compiler does so far.

### D.1 Rules

Tasks in a web page run on the browser's event loop. They are the tasks of section 7, periodic (`every`) and released by a channel (`on ch.rx min_interval T`), and from sitting 60 async tasks (D.4).

| Rule | Error |
| --- | --- |
| `priority`, `deadline` or `@wcet` on a task: there are no real-time tasks in a web page | `E0406`, at the clause |
| A task body, or anything it calls, has the effect `block`, bounded or not | `E0403` "effect `block` is not allowed in profile `wasm-browser`", at the operation in the body or at the call that leads to it |
| The same for `hw` | `E0403` |
| `import boards.X` in a program for a web page | `E0110` "module `boards.X` is not available in profile `wasm-browser`" |

| A loop with no bound (`loop`, `while` without `bound`) and no `.await` in it, in a task body or anything it calls: it never gives the page back | `E0504` "task `t` has a loop that never gives the page back", at the loop or at the call that leads to it |

- The real-time rule `E0402` and the schedule analysis (`E0603`) don't apply. A loop counts as waiting if an `.await` appears anywhere in its body, even on a path the loop may not take each time round; that case can still freeze the page.
- `report schedule` prints "not applicable" under the header. `report memory` works as in M1, with the profile in its header.

### D.2 Building and running

- `aether build` compiles for `wasm32-unknown-unknown`, links with `wasm-ld` against the browser runtime (`cargo build-browser`), and writes `<name>.wasm` and the loader `<name>.js`. A release build strips names and debug information and prefers the runtime's release build.
- The loader is an ES module. `start(options)` instantiates the module, calls its `main`, and then calls its export `aether_step` from `setTimeout`. `aether_step` runs every released task and returns the milliseconds until the next release. `start` resolves to `{ stop() }`.
  - `options.output(line)` receives log and fault lines (default `console.log`).
  - `options.wasm` gives the module's bytes instead of fetching `<name>.wasm` beside the loader, as in Node.
- **The module's interface,** which the loader provides and uses: it imports `aether.now()` (milliseconds, `performance.now()`) and `aether.write(ptr, len)` (a line, UTF-8). It exports `memory`, `main` and `aether_step`. JavaScript functions add the imports and exports in D.5.
- **Scheduling:** released tasks run one at a time to completion, the earliest release first, then in declaration order. A periodic release the page was too busy for is skipped, as on the simulator. `clock.now()` is nanoseconds since `main`, from `performance.now()`.
- **Faults** are handled by `on fault` as on the simulator. A fault with no handler stops the program: no more tasks run.
- `aether sim` and `aether flash` refuse a web page program (exit 2).

### D.3 Not yet

`select`, `with_timeout` and `send(x).await` on `block` channels are not implemented; async tasks in `@profile(realtime)` are `E0190`. D.5 lists what JavaScript functions don't do yet.

### D.4 Async functions and tasks

From sitting 60. Written as in the guide ("Async tasks"), with what M2 supports so far.

**Syntax.**

- `async fn name(params) -> T uses ... { body }` declares an async function, at the top level or in `extend`. It may declare the effect `await`; only an async function may (`E0208`).
- `async task name owns ... state ... on fault ... { body }` in a system declares an async task. It has no release: it starts once, when the system starts, after every task's `owns` and `state`, and runs until its body ends. `priority`, `deadline` and `@wcet` are `E0406` as for any task in a web page. In `@profile(realtime)` an async task is `E0190`.
- `e.await` is a postfix operator, binding like a method call: `words.rx.recv().await`, `c.bump_later(10 ms).await`.

**What can be awaited** (`E0209` otherwise), and only in an async function or task body (`E0208`):

| Expression | Type | Waits for |
| --- | --- | --- |
| `f(args).await`, `x.m(args).await`, `T.f(args).await` with `f` an `async fn` | `f`'s return type | `f` to return; a fault it raises propagates as from any call |
| `sleep(d).await`, `d: Duration` | `()` | the clock to read `now + d` (`ArithmeticFault` if that overflows) |
| `ch.rx.recv().await` | the element type | a message on `ch`, which it takes |

Each must be awaited where it's called: an async call, `sleep(d)` or `recv()` without `.await` right after it is `E0209`, as is `.await` on anything else. There are no future values.

- An async function may not await itself, directly or through other async functions: `E0210`, with the path. Its state lives inside its caller's (below), so it would have to contain itself.
- An endless loop must await (D.1, `E0504`).

**State machines.** AIR lowers each `.await` to a loop around one try, with `Suspend` when it can't finish:

- a call of an async function: `start[f](&var frame, args)`, then `poll[f](&var frame) -> T?`;
- `sleep`: `wait_until(until) -> Bool`;
- `recv`: `recv[ch]() -> T?`.

A suspended function continues at that loop next time it's polled. The function's **frame** holds its state number and every local that is live where some state resumes, besides `_0`, the parameters, the frames of the calls it awaits and any local that is borrowed. Its other locals are on the stack of one poll. An awaited call's frame is a local of its caller, so a task's frame contains every frame it can need, with a size known when the program is built. `aether debug air` prints each async function's frame and states.

**Running.** An async task's frame is static memory. `aether report memory` lists it as `async frame` in the static table, measured by the backend, and the static budget (`E0505`) counts it from `aether report memory` and `aether build` on.

The browser runtime polls an async task:
- when it has just started;
- when the channel it waits on holds a message;
- when the time it waits for has come.

These wake-ups join the other releases in `aether_step`, earliest first, so a message a periodic task sends wakes a waiting task in the same step. A poll that returns ends the task; a raise is handled by `on fault`. With `restart`, the state is made again and the body starts again from the top; with `ignore`, the body starts again with the state as it was. Either way it is polled again from the next `aether_step` on, so a task that raises as soon as it starts can't keep the page from running (from sitting 69; before, it could).

### D.5 JavaScript functions

From sitting 65. Written as in the guide ("Calling JavaScript", "Calling Aether from JavaScript"), with what M2 supports so far.

**Declaring.**

- `extern "js" { fn name(params) -> T uses ... }` at the top level declares functions written in JavaScript: signatures without bodies, one per line. A body is `E0101`, and so is `self`. Another language, as in `extern "C"`, is `E0190`.
- `@js(module = "./file.js")` on the block says which ES module has them, relative to the source file (`.js` or `.mjs`; otherwise `E0115`). Without it, the page provides them: `start({ js: { name } })`, or else a function `name` on `globalThis`, looked up at each call.
- The `uses` clause is the function's effects, since the compiler can't see inside it; `io` is accepted here and nowhere else in M2. A JavaScript function never raises.
- `@export(js)` on a top-level function makes it callable from JavaScript under its own name. Malformed, it's `E0115`; so is the attribute on a method. Two exports with one name are `E0113`; an exported `async fn` is `E0190`.
- These need a web page: in a program whose system has another profile, the first one is `E1202`. A program with no system that has any of them is a web module (profile `wasm-browser`).

**What crosses** (otherwise `E1201`, or `E0190` for what will later):

| Aether | WebAssembly | JavaScript |
| --- | --- | --- |
| `Int8` … `Int32`, `UInt8` … `UInt32`, and their ranges | `i32` | `number` |
| `Int64`, `UInt64` | `i64` | `bigint` |
| `Float32`, `Float64` | `f32`, `f64` | `number` |
| `Bool` | `i32`, 0 or 1 | `boolean` |
| `Str` | pointer and length, UTF-8 | `string`, copied |
| `&[T]`, `T` a number type, as a parameter | pointer and length | a typed array (`Uint8Array`, `Float64Array`, …) |
| `()` as the result | nothing | `undefined` |

- `E1201`: `&var T`, `Owned<T>` and a returned slice, which JavaScript could keep after the call; a quantity, whose unit would be lost (pass `x.value_in(mV)`); `Size`. A standard module may give an `extern "js"` function `&var [T]` of numbers, for JavaScript to fill during the call (`net.ws`'s `recv`).
- `E0190`: a `Str` returned by a JavaScript function, and every other type (structs, enums, `Option`, tuples, arrays).

**Calls into JavaScript.** Each `extern "js"` function is a WebAssembly import `js` / its qualified name (`main.draw`), which the loader supplies with a wrapper that converts the values. A string or slice argument is a view into linear memory, valid only during the call. An exception thrown by the function goes up through the program's frames to whatever called it; in a task, that stops the program.

**Calls from JavaScript.** Each export `f` has an entry point `js.f` with the values above, which calls `f`. The loader exports a function `f` that:

- copies string and array arguments into the runtime's 64 KiB scratch area (a `RangeError` if they don't fit), freed when the call returns;
- passes a string result through 8 bytes of the scratch area;
- throws an `Error` named `AetherFault` whose message is the fault (`ArithmeticFault`, `PowerFault.LowBattery`) if `f` raises. The fault doesn't count in `fault_log` and doesn't stop the program;
- throws if `start()` hasn't finished, or if calls between JavaScript and the program nest more than 16 deep.

A call can come while a task runs, from JavaScript the task called. Log lines from a call from JavaScript say `js` where a task's name would be.

**Building.** Besides `<name>.wasm` and `<name>.js`, `aether build` writes `<name>.d.ts`, the loader's TypeScript types, and copies each module named by `@js` to `js/<file>` beside the loader, which imports it from there. Two modules with the same file name are an error. A web module with no system still has `main` and `aether_step`, which do nothing, so the loader is the same; to link it, `aether build` needs at least one export.

**Not yet:** `@derive(Js)` structs, `JsValue`, `String<N>`, `Result` turned into a thrown error, `async fn` and `Promise` across the boundary, and the effects report's list of what JavaScript functions are assumed to do.

### D.6 The page's elements: `web.dom`

From sitting 69. A small part of the guide's `web.dom` ("A small web app"), written in Aether on top of D.5 and shipped inside the compiler.

**The module.** `import web.dom` makes `dom` name it. It is a standard module, like the boards (`E0112` for other `web.*` names), whose source is part of the compiler. Diagnostics inside it name the file `<std>/web/dom.ae`. In a program whose system isn't for a web page, the import is `E1202`.

| Item | What it does |
| --- | --- |
| `Element` | A handle to a DOM element: `Copy`, `Eq`. Its field is private |
| `Event` | `Click`, `Input`, `Change`, `Submit`, `KeyDown` |
| `dom.query(selector: Str) -> Element?` | The first element matching a CSS selector (`querySelector`) |
| `dom.create(tag: Str) -> Element` | A new element, not yet in the page |
| `dom.body() -> Element` | The page's `<body>` |
| `e.set_text(text: Str)`, `e.set_int(n: Int64)`, `e.set_number(x: Float64, digits: UInt8)` | Replace the contents with text (`textContent`); a number with `digits` after the point (`toFixed`) |
| `e.set_text_utf8(bytes: &[UInt8])` | Replace the contents with text given as UTF-8, such as a `net.ws` text message; invalid bytes show as U+FFFD (from sitting 82) |
| `e.set_attr(name: Str, value: Str)`, `e.set_class(name: Str, on: Bool)` | Set an attribute; add or remove a class |
| `e.append(child: Element)`, `e.remove()`, `e.clear()` | Add a child at the end; take the element out; remove its children |
| `e.value_number() -> Float64` | An input's value as a number; NaN if it isn't one |
| `e.next_event(event: Event)` (async) | Waits for the next such event on the element. A `Submit` doesn't submit the form |

The guide's `label.set_text(count)` with a number is `set_int` or `set_number` here: Aether has no conversion to text yet.

**Events.** `next_event` adds one listener per element and event, the first time, then waits with `js_event(key).await`. This awaitable is in the prelude of standard modules only; elsewhere it is `E0111`.

- An event calls the loader's `signal(key)`, which queues the key and schedules a step at once (`setTimeout(…, 0)`). Each step first gives the queued keys to `aether_js_signal`, so a signal never arrives while a task runs.
- A task waiting for the key is polled in that step. Signals for a task that is already woken but not yet polled are counted, so events that come together aren't lost.
- Events while a task isn't waiting for them are missed. A task waits for one event at a time; there is no `select` yet.

**Handles.** The loader keeps a table of elements; a handle is an index, 0 for none. Each element gets one handle, which is never freed or reused: a page that makes elements without end grows the table.

**Not yet:** the guide's `#html` templates, `JsValue`, reading an input's text, storage, and the rest of the DOM. The guide generates `web.dom` from WebIDL; here it is written by hand.

### D.7 A WebSocket client: `net.ws`

From sitting 71. A part of the guide's `net.ws` ("HTTP and WebSockets"), written in Aether like `web.dom` (D.6) on the browser's `WebSocket`. `import net.ws` makes `ws` name it; outside a web page the import is `E1202`.

| Item | What it does |
| --- | --- |
| `Socket` | A handle to a connection: `Copy`, `Eq` |
| `Error` | `Failed` (the connection couldn't be made), `Closed` |
| `Message` | `Text(n)`, `Binary(n)`: a message of `n` bytes (text as UTF-8), copied to the start of the buffer; `TooBig(n)`: longer than the buffer, dropped; `Closed` |
| `ws.connect(url: Str) -> Result<Socket, Error>` (async) | Opens a connection (`ws://` or `wss://`) and waits until it is open or has failed |
| `s.send_binary(bytes: &[UInt8]) -> Result<(), Error>`, `s.send_text(text: Str) -> Result<(), Error>` | Queue a message in the browser; they don't wait. `Err(Closed)` if the socket isn't open |
| `s.recv(buf: &var [UInt8]) -> Message` (async) | Waits for the next message and copies it into `buf` |
| `s.close()` | Closes the connection |

- **Messages wait.** The loader queues each socket's messages in order until `recv` takes them, so nothing is missed while the task does something else. Each arrival, the opening and the close signal the socket's key, as events do in D.6.
- **Differences from the guide:**
  - the guide's `ws.Socket<frame = 4 KiB>.connect(url"...")` is `ws.connect("...")` with a buffer the program owns;
  - `recv` gives a length rather than the text or bytes;
  - there's no `with_timeout`;
  - a close's reason isn't kept;
  - errors carry no detail, because the browser gives none.
- **Not yet:** the server side (`upgrade_websocket`), `net.http`, MQTT over WebSocket, and frames bigger than one message the program reads in parts.

### D.8 The dashboard and the simulator's bridge

From sitting 73. The ground station of the M1 demo, as a web page: `examples/web/dashboard`.

- **The bridge:** `aether sim --bridge <port>` runs the simulator in real time (simulated time waits for wall time) and serves WebSockets on `127.0.0.1:<port>`. Each packet the ground side receives goes to every connected client as one binary message, as it arrived, before the ground side checks it. A client that goes away is dropped at the next packet.
- **Log and fault lines** (from sitting 82): each of the program's log lines and fault lines goes to every client too, as a text message, exactly as printed (`[2.6 s] info uplink: command: mode Safe`), cut to at most 256 bytes between characters. The ground side's own lines, the summary and `--trace` lines don't.
- **Commands** (from sitting 80): each binary message a client sends goes up `uart2`, SimSat's uplink (11.1), as it is, when the simulator next looks (at least every time it runs a task). Clients must mask their frames, as browsers do. Text messages, pings and fragmented messages are ignored; an unmasked frame, or one over 256 bytes, closes the connection. The bridge prints one line on stderr when it starts; a port it can't listen on is exit 2.
- **The page:** its manifest depends on `examples/obc` (11.3), so `import obc.telemetry.{Housekeeping}` uses the satellite's own packet definition. A task connects with `net.ws`, decodes each message with `Housekeeping.decode`, and shows the mode, temperature, battery, sample count and faults with `web.dom`, counting packets and rejected messages. It reconnects a second after the simulator stops or before it starts.
- **Commanding:** the satellite declares a telecommand, `SetMode` (`examples/obc/src/commands.ae`, APID 0x043), and its `uplink` task reads `uart2`, decodes each whole `SetMode` and passes the mode to `build_telemetry`, which reports it in each housekeeping packet. In `Safe` mode the satellite saves power: `build_telemetry` sends a packet every 5 s instead of every second, the first one at the next release after the change, so the ground sees the change within a second (from sitting 82). On the page, a second task waits for the Send button, encodes a `SetMode` with the chosen mode and sends it on the connection the first task hands it through a channel. `examples/obc/test/command.sim` sends the same commands from a script. The page also shows the last five of the satellite's lines, with `e.set_text_utf8` (D.6), so a command is confirmed twice: by `command: mode Safe` at once, and by the next packet.
- **Running it:** `aether sim --for 600s --bridge 8090` in `examples/obc`, `aether build` in `examples/web/dashboard`, and the page served over HTTP (see the example's README).
- **Not yet:** a command counter or acknowledgement packet; the confirmation is the log line and the next packet. The page's URL is fixed, because Aether has no text formatting yet.

### D.9 Download size

From sitting 76. What a page downloads is the release build: `<name>.wasm`, its loader `<name>.js`, and the JavaScript modules in `js/`. The `.d.ts` file and the page's own HTML aren't counted.

- **Measured after gzip,** by a compressor in the compiler (DEFLATE with dynamic Huffman codes, the gzip format). On the examples its output is within about 1% of `gzip -9`, a little larger. The guide measures brotli, which is usually smaller; that isn't implemented.
- **`aether report size`** builds the release module in a temporary directory and prints:

  ```text
  Size report · system Dashboard · profile wasm-browser · release

    download        size      gzip
    dashboard.wasm  46.3 KiB  18.6 KiB
    dashboard.js    8.9 KiB   2.9 KiB
    total           55.2 KiB  21.5 KiB of 64.0 KiB

    dashboard.wasm by owner    size      share
    main                       3.0 KiB   7%
    net.ws                     887 B     2%
    generated by the compiler  105 B     <1%
    runtime                    33.3 KiB  72%
    data                       8.4 KiB   18%
    everything else            655 B     1%
    (gzip -9 as the compiler measures it; a server's brotli is usually smaller)
  ```

  These are the dashboard's numbers with the release runtime, measured at sitting 76. Without a budget, the total has no "of" and a last line says how to set one.
- **Owners:** the module is linked a second time, from the same object file, keeping function names. Each function's code goes to the program module whose name begins its name (the longest such module), to "generated by the compiler" (names starting `aether.`: packet codecs, task setup, state machines, comparisons), or else to the runtime. Release builds inline small functions, so their code counts toward their callers: `web.dom`'s wrappers usually show as `main`. "data" is the data section, and "everything else" is the other sections (types, imports, exports, the function table and so on). Only the module is split; the gzip column is per file, because compression can't be divided between owners.
- **The budget:** `aether build --release` in a project with `[budget] download` measures the files it wrote. Over the budget is `E0507` "download size N exceeds the budget of M", with a note naming the module's three largest owners, and the `.wasm` file is removed. Debug builds aren't checked; they carry debug information no page should ship.
- **Not yet:** the guide's `--why` and `--diff`, sizes per chunk, `[budget] memory`, and the size of board programs.

## Appendix E. Native programs (M3)

From sitting 83. M3 adds the `native` profile, for programs that own a computer or a share of one, such as the ground station. Native programs run on the simulator's platform (`aether sim`), and from sitting 89 on Linux too (`aether build`, E.10).

### E.1 The `native` profile

- `@profile(native)` on a system, and `profile = "native"` in `aether.toml`.
- Tasks follow the `realtime` rules (section 7), and the schedule is analysed the same way. The schedule report ends with a note that the analysis is advisory, because the operating system can delay any task.
- Async tasks are allowed from sitting 90 (E.11); before that they were `E0190`.
- Heaps are allowed (E.2). From sitting 88 they're allowed in `wasm_browser` too (E.9); in `realtime` a `heap` is `E0403`, with help suggesting a `pool`.
- From sitting 88, a task with a written `deadline` must not allocate from a heap (`E0405`, E.8).

### E.2 Heaps

```aether
@profile(native)
system Store {
    heap main: Heap<limit = 64 MiB, exhausted = raise>
    heap cache: Heap<limit = 512 KiB, exhausted = error>
}
```

- `heap` is a keyword only as a system item.
- `limit` is a `Bytes` constant of at least 1 byte (`E0201` for another type, `E0102` below 1 byte).
- `exhausted` says what growing a collection does when the heap is at its limit:
  - `raise` raises `MemoryFault.Exhausted`;
  - `error` makes growing operations return `Result<(), OutOfMemory<T>>`, with the value back (E.4).
- Mistakes:
  - another policy is `E0202`;
  - a missing `limit` or `exhausted` is `E0202`;
  - a type other than `Heap` is `E0201`.
- Heap names share the system's namespace with channels and pools (`E0113`).
- `aether report memory` lists each heap with its limit and policy. Heaps aren't analysed for a worst case, because their size depends on the data.
- **At run time** (from sitting 84), the runtime counts the bytes each heap has given out, and refuses to grow past its limit. A heap's memory comes from the simulator's allocator, or in a web page from the runtime's own (E.9).

### E.3 The `alloc` effect

- `uses alloc(h)` names a heap (or a pool) of the program. Heap names are visible in every module's `uses` clauses, though they're declared in a system.
  - An unknown name is `E0111`, with a note listing the heaps.
  - `alloc` without a name is `E0202`.
- **Inference:** a call to a function that declares `alloc(h)` for a heap counts as `alloc(h)` for the caller, as a declared `block(t)` does. So does `push` on a `List<T, in h>` (E.4).
- Public functions must declare it (`E0401`, as in section 8.1). The suggested clause lists effects in this order: `hw`, `block`, `alloc`, `raise`.
- A pool's `take` is still not tracked as `alloc(p)` (section 8.1), so declaring `alloc(p)` for a pool is allowed but not required.

### E.4 `List`

From sitting 84. `List<T, in h>` is a growable list whose buffer is in heap `h`.

```aether
fn record(log: &var List<Reading, in main>, r: Reading) uses alloc(main) {
    log.push(r)
}
```

- **The type:** `in h` names one of the program's heaps.
  - Without it, `List<T>` is `E0202` ("`List` needs the heap it allocates from"). `@default_alloc` comes in sitting 87.
  - An unknown heap is `E0111`.
  - Other generic types don't take `in h` (`E0202`).
- **Values:** a list owns its buffer, so it moves (section 9.1), is never `Copy`, and frees its buffer when dropped. That includes a raise ending the activation and `on fault restart` resetting a task's `state`.
- **`List.new()`** takes its element type and heap from the context, like `Vec.new()`. It doesn't allocate. It's allowed as a task's `state` initialiser.
- **Methods:**

  | Method | Result |
  | --- | --- |
  | `push(x)` on `&var self` | `()` with `exhausted = raise`; `Result<(), OutOfMemory<T>>` with `exhausted = error` |
  | `pop()` on `&var self` | `T?`: the last element, moved out |
  | `len()` | `Size` |
  | `get(i)` | `T?`, for `Copy` elements |

- **Iteration:** `for x in &list` gives `&T`, in order.
- **Growing:** `push` doubles the capacity from 4. If the heap can't give the new buffer, the list is unchanged.
  - With `exhausted = raise`, `x` is dropped and `push` raises `MemoryFault.Exhausted`.
  - With `exhausted = error`, it returns `Err(OutOfMemory(x))`. `OutOfMemory(p)` is a pattern, like `Full(p)`.
- **`MemoryFault.Exhausted`** is a runtime fault, like `ContractFault`: it isn't declared in `raise` clauses, `on fault` handles it, and without a handler it stops the simulation.
- **Indexing** (from sitting 85): `list[i]` reads or assigns an element, or calls a method on it, after a check that `i < len()`: otherwise `ContractFault`. Moving a non-`Copy` element out is `E0306` ("cannot move ... out of a list element"); borrow it with `&list[i]`. Slicing a list (`list[a..b]`) is `E0190`.
- **Not yet:** `with_capacity_in`, iteration with `&var`, and `{list:?}`.

### E.5 `Text`

From sitting 85. `Text<in h>` is UTF-8 text in heap `h`.

```aether
var line: Text<in main> = Text.new()
line.write("order {id}: {qty} x {price}")
line.push_str(", paid")
log.info("{line}")
```

- **The type:** it needs `in h` like `List` (E.4), moves, is never `Copy`, and frees its buffer when dropped. `Text.new()` takes its heap from the context; it's allowed as a task's `state` initialiser.
- **Methods:**

  | Method | Result |
  | --- | --- |
  | `write("...")` on `&var self` | Appends a format string, with the placeholders `log` takes (section 9.4) |
  | `push_str(s: Str)` on `&var self` | Appends `s` |
  | `push(c: Char)` on `&var self` | Appends `c` |
  | `len()` | `Size`: the length in bytes |
  | `clear()` on `&var self` | Empties it, keeping its buffer |

- **Growing:** `write`, `push_str` and `push` produce `alloc(h)`, and return `()` with `exhausted = raise` (raising `MemoryFault.Exhausted` when the heap is full) or `Result<(), OutOfMemory<()>>` with `exhausted = error`. A write is all or nothing: when it fails, the text is unchanged.
  - `write`'s argument must be one string literal (`E0202`).
  - A text written into itself (`t.write("{t}")`) reads it as it was before the write.
  - The resolver runs before types are known, so it reads the string literal of any `value.write("...")` call as a format string, whatever the value's type.
- **Printing:** `{t}` prints a text in `log` and in `write`, as does `{r}` with `r: &Text`.
- **Not yet:** using text in web pages (`web.dom`, `net.ws`) and taking a `Str` from it, which needs borrowed strings. From sitting 86, `Text` is `Eq` and `Hash`, so `==` compares two texts.

### E.6 `HashMap`

From sitting 86. `HashMap<K, V, in h>` maps keys to values, in heap `h`.

```aether
@derive(Hash, Eq, Copy)
struct Sku { shop: UInt16; item: UInt32 }

var stock: HashMap<Sku, UInt32, in main> = HashMap.new()
let _ = stock.insert(Sku { shop: 1, item: 42 }, 10)
```

- **The type:** it needs `in h` like `List` (E.4), moves, is never `Copy`, and frees its memory when dropped. `HashMap.new()` takes its types from the context.
- **Keys** must be `Hash` and `Eq` (`E0201` at the method that hashes them, with help to derive them). `@derive(Hash)` is new: integers, `Bool`, `Char`, `Str`, `Text`, and tuples, arrays, structs and enums of them are `Hash`; floats and quantities aren't (`NaN` isn't equal to itself). A derive on a type with a field that isn't `Hash` is `E0304`.
- **Methods:**

  | Method | Result |
  | --- | --- |
  | `insert(key, value)` on `&var self` | `V?`, the old value, with `exhausted = raise`; `Result<V?, OutOfMemory<(K, V)>>` with `exhausted = error`. Replacing a value keeps the stored key |
  | `get(&key)` | `V?`, for `Copy` values |
  | `contains_key(&key)` | `Bool` |
  | `remove(&key)` on `&var self` | `V?` |
  | `len()` | `Size` |
  | `clear()` on `&var self` | `()`: drops the entries, keeping the memory (from sitting 87) |

- **Iteration:** `for e in &map` gives `&(K, V)`, in insertion order. Removing an entry moves the last one into its place.
- **Growing:** `insert` produces `alloc(h)`. When the heap can't grow the map, the map is unchanged, and the entry is dropped (`raise`, then `MemoryFault.Exhausted`) or given back (`error`).
- **The table:** entries are kept in insertion order, with an index probed linearly from the key's hash and at most half full (7/8 before sitting 131). From sitting 131 each index slot is 8 bytes: the entry's position and 32 bits of its key's hash, so a probe reads an entry only when the hashes match, and growing the index doesn't hash the keys again. That costs memory from the map's heap: about 16 bytes of index per entry, and while the index grows the old one is still there. A 256-byte heap holds a 4-entry map of 16-byte entries, where it held 8. From sitting 132, `get`, `contains_key` and `insert` probe the index in compiled code, with the key's hash and `==` as direct calls; an insert of a new key, and `remove`, call the runtime, which gets the hash already worked out. This isn't the guide's Swiss table. The hash is fixed (not seeded), so a program that takes keys from untrusted input can be slowed by keys chosen to collide.
- **Not yet:** `HashSet`, `entry()`, `get` for values that aren't `Copy`, `new_in`, and a seeded hash.

### E.7 `@default_alloc`

From sitting 87. `List` also gets `clear()`, which drops its elements and keeps its buffer, as `Text`'s does.

`@default_alloc(h)`, written before a file's first item, makes `List<T>`, `Text` and `HashMap<K, V>` without `in ...` mean `in h` within that file.

```aether
@default_alloc(main)

fn total(xs: &List<UInt32>) -> UInt32 { ... }
```

- It covers only types written in that file. Signatures still declare `uses alloc(main)` (E.3).
- **Mistakes:** an unknown heap is `E0111`; anything but one heap's name is `E0202`; writing it after the first item, or twice, is `E0115`. Without it, a collection with no heap is `E0202`, and the help now mentions `@default_alloc`.


### E.8 Allocation in tasks with a deadline (`E0405`)

From sitting 88. A heap's allocation time has no bound, so a task whose header has a written `deadline` must not allocate from a heap: growing a `List`, `Text` or `HashMap`, or calling a function that does (`alloc(h)`, E.3).

```aether
task mix every 10 ms deadline 5 ms {
    voices.push(v)        // E0405
}
```

- The message is "real-time task `mix` allocates from `main`, which has no time bound". The label is on the operation, or on the call in the task body that leads to it, with a note giving where the allocation is.
- Notes say the heap is a general-purpose `Heap` with unbounded allocation time, and that a slow allocation can make the task miss its deadline. The help suggests a task without a written `deadline`, a fixed-size `Vec` or a `pool`.
- **Only a written `deadline` counts.** The guide applies the rule to every real-time task. But until async tasks arrive (M3's executor row), every task in a native program is a real-time task, so the guide's rule would forbid allocation altogether. A task without a written deadline still has its period as its deadline for the schedule analysis and `TimingFault` (section 7), so the compiler doesn't promise its allocations are timely. Writing `deadline` is how a task asks for the check.
- Web pages have no deadlines (`E0406`), so `E0405` doesn't arise there.

### E.9 Heaps in web pages

From sitting 88. A `wasm_browser` system may declare heaps, and use `List`, `Text`, `HashMap` and `@default_alloc` as a native program does.

- The browser runtime has its own allocator: blocks of powers of two from 8 bytes, taken from memory the module grows into with `memory.grow` and reused through a free list per size. Memory is never given back to the page, and a block can be up to twice the size asked for. A heap's `limit` counts the bytes the program asked for, not the blocks.
- A program without heaps doesn't link the allocator. The M2 demo's page grew by 0.1 KiB, for the runtime's check for a text write in progress and the `MemoryFault.Exhausted` name.
- The runtime's `Text` and `HashMap` use 64-bit sizes on every target, as the compiler's `Size` does.

### E.10 Running on Linux

From sitting 89. `aether build` links a native program with the operating-system runtime into a Linux executable, `<dir>/<name>`. `aether sim`, and `aether build --sim`, still build it for the simulator.

```text
$ aether build examples/native/tally/src/main.ae
$ build/main --for 250ms
[90.641 ms] info count: after 10: Boot=1 Sample=8 Error=1
[190.767 ms] info count: after 20: Boot=1 Sample=17 Error=2
```

- **The command line:** `program [--for <duration>]`. Without `--for` the program runs until it's stopped, or until nothing can run again. A bad command line exits with 2, a fault that stops the program with 1, and otherwise the exit code is 0.
- **Time** is the system's monotonic clock, from when the program started. Log and fault lines are as in the simulator (section 11), with real times.
- **Scheduling:** one thread runs every task. Released tasks run one at a time to completion: the highest priority first, then the earliest release, then declaration order. Nothing preempts a running activation, so the schedule report's analysis, which assumes preemption, is advisory (E.1). A release the program was too busy to run is skipped. Between releases the program waits in `epoll_wait`, on a `timerfd` set to the next release (from sitting 91).
- **Signals** (from sitting 91): SIGINT (Ctrl-C) and SIGTERM end the program between steps, after the running activation or poll finishes. It prints `[t] stopped by SIGINT` (or `SIGTERM`) and exits with 128 plus the signal's number: 130 or 143. A long activation delays the signal until it ends, which its deadline bounds; SIGKILL and SIGQUIT end the program at once, without the line.
- **Deadlines:** an activation still running at its deadline raises `TimingFault`, at its next loop iteration or as it ends, as in the simulator (section 7). `on fault` applies as usual.
- **Loop steps** (from sitting 131): the runtime's flag `aether_rt_ticking` counts the activations running with a deadline. A function reads it once as it starts: one thread runs every task to completion, so it can't change during a call. Each loop iteration calls into the runtime to check the deadline only when the flag isn't 0. In a task without a deadline, such as an async task, a loop step costs a test of a value the loop doesn't change, rather than a call, and LLVM can make a copy of the loop without the test (`bench/` measures the difference). On the simulator and the RP2040, every loop step still calls the runtime, which may preempt there; a web page has no deadlines, so its loops don't check at all.
- **Optimisation:** `--release` optimises a native program with LLVM's `default<O3>` pipeline, whose loop unswitching makes that copy. The simulator, the RP2040 and web pages keep `default<O2>`, for smaller code.
- **Heaps** use the system's allocator, with each heap's `limit` counted as in the simulator.
- **The runtime** is `aether_rt` with the `os` feature, built by `cargo build-os` (DEVELOPING.md). It shares its event loop with the browser runtime.
- **Linking** (from sitting 144): a native program is one static executable, linked against musl, so it runs on any x86-64 Linux.
- **Not yet:** other operating systems. Sockets joined the `epoll` instance in sitting 92 (E.12), and files came in sitting 94 (E.14).

### E.11 Async tasks in native programs

From sitting 90. A native system may have async tasks, written as in a web page (Appendix D.4): `async task name { ... }`, with `.await` on `rx.recv()` and `sleep(d)`.

```aether
async task work {
    loop {
        let j = jobs.rx.recv().await
        log.info("job {j}")
    }
}
```

- **In the background:** an async task runs when no real-time task is ready. It ranks below every real-time task (rank 0 in `aether debug air`), has no deadline, and isn't in the schedule analysis. A real-time task preempts it on the simulator, at a loop iteration; on Linux nothing preempts (E.10), so it runs until it waits.
- **Clauses:** `priority`, `deadline` and `@wcet` on an async task are `E0406` "`priority` is for real-time tasks; `a` is an async task", with help to remove the clause or make the task periodic.
- **Loops** must wait: a loop that never reaches an `.await` is `E0504` "async task `t` has a loop that never gives way", with a note that async tasks take turns on one event loop. A loop with a bound is fine. Blocking without a bound is `E0402`, as for a real-time task.
- **Allocation:** with no deadline, an async task may allocate from a heap (`E0405` doesn't apply, E.8).
- **Running:** the body starts when the program starts; each turn polls it until it waits, returns or raises. A task waiting on a channel is polled again when the channel holds a message, and one waiting on `sleep` when its time comes. `on fault restart` makes its state again and starts the body again; without `on fault`, a fault stops the program (`E0901` as for any task).
- **The same lines on both platforms:** `aether sim` polls it on simulated time, and the Linux program on the real clock, through the same event loop as a web page. A test checks that `tests/ui/native/async.ae` prints the same lines on both.
- **Not yet:** `priority background` written out, `select` and `with_timeout`. Waiting on sockets came in sitting 92 (E.12).

### E.12 TCP sockets: `net.tcp`

From sitting 92. `import net.tcp` gives a TCP server in a native program. Its functions are written in Aether, in the standard module, over the runtime's sockets (below).

```aether
import net.tcp

@profile(native)
system Echo {
    async task serve {
        let listener = match tcp.listen(7007) {
            Ok(l) => l,
            Err(e) => {
                log.error("can't listen: {e:?}")
                return
            }
        }
        var buf: [UInt8; 1024] = [0; 1024]
        loop {
            let conn = match listener.accept().await {
                Ok(c) => c,
                Err(_) => return,
            }
            loop {
                let n = match conn.read(&var buf).await {
                    Ok(n) => n,
                    Err(_) => 0,
                }
                if n == 0 {
                    break
                }
                let _ = conn.write_all(&buf[0..n]).await
            }
            conn.close()
        }
    }
}
```

- **The module:**

  | Item | Does |
  | --- | --- |
  | `tcp.listen(port: UInt16) -> Result<Listener, Error>` | Listens on every IPv4 address; port 0 lets the system choose |
  | `listener.port() -> UInt16` | The port it listens on |
  | `listener.accept().await -> Result<Stream, Error>` | The next connection |
  | `tcp.connect(host: Str, port: UInt16).await -> Result<Stream, Error>` | Connects to `host`, an IPv4 address such as `127.0.0.1` or `localhost`; names aren't looked up (from sitting 100) |
  | `stream.read(&var buf).await -> Result<Size, Error>` | Waits until something arrives and copies it to the start of `buf`: the count, or 0 once the other side has finished sending |
  | `stream.write_all(bytes).await -> Result<(), Error>` | Sends all of `bytes`, waiting while the connection's buffer is full |
  | `stream.write_str(text).await -> Result<(), Error>` | Sends all of a `Str`, as UTF-8 (from sitting 93) |
  | `listener.close()`, `stream.close()` | Closes it |

  `Error` is `AddressInUse`, `Closed` (reset or closed by the other side), `Refused` (nothing listens where `connect` went, from sitting 100), `Unsupported` (the simulator) or `Failed`. `Listener` and `Stream` are `Copy` handles; nothing closes them but `close()`.
- **Native only:** `import net.tcp` (or `net.ws_server`, E.13, or `io.fs`, E.14) in a program for another profile is `E1203` "`net.tcp` is for native programs, but the program's profile is `wasm-browser`", with help to use `@profile(native)`, or `net.ws` in a web page.
- **On Linux,** each socket is non-blocking and in the event loop's `epoll` instance (E.10), edge-triggered, under a key of its own. An operation that would block waits for the key and tries again; the loop signals the key when `epoll` reports the socket. With nothing scheduled but sockets open, the loop waits for them instead of ending.
- **On the simulator** there are no sockets: `listen` returns `Err(Error.Unsupported)`, and the program goes on.
- **How it's built:** two things only standard modules may use.
  - `extern "rt" { fn name(...) -> T }` declares the runtime's C function `aether_rt_<name>`. Integers narrower than 32 bits and `Bool` cross as 32-bit integers, `Str` and slices as a pointer and a 64-bit length. Elsewhere it's `E0190` "`f` is in an `extern "rt"` block, which only the standard library may have".
  - `io_event(key).await` waits until the runtime signals `key`, as `js_event` does in a web page (D.6).
- **Not yet:** one task serves one connection at a time (there's no way to start a task per connection), host names in `connect`, listening on addresses other than "every IPv4 address", IPv6, timeouts (`with_timeout`), and UDP.

### E.13 WebSocket servers: `net.ws_server`

From sitting 93. `import net.ws_server` turns a `net.tcp` connection into a WebSocket (RFC 6455), server side, for native programs. It's written in Aether over `net.tcp`; the runtime only works out the handshake's answer (with the SHA-1 and base64 the simulator's bridge uses).

```aether
async fn serve(conn: tcp.Stream) {
    let ws = match ws_server.accept(conn).await {
        Ok(s) => s,
        Err(_) => return,
    }
    let _ = ws.send_text("hello").await
    var buf: [UInt8; 1024] = [0; 1024]
    loop {
        match ws.recv(&var buf).await {
            ws_server.Message.Text(n) => log.info("{n} bytes of text"),
            ws_server.Message.Binary(n) => {
                let _ = ws.send_binary(&buf[0..n]).await
            }
            ws_server.Message.TooBig(n) => log.warn("dropped {n} bytes"),
            ws_server.Message.Closed => break,
        }
    }
}
```

- **The module:**

  | Item | Does |
  | --- | --- |
  | `ws_server.accept(stream).await -> Result<Socket, Error>` | Reads the HTTP upgrade request and answers `101 Switching Protocols`. Anything else is answered `426 Upgrade Required` and closed: `Err(NotWebSocket)`, as is a request over 4 KiB |
  | `ws.send_text(text: Str).await`, `ws.send_binary(bytes).await` | One unmasked frame each, any length; `Err(Closed)` if the connection has gone |
  | `ws.recv(&var buf).await -> Message` | The next message, unmasked into the start of `buf`: `Text(n)`, `Binary(n)`, `TooBig(n)` (longer than `buf`: read and dropped) or `Closed` |
  | `ws.close()` | Closes the connection, without the closing handshake |

- **On the way, `recv`:**
  - answers a ping with a pong of the same payload, and drops pongs;
  - answers a close with a close, then returns `Closed`;
  - treats a fragmented or unmasked frame, or one with an opcode it doesn't know, as the end of the connection: it closes it and returns `Closed`.
- **Checked** with a raw client (handshake, greeting, echo, ping, a message too big for the buffer, close, a plain HTTP request) and with headless Chromium's `WebSocket`, which the test runs when there is one.
- **Not yet:** fragmented messages, close codes and reasons, more than one client at a time per task (as E.12), `wss://` (TLS), and receiving text into a `Str` or `Text`: messages arrive as bytes.

### E.14 Files: `io.fs`

From sitting 94. `import io.fs` opens files, in native programs. Like `net.tcp` it's written in Aether over a few runtime calls; on the simulator the files are the same as on Linux. `io` is now a standard root, as `net` is: a project's own module can't be called `io`.

```aether
let passes = match fs.open("passes.log", fs.Access.Append).await {
    Ok(f) => f,
    Err(e) => {
        log.error("can't open the log: {e:?}")
        return
    }
}
let _ = passes.write_str("pass 12 received\n").await
passes.close()
```

- **The module:**

  | Item | Does |
  | --- | --- |
  | `fs.open(path: Str, access: Access).await -> Result<File, Error>` | `Access.Read` (it must exist), `Write` (created, or emptied) or `Append` (created if missing, written at the end). The path is relative to where the program runs |
  | `file.read(&var buf).await -> Result<Size, Error>` | Reads from where the last read ended: the count, 0 at the end |
  | `file.read_at(&var buf, offset: UInt64).await` | Reads from byte `offset` |
  | `file.write(bytes).await`, `file.write_str(text).await` | Writes all of it, at the end for `Append`: the count |
  | `file.size().await -> Result<UInt64, Error>` | The length in bytes |
  | `file.close()`, `fs.remove(path).await` | Closes it; removes a file |

  `Error` is `NotFound`, `PermissionDenied` or `Failed` (anything else, or a closed file). `File` is a `Copy` handle, closed only by `close()`.
- **Blocking, for now:** the functions are `async`, but each call finishes before it returns: a regular file is always ready to `epoll`, and a local read or write is short. The guide's `io_uring` backend, with buffers moved into the operation, is for later.
- **System calls:** `append` is one write and one `lseek` for a file opened with `Append`, whose position after the write is its length (from sitting 132; it asked for the length with `fstat` before). For a file opened with `Write`, it still asks for the length.
- **The same results on both platforms:** a test runs `compiler/aether/tests/files.ae` in a temporary directory on the simulator and on Linux.
- **Not yet:** directories, metadata other than the size, renaming, and file names that aren't UTF-8. Durability came in sittings 95–96 (E.15).

### E.15 Durability as a type

From sittings 95–96. A write isn't safe until the storage device has it, and the commonest serious bug in storage code is acknowledging one before then. `io.fs` makes durability a value:

| Item | Does |
| --- | --- |
| `file.append(bytes).await -> Result<Pending, Error>`, `file.append_str(text).await` | Writes as `write`, and gives a `Pending`: in the operating system's cache, maybe not yet on the device |
| `pending.sync().await -> Result<Durable, Error>` | `fsync`: the write, and everything written to the file before it, is on the device |
| `file.sync().await -> Result<(), Error>` | `fsync` without a token |
| `fs.Durable.by_policy(pending, policy) -> Durable` | Counts a write as durable without a sync, for a reason: `Policy.EverySecond` (something else syncs at least once a second) or `Policy.Expendable` (it can be lost) |
| `durable.end()`, `pending.end() -> UInt64` | The file's length after the write |
| `durable.synced() -> Bool` | Whether a sync made it, rather than a policy |

- **Only `sync` and `by_policy` make a `Durable`.** Its fields are private to `io.fs`, so `fs.Durable { ... }` elsewhere is `E0114`. `Pending` and `Durable` are `Copy`.
- **`E1505`:** a `Pending` where a `Durable` is expected, such as the argument of a function that acknowledges writes, is "cannot acknowledge a write that is not yet durable" instead of `E0201`. The label says the write may only be in the operating system's cache. A note says only a sync gives a `Durable`, and help says to call `.sync().await` first or to use `fs.Durable.by_policy(pending, policy)`.
- **`aether report assumptions`** lists each `fs.Durable.by_policy` call in the program, in source order, as `file:line:col` and the line's text, under "durability by policy", with a count; with none it says "none: nothing is taken on trust". It's meant to grow: other things a program asks the compiler to trust (developer-written `@wcet`, say) belong in it too.
- **The guide's `Durable.assume`** can't be written: `assume` is a keyword (contracts), and keywords are never names. `by_policy` takes its place, after the guide's own wording.
- **The example,** `examples/native/store`, keeps readings in a file and acknowledges them only after a sync, in fives. It carries on from what an earlier run stored, and sends a trace to a second file by policy. A test runs it twice on the simulator and once on Linux.
- **Not yet:** `group_commit` (one sync for many writers), and durability on flash in `realtime` programs.

### E.16 Parallel threads: `par`

From sittings 97–101. A native program can run work on several cores at once, with the compiler checking that the threads don't race. Two forms, both expressions of type `()`:

| Form | Runs |
| --- | --- |
| `par for x in 0..n { ... }` | The body once for each value of the range, `..` or `..=`, of any integer type |
| `par for x in &xs { ... }`, `par for x in &var xs { ... }` | The body once for each element of an array or slice, with `x` a `&T` or `&var T`. A slice binding (`s: &var [T]`) works as well as a borrow (`&var xs`, `&var xs[a..b]`) |
| `par { s1; s2; ... }` | Each statement on a thread of its own |

`par` is a keyword. `par for` goes over a range or a borrow only. Going over an array by value is `E0201`, with help to borrow it. Lists and maps aren't supported yet.

**How it runs.** The body becomes a function of its own. Its environment is a borrow of each local it names, and the runtime calls it once for each index (`aether_rt_par`). On Linux and in the simulator, the indices are shared out among threads, one per core at most, the caller's thread included. `par` returns when every index has run, so the body may borrow the caller's locals. Which thread runs which index, and in what order, isn't defined. The simulator's clock counts the work of every thread, as if one core ran them in turn. Linux builds don't count cycles at all, since their clock is real.

**Faults.** A fault in one index doesn't stop the others: every index runs. Then the fault of the lowest index that raised one is raised where the `par` is, as if from a call. Loop ticks inside the threads neither preempt nor time out; the caller's next tick checks its deadline.

**What the body may do.** The checks treat each index, and each statement of `par { }`, as a thread:

- **Read** anything from outside the body, and borrow it with `&`.
- **Change** what is its own: locals declared in the body, and in `par for x in &var xs`, the element `x`. Changing a value from outside a `par for` body, borrowing it with `&var`, or calling a `&var self` method on it is `E1502`: "`sum` is mutated from several threads at once". The secondary label at `par for` says "body runs on many threads". Help says to go over `&var` of the collection, or to give each thread its own value and combine them after `par`.
- **In `par { }`,** a statement may change a value from outside only if no other statement uses it. Otherwise `E1502`, with the other statement's use as the secondary label ("used here, by another thread" or "changed here, by another thread"). As with borrows (9.2), an element counts as the whole array, so `a = xs[0]` and `xs[1] = 7` in two statements conflict.
- **Not move** a value from outside into the body: `E1501`, "cannot move `j` into a thread of `par`", since every thread would take it. Copies are fine.
- **Not use** what isn't `Share`, from outside the body: channels and their endpoints, pools, heaps, and peripherals (a task's `owns`, or values of peripheral types). That's `E1501`, "`c` can't be used from the threads of `par`", with the label "a channel, which isn't `Share`".
- **Not wait, block, allocate or use hardware,** directly or through a call. `.await` is `E1507`, "a `par` body can't wait". The `hw`, `block` and `alloc` effects (8.1, E.3) are `E1507` too: "a `par` body can't use hardware", "... can't block" and "... can't allocate", at the operation or at the call that leads to it.
- **Log** freely: each line stays whole, but lines from different threads come in any order.
- **Not leave early:** `return`, `break`, `continue` and `?` in the body (not in functions it calls) are `E1506`, "`return` can't leave a `par` body". A `let` at the top of `par { }` is `E1506` too, since it would end with its statement's thread. Declare the variable with `var` before `par` and assign it inside.
- **Only native programs:** `par` in a program whose system has another profile is `E1203`. A file with no system is checked on its own.

The guide's `Send` and `Share` traits aren't written in this version: the rules above are what decides them.

- **The tests** are `tests/ui/native/par*.ae`, plus a build test that runs `compiler/aether/tests/par.ae` on the simulator and three times on Linux.
- **Not yet:**
  - `par_iter` and `par_fold`;
  - `ThreadPool` in a system;
  - multi-core executors for async tasks;
  - `Atomic<T>` and the `sync` package;
  - going over lists and maps with `par for`.

  Web pages and the board can't use `par` (`E1203`). If they could, the runtime would run the indices in turn there.

### E.17 Debug information

From sitting 98. A debug build (`aether build` without `--release`) carries DWARF debug information for Aether code, so a debugger, `llvm-symbolizer` or a profiler can show Aether source. This works for Linux programs, the simulator and the RP2040. It isn't there for web pages, whose download size is checked, and where browsers support DWARF only through an extension. Release builds carry none for Aether code. The runtime brings its own, as it did before.

- **Lines:** each instruction has the file, line and column of the statement or expression it comes from. Code the compiler adds, such as drops at the end of a block, takes the position of the code around it.
- **Functions:** each function from source has a subprogram named as AIR names it, which is also its symbol: `store.Store.t.body`, `main.greet`, and `main.greet.par1` for a `par` body. Functions the compiler makes up (drop glue, equality, the program table) have none.
- **Variables:** parameters, `let` and `var` bindings, and `self`, each in the block that declares it (a lexical block for each source block), at its own line, with its stack slot.
  - **Shadowing:** a debugger shows the binding in scope where the program stopped, and marks the outer one as shadowed.
  - **Pointer parameters:** a parameter passed by pointer has the pointer kept in a stack slot, so it stays visible after its register is reused.
  - **Async functions:** their locals are described in their frame.
- **Types** carry the names the source writes (`Int64`, `&[Float32]`, `Option<Reading>`):
  - numbers, `Bool` and `Char` are basic types;
  - structs and packets have their fields by name, and tuples have fields `_0`, `_1`, ...;
  - arrays are arrays;
  - `Str` and slices are `{ ptr, len }`, and `List` and `Text` are `{ ptr, len, cap }`;
  - references and `Owned<T>` are pointers;
  - enums, `Option` and `Result` are `{ tag, payload }`: the tag is an enumeration of the variants (`None`/`Some`, `Ok`/`Err`, or the enum's own with their discriminants), and the payload is a union with one struct per variant, named after it;
  - other runtime types (`HashMap`, `Ring`, frames) are described from their layout, with fields `_0`, `_1`, ....
- **The language** is given as C, which every debugger reads. There's no demangling, and none is needed.
- **The tests:** two build tests use `compiler/aether/tests/debug_info.ae`.
  - The first checks:
    - with `llvm-symbolizer`, that `greet` maps to its declaration and its first line;
    - with `llvm-dwarfdump`, that the variables have the types the source writes;
    - that a release build has no debug information for Aether code.
  - The second runs gdb, where it's installed. It breaks in two functions, steps, and prints a number, a struct, a slice and an `Option`. It checks that the backtrace shows the async task, and that a shadowed name prints the inner binding.
- **VS Code:** the extension declares breakpoints for Aether files, and its README gives a launch configuration for Microsoft's C/C++ extension with gdb.
- **Not yet:**
  - lldb;
  - the launch configuration tried in VS Code itself;
  - debug information in release builds (`-g` with optimisation).

### E.18 The ground station

From sitting 100. `examples/native/ground` is a ground station written in Aether, for Linux. It's built in sittings 100 to 103: receiving telemetry, storing it durably, serving it to the M2 dashboard, and the demo.

- **The raw link:** `aether sim --link <port>` runs the simulator in real time, like `--bridge`. It listens for TCP connections on `127.0.0.1:<port>`.
  - **Down:** each packet the simulator's ground side receives goes to every client as bytes, as it arrived, one after another: the byte stream a radio would give. Log lines don't go down it.
  - **Up:** bytes a client sends go up `uart2`, as the bridge's binary messages do.
  - `--bridge` and `--link` can run together.
- **The ground station** (`examples/native/ground/src/main.ae`) depends on the satellite's project, as the dashboard does. It connects with `tcp.connect("127.0.0.1", 8091)`, trying again each second.
  - **Framing:** it finds each packet in the byte stream by its primary header's length field. It decodes the packet with the satellite's own `Housekeeping.decode`, which checks the header, the length and the CRC.
  - **Output:** one line per packet, with its sequence count and fields:

    ```text
    [1.413 s] info downlink: packet 1: Nominal, 22.02 °C, 3.934 V, 0 faults
    ```
  - **Bad input:** a rejected packet is a `warn` line. A header claiming more than 256 bytes drops what was received.
- **The archive** (from sitting 101): each packet is appended, as it arrived, to `telemetry.ccsds` where the ground station runs.
  - **The format:** the downlink itself, packet after packet. It's read back with the same framing (a `Framer` struct shared by the link and the archive).
  - **Durability:** each packet is synced before it counts as stored. `stored(seq, durable: fs.Durable)` prints `packet 3 stored: the archive has 48 bytes on disk`. Passing it the `Pending` that `append` gives is `E1505` (E.15).
  - **Restarting:** started again, the ground station reads the archive first and prints `the archive holds 3 packets, the last one 3`, then appends after them.
- **Serving the dashboard** (from sitting 102): the ground station serves pages on port 8090 with the bridge's protocol (D.8), so the M2 dashboard works with it unchanged.
  - **To the page:** each packet received goes to the page as a binary message, damaged or not. A page that connects gets the latest packet at once.
  - **From the page:** each binary message from the page, such as the dashboard's `SetMode`, goes up the link as bytes, and the ground station prints `a command of N bytes sent up`.
  - **No log lines:** the satellite's log lines don't reach the page, since the raw link carries only packets.
  - **Tasks:** `downlink` (the link and the archive), `serve` (pages and their commands) and `forward` (packets to the page). They pass packets, the link and the page through channels.
  - **One page at a time,** as `net.ws_server` serves them (E.12): a second page waits until the first closes.
- **The tests:** two build tests run the satellite with `--link 8091` and the ground station built for Linux, each in a directory of its own.
  - It checks that the ground station's line for packet 2 has the values the simulator's ground side printed.
  - It checks that the archive is 16 bytes per stored packet, and that a second, short run reads it back.
  - The second runs the dashboard against the ground station, in Node and, if there's a headless Chromium, in a browser. It checks the page's fields against the simulator's ground side. In the browser it presses Send: the satellite takes `SetMode`, and the page then shows Safe.
- **The demo** (sitting 103): `examples/native/demo.sh`, described in DEMO.md under "The M3 demo". Its output without the live step is recorded in `examples/native/demo.expected`, and a build test checks it.
- **Not yet:** several pages at once, and the satellite's log on the page.

### E.19 Task groups

From sitting 133. A native program can start tasks while it runs: a server serves each connection in a task of its own, so a slow client doesn't hold up the others.

```aether
async task serve
    state conns: TaskGroup<capacity = 1000> = TaskGroup.new()
{
    let Ok(listener) = tcp.listen(7000) else { return }
    loop {
        let Ok(conn) = listener.accept().await else { return }
        if not conns.spawn(echo(conn)) {
            conn.close()
        }
    }
}

async fn echo(conn: tcp.Stream) { ... }
```

- **The type:** `TaskGroup<capacity = N>`, where `N` is a constant `Size`: at most `N` of the group's tasks run at once. `TaskGroup.new()` makes an empty one. A group isn't `Copy`, and it isn't `Share`, so it stays with the task that made it, usually in its `state`.
- **`group.spawn(f(args)) -> Bool`** takes `&var group` and one call of an `async fn`, written without `.await`. The call starts as a task of its own, and `spawn` returns at once with `true`. When `N` of the group's tasks are running, it returns `false` and the call doesn't start (its arguments are dropped). Anything else is `E0213`:
  - "`spawn` takes a call of an async function", for a call of a plain function, a call with `.await`, or anything that isn't a call. The help says to declare the function with `async fn` and pass the call without `.await`.
  - "a spawned call can't return a value, and this one returns `UInt32`": nothing waits for the task, so nothing could read its result.
  - "a spawned call can't take a reference, and `xs` is `&[UInt8]`": the arguments move into the new task, which may outlive what they borrow.
  - "`spawn` takes one call of an async function", for no arguments or more than one.
- **`group.len() -> Size`:** how many of its tasks are running.
- **Running:** a spawned task runs on the same event loop as the async tasks (E.11): it's polled when no declared task is ready, until it waits, returns or raises, and it waits for time, messages and sockets as they do. Its log lines carry the name of the task that spawned it.
- **Faults:** a fault in a spawned task is reported under the task that spawned it, as "`ArithmeticFault`, in a spawned task, which ends" when that task has `on fault restart` or `on fault ignore`, and the spawned task ends. Without `on fault`, the line ends "no handler; stopping", and the program stops.
- **Memory:** each task's frame comes from the system allocator when it's spawned and goes back when it ends. Frames aren't in the memory report.
- **Restarts:** when the task that owns the group restarts, its `state` makes a new, empty group. Tasks of the old group run on until they end.
- **Native only:** `spawn` in a program whose system has another profile is `E1203` "`spawn` is for native programs, but the program's profile is `wasm-browser`". The simulator runs only the tasks a system declares: there `spawn` returns `false`, and `len` is 0.
- **Tests:** `tests/ui/native/spawn.ae` (a full group, tasks that end, and a fault) and `tests/ui/native/tcp-group.ae` (an echo server of one task per connection) run on Linux in build tests. The second checks that two connections are served at once and that a third is turned away. `spawn_errors.ae` and `browser/spawn_profile.ae` check the errors.
- **Differs from the guide:** the guide's `spawn` returns `Err(Full(args))`, giving the arguments back. Here it returns `Bool`, so a caller that wants to use an argument after a refused spawn must pass a copy, as `tcp.Stream` is.
- **Not yet:** waiting for a group's tasks to end, cancelling them, and groups on the board or in web pages.

### E.20 Executors: a loop per core

From sitting 134. Spawned tasks (E.19) share one event loop, which runs on one core. A server that should use every core declares the guide's `ThreadPerCore` executor (`performance/parallelism.md`) and marks the async tasks that run on each core:

```aether
@profile(native)
system Server {
    executor cores: ThreadPerCore<cores = all>

    @executor(cores)
    async task serve
        state conns: TaskGroup<capacity = 1000> = TaskGroup.new()
    {
        let Ok(listener) = tcp.listen_reuse_port(7000) else { return }
        loop {
            let Ok(conn) = listener.accept().await else { return }
            if not conns.spawn(echo(conn)) {
                conn.close()
            }
        }
    }
}
```

- **The executor:** `executor name: ThreadPerCore<cores = N>`, where `N` is a whole number from 1 to 1024, or `all` for one per processor the program may use. `executor` is a keyword only here. A system has at most one.
- **`@executor(name)`** on an async task runs it on every core, each core with its own copy of the task and its `state`. A task without it runs on the first core only.
- **Nothing shared:** each core runs as a process of its own (see "How it runs"), so a system with an executor can't have plain channels or pools: they couldn't join tasks on different cores. Its channels are per core (E.21). Heaps are per core, each with the whole `limit`.
- **`tcp.listen_reuse_port(port)`** listens as `listen` does, letting other sockets listen on the port too (`SO_REUSEPORT`). Each core listens with its own socket, and Linux spreads incoming connections across them.
- **Errors**, all `E0407`:
  - a second executor ("a system has one executor so far");
  - another type, or `cores` that isn't 1 to 1024 or `all`;
  - `@executor` without the executor's name, naming something else ("the system has no executor `shards`"), or on a periodic task;
  - a plain channel or a pool in a system with an executor ("a system with an executor can't have a channel yet", with help to use `PerCore`).

  An executor in a system of another profile is `E1203`.
- **How it runs:** before any task starts, the program forks once for each core after the first. Processes rather than threads, because compiled code keeps tasks' state, heaps and the runtime's records in globals, and a process gives each core its own copy. `par` and `thread.scope` threads still share their process's memory.
  - **Signals:** the first core looks after the others. SIGINT or SIGTERM stops every core, with one `stopped by SIGINT` line, and the exit code is the signal's.
  - **Faults and ends:** a fault that stops a core stops the rest (SIGTERM), and the exit code is 1. When the first core's tasks end, it waits for the others. A core whose parent dies stops.
- **The simulator** runs one core, so each task runs once.
- **Tests:** `tests/ui/native/cores.ae` runs on Linux in a build test. It serves on three cores, and the test checks that there are three processes, that 30 connections are echoed, that the first core's task runs once, and that one SIGINT stops them all. `executor_errors.ae` and `browser/executor_profile.ae` check the errors.
- **Differs from the guide:** the guide's executor runs threads. Each core is a process here, which reports and `/usr/bin/time` count per process. The guide's `bind_reuse_port` is `listen_reuse_port`, after `listen`.
- **Not yet:** `WorkStealing`, and executors in the memory report. Channels between cores and the core's number came in sitting 135 (E.21).

### E.21 Channels between cores

From sitting 135. The cores of a `ThreadPerCore` executor (E.20) share nothing, so they talk through channels, one per core, as in the guide's key-value store (`databases/kv-store.md`):

```aether
struct Hop {
    sender: Size
    value: Size
}

@profile(native)
system Ring {
    executor cores: ThreadPerCore<cores = 3>
    channel hops: PerCore<Channel<Hop, capacity = 4, overflow = reject>>

    @executor(cores)
    async task pass {
        let me = cores.id()
        let next = (me + 1) % cores.count()
        let hop = Hop { sender: me, value: me * 10 }
        if let Err(_) = hops.of(next).tx.send(hop) {
            log.error("full")
        }
        let got = hops.mine().rx.recv().await
        ...
    }
}
```

- **The channel:** `channel name: PerCore<Channel<T, capacity = N, overflow = reject>>` is one channel for each core, only in a system with an executor (`E0407` otherwise, with help to declare one or use a plain `Channel`).
- **A core's channel:** `name.of(i)` is core `i`'s channel and `name.mine()` this core's. Each has `tx` and `rx` as any channel, with `send`, `try_send`, `try_recv` and `recv().await`. `i` from `cores.count()` on is a `ContractFault`. `name.count()` is how many there are.
- **The cores:** `cores.id()`, where `cores` is the executor's name, is this core's number from 0, and `cores.count()` how many cores run. The guide's `core.id()` is the executor's here, because `core` already names the standard library's root (`core.time`).
- **Plain data:** an item is copied into memory every core's process shares, and out on the core that receives it. So items can't hold references, heap values (`List`, `Text`, `HashMap`, `Box`), pool slots or function values. That is `E0407` "a channel between cores can't carry a `Text`, and its items are `Job`", with a note on why.
- **No blocking:** `overflow = block` is `E0407`, because a send would have to wait for another core to make room, which isn't modelled yet. With `reject`, `send` gives the item back when the channel is full.
- **How it runs:** before the fork, the runtime maps shared memory with each core's copy of each channel, a lock word and its buffer, and makes an `eventfd` for each core. A send locks the copy, adds the item, and writes to the receiving core's `eventfd`. That core's event loop watches the `eventfd` and looks at what its tasks wait for again. A core with a task waiting on a channel keeps waiting even when nothing else is scheduled, since another core may still send.
- **One core:** with `cores = 1`, and on the simulator, which runs one core, a `PerCore` channel is an ordinary channel: `of(0)` and `mine()` are the same one.
- **Tests:**
  - `tests/ui/native/core-channels.ae` passes a message round three cores; a build test runs it on Linux and checks each core's line, and the simulator's output is recorded.
  - `core-channels-bounds.ae` raises `ContractFault` for `of(count)`.
  - `core-channel-errors.ae` and `core-channel-items.ae` check the errors.
- **Also fixed:** a type ending in `>>` at the end of a line, as `PerCore<Channel<...>>` does, swallowed the line break, so the next line ran on into it. A parser test covers it.
- **Not yet:** `overflow = block` and an awaited send; channels between cores in the memory report. Replies to the task that sent a request came in sitting 136 (E.22).

### E.22 Reply slots

From sitting 136. A request sent to another core (E.21) needs its answer to come back to the task that asked, which may be one of many on its core (E.19). Reply slots do that, as the guide's key-value store does with `req.reply` (`databases/kv-store.md`):

```aether
struct Ask {
    key: Size
    ticket: UInt64
}

@profile(native)
system Shards {
    executor cores: ThreadPerCore<cores = 3>
    channel asks: PerCore<Channel<Ask, capacity = 64, overflow = reject>>
    channel answers: PerCore<Replies<Size, slots = 16>>

    @executor(cores)
    async task shard {
        loop {
            let ask = asks.mine().rx.recv().await
            let key = ask.key
            let _ = answers.answer(ask.ticket, key * key)
        }
    }

    @executor(cores)
    async task client {
        if let Some(ticket) = answers.reserve() {
            let ask = Ask { key: 7, ticket: ticket }
            let _ = asks.of(7 % cores.count()).tx.send(ask)
            let square = answers.wait(ticket).await
            ...
        }
    }
}
```

- **The slots:** `channel name: PerCore<Replies<T, slots = N>>` gives each core `N` slots, each for one answer of type `T`. `N` is from 1 to 1048576 (`E0102` otherwise). Like a channel between cores, it needs the system's executor, and `T` is plain data (`E0407`). `Replies` outside `PerCore` is `E0407`, with help to write `PerCore<Replies<T, slots = N>>`.
- **`name.reserve() -> UInt64?`:** a ticket for a free slot of this core's, or `None` when every one is out. A ticket is a `UInt64` naming the core, the slot and how many times the slot was reserved before, so it can travel inside a request, which is plain data.
- **`name.answer(ticket, value) -> Bool`:** puts the answer in the slot the ticket names, on any core, and wakes that core. `false`, and nothing happens, if the ticket names no slot, or its slot was answered, waited on, or reserved again since.
- **`name.wait(ticket).await -> T`:** waits for the slot's answer and frees the slot. A ticket that isn't a reserved slot of this core's is a `ContractFault`, so waiting twice on one ticket is too. Not awaited, it's `E0209`.
- **`name.count()`:** how many cores there are, as for a channel between cores.
- **How it runs:**
  - Each slot is a channel of one item with a lock, a count of its reservations and a flag for a ticket being out.
  - A task waiting on a slot waits as on a channel, and an answer from another core writes to the waiting core's `eventfd` (E.21).
  - On several cores the slots are in the shared memory mapped before the fork. With one core, and on the simulator, they're in the process's own memory, made on first use.
- **Cost:** on the development machine (WSL2), 100,000 asks from one core to another, one at a time, took 12.4 s, 124 µs each. A C program passing a counter back and forth between two processes with `eventfd` and `epoll` takes 107 µs a round trip there, so most of the time is the operating system waking each side.
- **Tests:**
  - `tests/ui/native/replies.ae` is a store sharded across three cores, where each core's client asks every core. A build test runs it on Linux, and the simulator's output is recorded.
  - `replies-slots.ae` covers running out, answering twice, a stale ticket and a wait woken by another task.
  - `replies-ticket.ae` covers the `ContractFault`.
  - `replies-errors.ae`, `core-channel-errors.ae` and `core-channel-items.ae` cover the errors.
- **Not yet:**
  - A slot whose task ends without waiting stays out, so a task that faults between `reserve` and `wait` loses one.
  - A wait with a time limit.
  - Spinning briefly before sleeping, to cut the wake-up cost.

## Appendix F. Language features after M3

The milestones are done; this appendix grows as the guide's remaining language features arrive (`PLAN.md`, "After M3").

### F.1 Generic functions

```aether
fn pick<T>(left: Bool, a: T, b: T) -> T {
    if left { a } else { b }
}

let n: UInt8 = pick(false, 3, 4)       // T = UInt8, from the binding
let s = pick(true, "left", "right")    // T = Str, from the arguments
```

- A function takes type parameters in `<...>` after its name. They name types in its signature and body, and nowhere else (`E0111` outside it; `E0113` for one name twice).
- **Calls** decide each type parameter from the arguments and the type wanted, like the `T` of `None` (section 5.1). There is no `f<Int32>(x)`: `<` after a name is a comparison (`E0190`).
  - Arguments that disagree are `E0201` (`expected {integer}, found Str`).
  - A parameter that nothing decides is `E0201` ("the type parameter `T` of `none` isn't known here"); write the type on the binding.
  - Calls through a module (`util.pick(...)`) work the same way.
- **Methods** in `extend` can be generic, whatever their receiver: `r.tag("adc")`, `r.update(700, 1.5)` on `&var self`, and associated functions such as `Reading.with(9, "made")`.
- **Async functions** can be generic. Each instance is its own state machine, awaited as usual: `after(42, 2 ms).await`.
- **Inside the body** a type parameter without bounds (F.6, F.7) promises nothing:
  - its values move (`E0301` on a second use), since it isn't `Copy`;
  - `==`, comparisons, arithmetic and formatting are `E0201`, with a help naming the bound that gives them.
  - Borrowing it, storing it in tuples, arrays, slices and options, passing it on and returning it all work.
- **Code:** each set of type arguments gets its own copy of the function (monomorphisation), named like `util.pick<UInt8>` in `aether debug air`. A generic function that's never called isn't built.
- **Everywhere:** instances are ordinary functions to the backend, so generic code builds for every profile, the Shrike-Lite and web pages included.
- **Never generic:** a function exported to JavaScript (`E0201`), since JavaScript can't choose `T`; export one function per type that calls the generic one. Extern functions can't be generic either (`E0101`).
- Bounds are in F.6 and F.7, associated types in F.8, constant parameters in F.4.

### F.2 Generic structs and enums

```aether
struct Pair<A, B> {
    first: A
    second: B
}

enum Shape<T> {
    Point
    Circle(T)
    Rect(T, T)
}

let p = Pair { first: 1, second: "one" }       // Pair<Int32, Str>
let s: Shape<Float32> = Shape.Rect(2.0, 3.5)
```

- A struct or enum takes type parameters after its name, which its fields and payloads use. They're its own (`E0111` elsewhere; `E0113` for one name twice).
- **In a type**, it's written with all its arguments: `Pair<Int32, Str>`. Missing or extra arguments, values (`Shape<4>`) and named arguments are `E0202`.
- **In expressions and patterns,** `Pair { ... }`, `Shape.Circle(x)`, `.Circle(x)` and `Pair { first, second }` are written without arguments. They come from the type wanted, or else from the values, like a generic function's (F.1):
  - with a type wanted, a value that doesn't fit is reported at the value (`expected Bool, found {integer}` at the `3` of `Shape.Circle(3)` where `Shape<Bool>` is wanted);
  - if nothing decides a parameter, that's `E0201` ("the type parameter `T` of `Shape` isn't known here").
- **Generic functions** take and return them: `fn swap<A, B>(p: Pair<A, B>) -> Pair<B, A>`.
- **Derives:** `@derive(Copy)`, `Eq`, `Hash` or `Debug` on a generic type holds for each use whose type arguments support it too, so `Cell<Int32>` is `Copy` and `Cell<Pair<Int32, Int32>>` is not (`E0301` says which argument isn't). `Debug` prints `Cell { value: 7 }`, without the arguments.
- **Layout:** each set of type arguments is its own type, laid out as section 4 says for its fields (`Reading<UInt16>` is a tag and a `UInt16`). Channels, pools, task `state` and `report memory` use those sizes.
- **Not yet:** generic packets (`E0190`) and bounds. Methods are in F.3. A generic type that contains itself, directly or through its arguments, isn't rejected yet (neither is a plain one), and instances nested more than 32 deep aren't built.

### F.3 Methods on generic types

```aether
extend Pair<A, B> {
    fn new(first: A, second: B) -> Self { Self { first: first, second: second } }
    fn swap(self) -> Pair<B, A> { Pair { first: self.second, second: self.first } }
    fn with<C>(self, c: C) -> (A, B, C) { (self.first, self.second, c) }
}

let p = Pair.new(1 as UInt8, "one")    // Pair<UInt8, Str>
let q = p.swap()                       // Pair<Str, UInt8>
```

- **The block's parameters:** `extend Pair<A, B>` names the type's parameters for the block, in order, under any names. It names exactly as many as the type has (`E0202`, with the form to write). A type that isn't generic takes none.
- **`Self`** is `Pair<A, B>` in the block's signatures and bodies. `Self { ... }`, `Self.Variant(x)` and `.Variant(x)` take their arguments from the type wanted, as in F.2.
- **Calls:**
  - a method called on a value (`p.swap()`, by value, `&self` or `&var self`) takes `A` and `B` from the value's type;
  - an associated function (`Pair.new(...)`) takes them from its arguments or the type wanted.
- **Constant parameters** are written with their kind in the block, as the type declares them: `extend Buf<T, const N: Size>` (`E0202` otherwise, with the form to write).
- **Own parameters:** a method can have its own type parameters after the block's: `fn with<C>(...)`. They can't reuse the block's names (`E0113`).
- **Async:** methods of generic types can be `async`.
- **Code:** each method is built once per set of all its type arguments, named like `obc.Pair.with<UInt8, Str, Float32>` in `aether debug air`.
- **Not yet:** `Self` in patterns (for any type; write `.Variant(x)`).

### F.4 Constant parameters

```aether
fn sum<const N: Size>(xs: [Int32; N]) -> Int32 {
    var total = 0
    for i in 0..N { total += xs[i] }
    total
}

fn zeros<const N: Size>() -> [UInt8; N] {
    [0; N]
}

struct Buf<T, const N: Size> {
    items: [T; N]
    used: Size
}

let a = sum([1, 2, 3])                  // N = 3
let z: [UInt8; 4] = zeros()             // N = 4, from the type wanted
let b: Buf<Bool, 2> = Buf { items: [true, true], used: 0 }
```

- **Declaring:** functions, structs, enums and `extend` blocks can take constant parameters, `const N: T`, among their type parameters. `T` must be an integer type (`E0201`).
- **Using `N`:**
  - as a value of type `T` (`for i in 0..N`, `return N`), which can't be assigned (`E0305`);
  - as an array length (`[T; N]`, `[0; N]`) and as a generic type's argument (`Buf<T, N>`).
  - Arithmetic on it inside a type (`[T; N + 1]`) is `E0131` for now.
- **Calls** decide `N` from the lengths of the arrays passed (by value or borrowed), or from the type wanted, like a type parameter:
  - arrays that disagree are `E0201` (`expected [Int32; 2], found [Int32; 3]`);
  - nothing deciding it is `E0201` ("the constant parameter `N` of `zeros` isn't known here").
- **Types:** a generic type is written with a constant for each constant parameter: `Buf<Bool, 2>`, or `Buf<T, N>` inside a generic item. A type where a constant goes, or a constant where a type goes, is `E0202`.
- **Code:** each value gets its own copy, named like `sum<3>` in `aether debug air`. Array sizes are exact in each, so stack sizes and memory budgets stay exact.
- **Not yet:** constant parameters on the built-in types' capacities (`Vec<T, N>` with a parameter `N`), and arithmetic on them in types.

### F.5 Traits and `impl`

```aether
pub trait Shape {
    fn area(&self) -> Int32
    fn grown(self, by: Int32) -> Self
    fn read(&var self) -> Int32 uses io
    fn twice(&self) -> Int32 { self.area() * 2 }    // a default body
}

impl Shape for Square {
    fn area(&self) -> Int32 { self.side * self.side }
    fn grown(self, by: Int32) -> Square { Square { side: self.side + by } }
    fn read(&var self) -> Int32 { self.side }    // fewer effects: allowed
}

impl Shape for Pair<A, B> { ... }               // the type's parameters, as in `extend`
```

- **A trait** declares method signatures, which end at the end of the line. A method can take any `self` or none (an associated function), have its own type and constant parameters, and say `uses`. `Self` is the implementing type. A trait can have no methods (`trait Marker {}`).
- **A default body** (from sitting 119) follows a signature, as `twice` does above. An implementation that leaves the method out gets it.
  - **Checking:** the body is checked once, as a generic function with `Self: Shape`. It can call the trait's methods on `self` and `Self.f()`, including other defaults, and nothing else of the type (`self.side` is `E0204`, with a help).
  - **Effects:** a call through a bound has the effects the trait declares, so a default body must keep to its signature's `uses` even in a private trait (`E0401`, "default method `twice` performs effects not declared in its signature").
  - **Code:** the body is built for each type that uses it, like a generic function's instance. Calls in it go to the type's own methods, so a default that calls an overridden method gets the override.
- **`impl Trait for Type`** gives the methods:
  - It goes in the type's module, like `extend` (`E0190` otherwise, and for built-in types).
  - It must have each of the trait's methods, with the trait's signature (`Self` and the type written out are the same), and no others. Anything else is `E0211`, with the trait's declaration labelled when it's in the same file:
    - a missing method without a default (the help gives its signature);
    - an extra one (the help says to move it to `extend`);
    - a different `self`, parameter count or type, return type, `async`, or parameters.
  - **Effects:** an implementation may use fewer effects than the trait's `uses`, never more (`E0211`). Each `raise(F)` fault type must be the trait's too. Durations in `block(...)` aren't compared yet.
- **Rules across blocks:**
  - Implementing a trait twice for the same type is `E0113`.
  - So is a method name given twice across a type's `extend` and `impl` blocks.
  - An `impl`'s methods are as visible as the trait: a `pub` trait's methods can be called from other modules without `pub fn`.
- **Names:**
  - An unknown trait or a non-trait after `impl` is `E0111`, with a similar name suggested.
  - A trait where a type goes (`x: Shape`) is `E0111`, and as a value it's `E0201`.
  - A trait is imported like any item: `import shapes.{Shape}`.
- **Calls** go straight to the implementation, as for `extend` methods (`s.area()`, `Square.make()`); there's no dispatch at run time. Calling through the trait (`Shape.area(...)`) is `E0204` for now; a generic function with a bound (F.6) does that job.
- **Not yet:** trait objects are F.12, and generic traits (`trait S<T>`) are F.14.

### F.6 Bounds

```aether
fn total<T: Shape>(xs: &[T]) -> Int32 {
    var sum = 0
    for x in xs { sum += x.area() }
    sum
}

fn label<T: Shape + Named>(x: &T) -> Str { x.name() }

fn bigger<T>(x: T, by: Int32) -> T where T: Shape { ... }

fn build<T: Make>() -> T { T.make() }

extend Boxed<T: Shape> {
    fn area(&self) -> Int32 { self.item.area() + 1 }
}
```

- **Writing them:**
  - A type parameter of a function, method or `extend` block can name traits after `:`, joined with `+`, or in a `where` clause after the signature.
  - `where` can bound the function's parameters or its `extend` block's (`E0111` for anything else).
  - Bounds name the program's own traits, imported as usual, or the built-in ones in F.7.
  - Bounds on a struct's, an enum's or a trait method's parameters are `E0190`. Bounds on associated types are in F.8.
- **Inside the body,** a bounded parameter has its traits' methods and associated functions: `x.area()`, `x.scale(2)` on `&var`, `x.into_side()` by value, and `T.make()`. Each takes the trait's signature with `Self` as the parameter.
  - A method the bounds don't give is `E0204`, with a help naming the traits that declare it.
  - A bounded parameter can be passed on to another function with the same bound.
- **At a call,** each type argument must implement its parameter's bounds, through an `impl` or, for a type parameter of the caller, its own bounds. Otherwise it's `E0212` ("`Circle` doesn't implement `Shape`, which `T` of `total` needs"), with a help to write the `impl` or add the bound.
- **Effects:** a call through a bound has the effects the trait declares for the method, since no implementation can use more. A public generic function declares them like any other (`E0401`).
- **Code:** each instance calls its type's implementation directly (`total<Square>` calls `Square.area`). There's no dispatch at run time.

### F.7 Built-in bounds

```aether
fn largest<T: Ord + Copy>(xs: &[T]) -> T {
    var best = xs[0]
    for x in xs {
        if *x > best { best = *x }
    }
    best
}

fn sum<T: Numeric>(xs: &[T], zero: T) -> T {
    var total = zero
    for x in xs { total = total + *x }
    total
}

fn count<T: Eq>(xs: &[T], v: &T) -> Int32 { ... if x == v { n += 1 } ... }
```

- **The traits:**

  | Bound | Gives | Holds for |
  | --- | --- | --- |
  | `Copy` | Values copy instead of moving | The `Copy` types of 5.6 |
  | `Eq` | `==` and `!=` | The `Eq` types of 5.6 |
  | `Debug` | `{x:?}` | The `Debug` types of 5.6 |
  | `Hash` | `HashMap` keys, with `Eq` (E.6) | The `Hash` types of E.6 |
  | `Ord` | `<`, `<=`, `>`, `>=` | Numbers, quantities, `Char`, `Instant` and range types |
  | `Numeric` | `+`, `-`, `*`, `/`, `%` between two `T`s, giving a `T`; and everything `Copy`, `Eq`, `Ord` and `Debug` give | Integers and floats |
  | `Default` | `T.default()` (from sitting 120) | Numbers and quantities (zero), `Bool` (`false`), `Char` (`'\0'`), `Option` (`None`), tuples and arrays of `Default` types, and structs that derive it or `impl Default` |

- **Bounds** are written like any other (F.6): `<T: Ord + Copy>`, `where T: Numeric`, mixed with the program's traits. A generic type that derives a trait has it when its type arguments do, so `Tagged<T>` with `@derive(Debug)` prints for `T: Debug`.
- **Inside the body,** what a bound doesn't give is `E0201` (`` `>` needs `T` to be `Ord` ``) with a help to add it. A second use of a value that isn't `Copy` is `E0301`, also with that help.
  - **Literals** aren't `T`s: `x + 1` is `E0201`. Pass the value in (`zero: T`).
  - **Negation** isn't part of `Numeric`, since unsigned integers are `Numeric` (`E0201`).
  - **Arithmetic** is checked per instance, as anywhere: overflow in `sum<UInt8>` is an `ArithmeticFault`.
- **At a call,** each type argument must have the trait: `E0212`, with help to add the `@derive` (`Copy`, `Eq`, `Debug`, `Hash`, `Default`), the bound (a caller's type parameter), or saying which types have it (`Ord`, `Numeric`).
- **`Default`:**
  - **Deriving:** `@derive(Default)` on a struct gives each field its default. Every field must have one (`E0304`). An enum can't derive it, since no variant is the obvious default (`E0304`, with a help to write the `impl`).
  - **`impl Default for Limits { fn default() -> Limits { ... } }`** gives a type its own. It's the one built-in trait implemented with `impl`. The block has just that method, with that signature (`E0211` otherwise, as in F.5). It has no effects, because `T.default()` in generic code can't declare them (`E0211`).
  - **Calls:** `T.default()`, `Int32.default()` and `Config.default()` make a value. Without the trait, a call is `E0201`, with a help to derive it, write the `impl` or add the bound.
  - **Code:** in generic code, each instance builds its type's value. For a derived struct that means each field's default in turn, and for an `impl` a call of it.
- **Not traits you implement:** `impl Eq for Point` is `E0190`, with help to derive it. `Ord` and `Numeric` can't be given to the program's types yet. `Clone`, `Encode`, `Decode`, `Drop`, `Send` and `Share` as bounds are `E0190`.
- **Collections** (from sitting 125): `Vec`, `Ring`, `List`, `Text` and `HashMap` have `Default`, which is the empty collection. Making one allocates nothing, so it has no effects.
- **Not yet:** quantities as `Numeric` (`Meters * Meters` isn't `Meters`, so a quantity can't promise `*` and `/` giving the same type; this needs a trait of its own), and converting into `T` with `as`. Enums with a `@default` variant don't have `Default`; write the `impl`.

### F.8 Associated types

```aether
trait Sensor {
    type Output
    fn read(&var self) -> Result<Self.Output, SensorError>
}

impl Sensor for Thermo {
    type Output = Celsius
    fn read(&var self) -> Result<Celsius, SensorError> { ... }
}

fn log_all<S>(sensors: &var [S]) where S: Sensor, S.Output: Debug {
    for s in sensors {
        if let Ok(v) = s.read() { log.info("{v:?}") }
    }
}
```

- **Declaring:** a trait lists its associated types as `type Output`, beside its methods. One declared twice is `E0113`.
- **Bounds and defaults** (from sitting 125): `type Output: Debug + Copy = Int32`, either or both.
  - **Bounds:** each `impl`'s type must meet them, where the block's own parameters promise their bounds (`E0212` at its `type Output = ...`, with a help naming the trait's declaration). In generic code, `T.Output` meets them without a `where` clause; a `where` clause can add more.
  - **Defaults:** an `impl` that doesn't name the type takes the default, which can use `Self` and the trait's parameters. A default that doesn't meet the bounds is `E0212` at the `impl`, for the type that takes it. Calls decide `T.Output` from the default as from a named type.
  - **Not yet:** `Self.Output` inside an `impl` that takes the default (`E0111`, with a help to name it in the block), and `Counter.Output` for a named type.
- **Implementing:** each `impl` names every one: `type Output = Celsius`, or `type Item = T` in a generic `impl`.
  - A missing one, or one the trait doesn't declare, is `E0211`. One named twice is `E0113`.
  - In `extend`, `type` is `E0101`.
- **`Self.Output`:**
  - In a trait's signatures, it's the implementing type's own.
  - In an `impl` block, it's the block's `type Output = ...`, so `-> Self.Output` and `-> Celsius` are the same.
  - An `impl`'s methods are compared with the trait's with `Self.Output` replaced by it (`E0211`).
- **`T.Output`:**
  - In a generic function or `extend` block, `T.Output` is the type named by the `impl` of whatever type `T` is. `T` must be bounded by a trait that declares it (`E0111` otherwise, with a help).
  - It's a type parameter of its own: it promises what its bounds say (F.6, F.7), which `where T.Output: Debug` gives. Without one, `{v:?}` is `E0201` and a second use moves (`E0301`), each with a help naming the `where` bound to add.
  - Each call decides it from its type argument's `impl`: `first(&var counter)` returns an `Int32`. A type argument whose associated type lacks a `where` bound is `E0212` ("`P` doesn't implement `Ord`, which `S.Item` of `largest` needs").
- **Code:** each instance is built for both types, shown as `first<Counter, Int32>` in `aether debug air`. Nothing is decided at run time.
- **Not yet:** `T.Output.Inner`. Generic traits are F.14.

### F.9 Function types and closures

From sitting 115.

```aether
fn twice(f: &fn(Int32) -> Int32, x: Int32) -> Int32 { f(f(x)) }

struct Handler { on_value: fn(Int32) -> Int32 }

let k = 10
let y = twice(|x| x + k, 1)                        // 21
let h = Handler { on_value: |x| 0 - x }            // captures nothing: a `fn`
let z = (h.on_value)(5)                            // -5
```

- **Types:** `fn(A, B) -> R` is a function value. Without `->`, it returns `()`. `&fn(A) -> R` is a closure, which may borrow the variables it uses. `&var fn` is `E0190`.
- **Function values:** a function named without a call (`apply(double, 3)`) is a `fn` value. Using a generic function, an async function or a method as a value is `E0190`, with a help to wrap it in a closure.
- **Closures:** `|a, b| body`, `|x: Int32| body`, `|| body` and `|x| -> T { ... }`.
  - A parameter's type comes from its annotation, or from the function type the context expects. If neither gives one, it's `E0201` ("the type of the closure's parameter `x` isn't known"), with a help.
  - The number of parameters must match the expected type's (`E0202`).
  - The body is an expression, a block, or an assignment (`|r| r.count += 1`). In it, `return` leaves the closure, `raise` raises from the call, and `break`, `continue` and `.await` can't reach outside it.
- **Captures:** a closure that uses variables from around it (locals, parameters, `self`, a task's `owns` and `state`) borrows them. Its type is `&fn(...)`, and it follows the rules for borrows (9.2). It can be passed to a call or kept in a local. Returning it, or keeping it in a struct, enum, tuple or collection, is `E0190`, with a help to use `fn(...)`.
  - A closure that uses nothing from around it is a `fn`, and can be kept anywhere.
  - A `fn` goes where a `&fn` of the same type is expected, but not the other way round. That mismatch is `E0201`, with a note naming the variables the closure uses.
- **Calls:** `f(x)` calls a local of function type. A field is called as `(h.on_value)(x)`; `h.on_value(x)` is a method call. Arguments go by position, and a wrong count is `E0202`.
- **Generic functions** take closures like any other argument: `fn map_all<T>(xs: &var [T], f: &fn(T) -> T)`. A closure argument is checked after the call's other arguments, so they decide its parameters' types.
- **Built-in traits:** `fn` values are `Copy`, and so are closures, like any `&` borrow. They aren't `Eq`, `Hash` or `Debug`.
- **Code and layout:** a function value is two addresses, the code's and its environment's (16 bytes on the host). A closure's body is a function of its own (`main.Sys.t.body.closure1` in `aether debug air`), which takes the environment first: a tuple of borrows of what it captures, built on the stack where the closure is written. A closure never allocates. A function named as a value goes through a small function of the same shape (`main.double.fn`). Calls go through the address.
- **Borrows (from sitting 116):** writing a closure borrows each variable it uses, as a whole: exclusively (`&var`) if its body assigns to it, borrows it with `&var` or calls a `&var self` method on it, otherwise shared. The borrow lasts as a borrow written in the closure's place would (9.2): for the call when the closure is an argument, until the end of the block when it's bound with `let`.
  - A conflicting use while the closure is live is `E0302`, with a secondary label "this closure borrows `n`; the borrow lasts until the end of the block".
  - Moving a captured variable inside the body is `E0306` ("cannot move `b` out of a closure"): the closure may be called more than once.
  - A captured variable that has been moved is `E0301` where the body uses it.
  - A closure returning a borrow is `E0190`.
- **Effects (from sitting 116):** what a closure's body does counts in the function that writes it, since a capturing closure can't outlive it. The same goes for a function named as a value, where it's named. Hardware use, faults and loops without a bound count as written. Blocking with a bound has no bound there, since the closure may be called any number of times: in a real-time task that's `E0402`, with a note saying so. A call through a value adds nothing more. Recursion through a function value is `E0503`.
- **Where function values can be kept:** channels, pools, and a task's `state` and `owns` can't hold function values (`E0190`), since effects are counted in the task body that makes a value.
- **Stack (10.1, from sitting 116):** a call through a value may reach any function of its type that's used as a value without capturing (a named function, or a closure that captures nothing). It may also reach any capturing closure of its type written by a function on the call path being measured, unless that closure is already running. A capturing closure runs only while the function that wrote it does, and can't reach itself. A cycle through function values is reported when the program is built.

### F.10 Iterators

From sitting 117.

```aether
let big = xs.iter().filter(|x| x > 3).count()
let hottest = readings.iter().map(|r| r.temp).max()           // Option<Celsius>
let threes = (0..20).filter(|i| i % 3 == 0).skip(1).take(3).sum()
for (i, r) in readings.iter().enumerate() { ... }
let hot: Vec<Reading, 8> = readings.iter().filter(|r| r.temp > 60.0 degC).collect_bounded()?
```

- **Sources:**
  - `xs.iter()` on an array, slice, `Vec`, `Ring`, `List` or `HashMap`, or a borrow of one (a map gives `(key, value)` pairs, in the order they were inserted).
  - A range with both ends, in parentheses: `(lo..hi)`, `(lo..=hi)`.
- **Elements:** an iterator gives copies of elements that are `Copy`, and shared borrows of others: `rs.iter()` over `Reading`s that aren't `Copy` gives `&Reading`. A predicate (`filter`, `take_while`, `any`, `all`, `find`, `position`) gets the element in the same way: itself if it's `Copy`, otherwise a borrow of it.
- **Adapters**, each giving an iterator:
  - `map(f)`: `f`'s result for each element;
  - `filter(p)`: the elements `p` keeps;
  - `take_while(p)`: elements until `p` first says no;
  - `take(n)`: at most `n` elements (`n` is `Size`). Once `n` are through, no more are looked at, and with `take(0)` none are;
  - `skip(n)`: all but the first `n`;
  - `enumerate()`: `(index, element)` pairs, the index a `Size` counting every element that reaches it.
- **Consumers**, each using the iterator up:
  - `count()`, a `Size`;
  - `sum()`, of integers, floats or quantities (or a type parameter with `Numeric`). Anything else is `E0201`, with a help to `map` to a number first. Integer sums are checked, as `+` is (`ArithmeticFault`);
  - `min()` and `max()`, an `Option`: elements need `Ord` (`E0201` otherwise). `max` keeps the last of equal elements, `min` the first;
  - `any(p)` and `all(p)`, which stop at the first element that decides;
  - `find(p)`, the first element `p` accepts (an `Option`), and `position(p)`, its index;
  - `fold(init, f)`, where `f` takes the running value and an element;
  - `for_each(f)`;
  - `collect_bounded()`, a `Result<Vec<T, N>, Full<T>>`: `Err(Full(x))` with the first element that didn't fit. `N` comes from where the result goes. If nothing decides it, that's `E0201`.
  - Any other method on an iterator is `E0204`, with a note listing these.
- **`for`** goes over any iterator, with `break` and `continue` as usual. `par for` doesn't (`E0201`).
- **An iterator is used where it's made.** It exists only within a chain that ends in a consumer or a `for` loop. Binding one with `let`, passing it, returning it or storing it is `E0190`, with a help.
- **Borrows:** `xs.iter()` borrows `xs` (shared), and each closure in a chain borrows what it uses (F.9). These borrows last until the iterator is used up: to the end of the consumer's call, or of the `for` loop, since the chain runs as one loop. Changing `xs` in a closure of a chain over it is `E0302`. So is using in one closure a variable that another closure in the chain changes. The secondary label says the borrow "lasts until the iterator is used up".
- **Effects and stack:** a closure in a chain counts like any closure (F.9). A chain's loop is bounded by the source: a collection's capacity, or the range's length.
- **Code:** a chain becomes one loop over its source, with no iterator values in between. The closures are made once before the loop and called through their values for each element; each element costs a `tick`, like a `for` loop's step. In release builds, LLVM usually turns these calls into direct calls and inlines them.
- **Not yet:**
  - `collect()` without `_bounded`;
  - `zip`, `chain`, `rev`, `flat_map`, `skip_while`, `last`, `mean`;
  - iterating mutably (`iter_var`);
  - user types implementing an iterator trait.

### F.11 Scoped threads

From sitting 118.

```aether
var low: Int64 = 0
var high: Int64 = 0
thread.scope(|s| {
    s.spawn(|| { low = stride_sum(0, 2, n) })
    s.spawn(|| { high = stride_sum(1, 2, n) })
    for k in 0..4 {
        s.spawn(|| { log.info("thread {k}") })            // each thread has its own `k`
    }
})
let total = low + high                                    // both threads have finished
```

- **Forms:** `thread.scope(|s| { ... })` runs its closure, and `s.spawn(|| { ... })` in it starts a thread. `thread.scope` returns `()` once every thread has finished, so the threads may borrow what's declared outside the scope. Both take a closure written in the call (`E0202` otherwise, with a help). Like `par`, it's for native programs (`E1203`).
- **What a thread borrows and copies:**
  - A spawned closure borrows what it uses from outside `thread.scope`.
  - It copies what it uses from inside the scope's closure, such as a loop's variable or a `let` there: each thread gets its own copy, made when it's spawned. A copied value must be `Copy` (`E1501`, with a help to declare it before `thread.scope`). Changing a copy in the thread is `E1502`, "a spawned thread can't change `n`, which it copies".
  - A thread can't use `s` to spawn more (`E1501`).
- **Races,** checked as for `par { }` (E.16), with the scope's closure and each spawned closure as threads. A place declared outside the scope that one changes while another uses it is `E1502`, with the other use as the secondary label. A thread spawned in a loop or from another closure runs many times, so changing anything from outside the scope in it is `E1502`, with the secondary label "this spawns a thread more than once" at `spawn`. Changing different fields of one struct from different threads is fine, as in `par`.
- **What a thread may do:** what a `par` body may (E.16). It can't use what isn't `Share` (`E1501`, "`c` can't be used from a spawned thread"), and can't wait, block, allocate or use hardware (`E1507`, "a spawned thread can't allocate"). It may log and raise. Leaving early is up to the closure: `return` leaves it.
- **How it runs:** the scope's closure runs on the caller's thread. Each `spawn` queues the closure with a copy of its environment (the borrows and copies above). When the scope's closure returns, the queued threads run as a `par` runs its indices (E.16): shared out among threads, one per core at most, the caller's included. `thread.scope` returns when they have finished. When each thread starts isn't defined. They can't wait for each other, since they can't use channels or block, so a program can't tell.
- **Faults:** if the scope's closure raises, its fault is raised where `thread.scope` is, and the threads it spawned don't run. Otherwise every thread runs. Then the fault of the first spawned thread that raised one is raised where `thread.scope` is.
- **Analyses:** a spawned closure's effects count where it's written, like any closure (F.9). A thread's stack, like a `par` body's, isn't counted in the task's: the runtime calls it.
- **Code:** `thread.scope` calls `aether_rt_scope` with the scope's closure, and `spawn` calls `aether_rt_spawn` with the closure and the size of its environment. The runtime keeps the copies on its heap until the scope ends. Web pages and the board have neither.
- **Not yet:**
  - a thread returning a value (Rust's `join`);
  - spawning from a thread;
  - threads that start before the scope's closure ends;
  - `ThreadPool` in a system;
  - the guide's `iter_var().zip(...)`, for giving each thread one element of an array to change. `par for x in &var xs` does that.

### F.12 Trait objects

From sitting 121.

```aether
fn describe(s: &dyn Shape) -> Int32 { s.twice() }       // one function for every shape
fn bump(s: &var dyn Shape) { s.grow(1) }

describe(&square)                                         // `&Square` becomes `&dyn Shape`
bump(&var rect)
let one: &dyn Shape = &square
```

- **The type:** `dyn Shape` is a value of any type that implements the trait. It goes only behind a reference, `&dyn Shape` or `&var dyn Shape`, since its size isn't known (`E0201`, with a help to borrow it). `dyn` names a trait (`E0111` otherwise).
- **Making one:** `&T` becomes `&dyn Shape` where one is wanted, if `T` implements `Shape`. That covers arguments, bindings with a type, assignments and returns. A type parameter with the bound works too. Otherwise it's `E0201`, with a help to write the `impl` or add the bound. `&var T` becomes either; `&T` doesn't become `&var dyn`.
- **Calls:** `s.area()` calls the implementation of whatever type is behind the reference, which may be the trait's default body (F.5).
  - **What can be called:** methods that take `&self` or `&var self`, aren't async, and have no type parameters, `Self` or associated types in the rest of the signature (no `fn bigger(&self, other: &Self)`). Calling another through `dyn` is `E0204`, with a note on why. Such methods can still be called on the type itself or through a bound.
  - **Effects:** a call has the effects the trait declares, as through a bound (F.6).
- **What it is:** `&dyn Shape` is the value's address and a vtable's: a constant table, one per type and trait, of the methods that can be called through `dyn`. A call loads the method from the table and passes the address as `self`. It isn't `Debug`, `Eq` or `Hash`. `&dyn` copies like any shared reference.
- **Stack:** a call through `dyn` is counted as a call to any vtable method with the same signature, so measured stacks stay an upper bound.
- **Not yet:**
  - arrays and structs of borrowed trait objects: arrays of borrows aren't allowed yet (`E0190`). A collection of them is a list of boxes (F.13);
  - `dyn A + B`;
  - super-traits.

### F.13 Boxes and owned trait objects

From sitting 122. `Box<T, in h>` is one value in heap `h`, and `Box<dyn Trait, in h>` is a value of any type that implements the trait. Heaps are allowed in `native` and `wasm_browser` programs (E.2, E.9), so boxes are too.

```aether
fn make(big: Bool) -> Box<dyn Shape, in main> uses alloc(main) {
    if big { Box.new(Rect { w: 10, h: 10 }) } else { Box.new(Square { side: 2 }) }
}

var all: List<Box<dyn Shape, in main>, in main> = List.new()
all.push(Box.new(Square { side: 3 }))      // `Box<Square>` becomes `Box<dyn Shape>`
all.push(make(true))
for s in &all { total += s.area() }
```

- **The type:** `in h` names one of the program's heaps, as for `List` (E.4): without it, `Box<T>` is `E0202` (unless the file has `@default_alloc`), and an unknown heap is `E0111`. The first argument can be `dyn Trait`. `dyn Trait` on its own is still `E0201`, whose help now names both forms.
- **`Box.new(x)`** moves `x` into the heap. The heap comes from the context, as `List.new()`'s does: a binding's type, a parameter, a field, a list's element or a return type (`E0201` when nothing gives it). `Box` has no other functions (`E0204`).
  - **Effects:** it has `alloc(h)` (E.3), so a public function that makes a box declares it, and a task with a written `deadline` can't make one (`E0405`, E.8).
  - **A full heap:** with `exhausted = raise`, `x` is dropped and `Box.new` raises `MemoryFault.Exhausted`. With `exhausted = error`, its type is `Result<Box<T, in h>, OutOfMemory<T>>`, with `x` back in the `Err`.
- **Using one:** field access and method calls reach the value inside automatically, as for `Owned<T>` (section 7.3), and `*b` reads it. Moving a non-`Copy` value out with `*b` is `E0306` ("cannot move `*b` out of `Box<...>`"). Methods taking `&var self` need a `var` binding or a `&var` borrow of the box, as for any value (section 9.2).
- **Owned trait objects:** a `Box<T, in h>` becomes a `Box<dyn Trait, in h>` where one is wanted, if `T` implements the trait, in the same heap, by the rules for `&dyn` (F.12, `E0201` otherwise). That covers arguments, list and map elements, bindings with a type, fields, assignments and returns. Calls through it are the calls F.12 allows.
- **Values:** a box owns its value, so it moves, is never `Copy`, and drops its value and frees its memory when it's dropped, including when a raise ends an activation and when `restart` resets a task's state. A box is `Debug` if its value is; a `dyn` one isn't, and printing it is `E0201`, with a note on why. A box can't cross to JavaScript (`E1201`), and a box can't hold a borrow (`E0190`, as for lists).
- **What it is:** `Box<T, in h>` is the value's address (8 bytes in `aether report memory`). `Box<dyn Trait, in h>` is the address and the vtable's (16 bytes). Every vtable now starts with the type's drop function, size and alignment, which dropping a `dyn` box uses to drop the value and give its memory back.
- **Not yet:**
  - trait objects in fixed-size storage for boards, which are F.15;
  - `Box<[T], in h>` and `Box<Str, in h>`;
  - moving a value out of a box with `*b` when it isn't `Copy`, which would end the box.

### F.14 Generic traits

From sitting 123.

```aether
trait Convert<T> {
    fn convert(&self) -> T
    fn both(&self) -> (T, T) { (self.convert(), self.convert()) }   // a default can use `T`
}

impl Convert<Int64> for Raw { fn convert(&self) -> Int64 { ... } }
impl Convert<A> for Pair<A: Copy, B> { fn convert(&self) -> A { self.a } }

fn plus<C: Convert<Int64>>(c: &C, n: Int64) -> Int64 { c.convert() + n }
fn first<T, C: Convert<T>>(c: &C) -> T { c.convert() }
```

- **The trait:** `trait Name<T, U>` takes type parameters, which its methods' signatures and default bodies use. Bounds on them and constant parameters are `E0190` for now.
- **Naming one:** after `impl` and in a bound (`<C: Convert<Int64>>`, `where C: Convert<T>`), a generic trait is written with as many type arguments as it has parameters, and a trait without parameters with none (`E0202`, with a help showing the form). The built-in traits take none either (`E0202`). A bound's arguments can use the function's other type parameters, written before or after it.
- **`impl Convert<Int64> for Raw`:** the methods are checked against the trait's signatures with the arguments in place of its parameters (`E0211`, as in F.5). The arguments can be the block's own type parameters.
- **Bounds:** a type meets `Convert<Int64>` if its `impl` gives the same arguments; otherwise it's `E0212`, naming the trait with its arguments. When a bound's argument is another type parameter (`C: Convert<T>`), a call decides it from the type's `impl`: `first(&raw)` is an `Int64`.
- **Calls:** on the type, through a bound and in a default body, a method's `T` is the `impl`'s or the bound's argument. Each call goes straight to the implementation, as for other traits.
- **Not yet:**
  - implementing a generic trait more than once for a type, with different arguments (`E0113`, with a note): methods are still found by name on the type;
  - trait objects of generic traits (`&dyn Convert<Int64>`, `E0190`);
  - bounds and constant parameters on a trait's parameters (`E0190`).

### F.15 Slots

From sitting 124.

```aether
var sensors: [Slot<dyn Sensor, 16>; 2] = [
    Slot.new(Thermistor { raw: 21 }),
    Slot.new(Counter { n: 0, step: 5 }),
]
for i in 0..2 { total += sensors[i].read() }

task t every 1 s
    state kept: Slot<dyn Sensor, 8> = Slot.new(Counter { n: 100, step: 1 })
{ ... }
```

- **The type:** `Slot<dyn Trait, N>` holds a value of any type that implements `Trait`, in place, in `N` bytes, so it needs no heap and works on every profile. The first argument must be `dyn Trait` (`E0201`, with a help), and `N` is a constant (`E0202` if it's missing).
- **`Slot.new(x)`:** the trait and size come from the expected type, as for `Box.new` (`E0201` if it isn't known, with a help). `x`'s type must implement the trait, by the rules for `&dyn` (F.12, `E0201` otherwise). A value of a type parameter can't go in a slot yet (`E0190`). `Slot` has no other functions (`E0204`). `Slot.new(...)` with constant arguments can start a task's `state`.
- **The size:** after checking, each `Slot.new(x)` is measured: a type bigger than `N` bytes, or with an alignment above 8, is `E0506` "`Big` is 32 bytes, more than `Slot<dyn Sensor, 16>` holds", with a help giving the size that fits.
- **Use:** calls through a slot are the calls F.12 allows, through `&self` and `&var self` (on a `var` slot). `&*s` is a `&dyn Trait`.
- **Values:** a slot owns its value, so it moves, is never `Copy`, and drops its value when it's dropped, through the vtable (F.13). A `Slot` isn't `Debug` (`E0201`) and can't cross to JavaScript (`E1201`).
- **What it is:** the vtable's address, then `N` bytes rounded up to 8, at an alignment of 8: `8 + N` bytes in `aether report memory` for `N` a multiple of 8.
- **Not yet:** moving a value out of a slot; slots of generic traits (as for `&dyn`, F.14).
