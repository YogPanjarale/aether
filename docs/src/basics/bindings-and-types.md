# Bindings and types

:::planned Partly available
`String<N>`, `wrapping_add`, `saturating_add`, `checked_add` and `try_into` aren't in the compiler yet. To narrow an integer today, use `UInt8.try_from(wide)`, which gives a `Result`, or `UInt8.clamp(wide)`.
:::

## `let`, `var` and `const`

```aether
let altitude = 512 km        // immutable binding
var retries = 0              // mutable binding
retries += 1

const MAX_RETRIES = 3        // compile-time constant, no storage at runtime
```

`let` bindings cannot be reassigned. `var` bindings can. `const` values are evaluated at compile time and may be used anywhere a constant is needed, including array lengths and capacities.

Types are inferred locally. Annotate when you want to be explicit or when inference has nothing to go on:

```aether
let seq: UInt16 = 0
var buffer: [UInt8; 64] = [0; 64]
```

Statements end at a newline. A semicolon separates two statements on one line, which is mostly useful in short register blocks.

## Numeric types

| Type | Size | Notes |
| --- | --- | --- |
| `Int8`, `Int16`, `Int32`, `Int64` | 1–8 bytes | Signed integers |
| `UInt8`, `UInt16`, `UInt32`, `UInt64` | 1–8 bytes | Unsigned integers |
| `Size` | pointer-sized | Indices and lengths |
| `Float32`, `Float64` | 4, 8 bytes | IEEE 754 |
| `Int` | 4 bytes | Alias for `Int32` |
| `Float` | 4 bytes | Alias for `Float32` |

:::design Why 32-bit defaults
Most targets Aether is built for are 32-bit microcontrollers, many with a single-precision FPU and no double-precision hardware. Making `Int` and `Float` 32-bit keeps the obvious code fast on those parts. Reach for `Int64` or `Float64` explicitly when you need them.
:::

Integer literals can use `_` separators and `0x` or `0b` prefixes: `0x4001_2000`, `0b1010_0001`, `1_000_000`.

### Overflow is not silent

Integer arithmetic is checked while the program runs, in debug and release builds, and overflow raises `ArithmeticFault` ([what is checked at run time](../correctness/limits.md#checked-while-the-program-runs)). When you want specific behaviour, say so:

```aether
let a: UInt8 = 250
let b = a.wrapping_add(10)      // 4
let c = a.saturating_add(10)    // 255
let d = a.checked_add(10)       // None
```

## Other built-in types

| Type | Example | Notes |
| --- | --- | --- |
| `Bool` | `true`, `false` | Combined with `and`, `or`, `not` |
| `Char` | `'A'` | A Unicode scalar value |
| `Str` | `"nominal"` | A borrowed, immutable string slice; literals live in flash |
| `String<N>` | `String<32>.new()` | An owned string with a fixed capacity of `N` bytes |
| `[T; N]` | `[0; 64]` | A fixed-size array |
| `[UInt8; N]` | `b"PING\r\n"` | A byte string: ASCII and `\xNN` escapes, as an array of bytes |
| `&[T]` | `&buffer[0..8]` | A borrowed slice |
| `(A, B)` | `(1, true)` | A tuple |
| `()` | `()` | The unit type, returned by functions with no result |

Boolean operators are words:

```aether
if battery < 3.3 V and not charging {
    enter_low_power()
}
```

## Quantities

Numbers with units are first-class types: `3.7 V` is a `Volt`, `100 ms` is a `Duration`, and `21.5 degC` is a `Celsius`. They behave like numbers but the compiler tracks their dimensions. They have their own chapter: [Physical units](../correctness/units.md).

## Conversions

There are no implicit numeric conversions. Use `as` for conversions that cannot lose information, and the named methods for those that can:

```aether
let small: UInt8 = 200
let wide = small as UInt32           // always fine
let back = wide.try_into<UInt8>()    // Result: fails above 255
let f = 3.9 as Float
let n = f.round() as Int             // float to int is explicit about rounding
```

Converting into a [range type](../correctness/contracts.md) with `as` is allowed only when the compiler can prove the value is in range.
