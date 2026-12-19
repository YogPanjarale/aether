# Values and types

::: objectives
- use the integer types, and know what happens on overflow and division by zero;
- convert between numeric types with `as`, `try_from` and `clamp`, and know which conversions `as` refuses;
- use floats, booleans, characters, strings and byte strings;
- calculate with physical quantities, and read the dimension errors;
- treat temperatures as points on a scale;
- use range types, and know how far the compiler tracks intervals;
- group values in arrays, tuples and options, and name things with `let`, `var`, `const` and `type`.
:::

Every example in this chapter is one task that runs once, in the first second. The interesting part is always the log line.

## Integers

Integer literals can be decimal, hexadecimal (`0x`) or binary (`0b`), with `_` between digits:

@run 02/integers.ae

Integer division rounds toward zero, so `-17 / 5` is `-3`, and the remainder has the sign of the dividend.

There are eight integer types, from `Int8` and `UInt8` to `Int64` and `UInt64`, plus `Size`, an unsigned 64-bit type for indices and lengths. `Int` is another name for `Int32`. A literal takes the type its context expects; with nothing to go on, it's an `Int`:

@run 02/int-types.ae

@fig type-sizes Sizes of the built-in types on the host, from the table in `SPEC.md` section 4. Quantities are `Float32` in their base unit, except `Duration`, which counts nanoseconds.

Because an unannotated literal is an `Int32`, a large one needs a type:

@run 02/literal-too-big.ae

The fix is to say what it is: `let big: Int64 = 3_000_000_000`.

The most negative value of each signed type can be written as a literal:

@run 02/int-min.ae

One less and it no longer fits:

@run 02/int-min-wrong.ae

### Overflow is a fault

Integer arithmetic is checked. A result that doesn't fit its type raises an `ArithmeticFault` instead of wrapping around. With no `on fault` clause on the task, the fault stops the program:

@run 02/overflow.ae

`252` and `254` fit a `UInt8`; `256` doesn't. The simulator printed the fault, stopped, and exited with code 1. Add `on fault restart` to the task, and the fault ends only that activation; the task's `state` goes back to its initial value and it runs again at its next release:

@run 02/overflow-restart.ae

Chapter 6 covers faults in full. Division by zero is an `ArithmeticFault` as well:

@run 02/div-zero.ae

## Conversions

There are no implicit conversions between numeric types, not even from a narrow type to a wider one:

@run 02/mixed-ints.ae

`as` converts, but only when no value can be lost. `UInt8` to `UInt16` widens, so it's allowed; `UInt16` to `UInt8` could lose a value, so it's refused:

@pair 02/widen.ae 02/narrow.ae

To narrow, ask at run time. `T.try_from(x)` gives `Ok(value)` or `Err(OutOfRange)`; `T.clamp(x)` gives the nearest value that fits:

@run 02/try-from.ae

## Floats, booleans and characters

`Float32` (also called `Float`) and `Float64` follow IEEE 754: dividing by zero gives infinity, and the square root of a negative number is NaN, with no fault. A float becomes an integer through `round`, `floor` or `ceil`, which give an `Int` and saturate at its limits:

@run 02/floats.ae

`as` from a float to an integer is refused, because it would have to choose how to round:

@run 02/float-cast.ae

`Bool` uses the words `and`, `or` and `not`. `and` and `or` short-circuit. Unlike C, bitwise `&` binds tighter than `==`, so `x & 1 == 0` means `(x & 1) == 0`:

@run 02/bools.ae

Comparisons don't chain:

@run 02/chained.ae

A `Char` is a Unicode scalar value, 4 bytes. `as` gives its code in `UInt32`, which holds every code:

@run 02/chars.ae

`{a}` prints the character itself; `{a:?}`, the debug form, prints it quoted, as `'A'`. The debug form of a string adds quotes too (next section).

`as UInt8` is refused, since a `Char` can be up to `0x10FFFF`:

@run 02/char-narrow.ae

## Strings and byte strings

In M1 a `Str` is a string literal: a pointer and a length, 16 bytes. Its debug form adds quotes. Escapes are the same as in `Char` literals:

@run 02/strings.ae

Strings you can build and change are `Text`, on a heap; chapter 5 covers them. A *byte string*, `b"..."`, is not a string at all but an array of bytes, `[UInt8; N]`. It's how protocols spell their magic numbers:

@run 02/byte-strings.ae

## Quantities and units

A number followed by a unit is a *quantity literal*: one token, so `10 Hz` is a frequency, and `1.0 / 10 Hz` is `1.0 / (10 Hz)`. The type follows from the unit: `3.3 V` is a `Volt`, `250 mA` an `Ampere`, `7.66 km` a `Meter`. Multiplying and dividing combine dimensions as physics does:

@run 02/quantities.ae

A volt times an ampere is a `Watt`; a distance over a duration is a `MeterPerSecond`; one over a frequency is a `Duration`. `value_in(mV)` gives the number in a chosen unit, as a `Float32`. Quantities are `Float32` in their base unit, so `3.3 V` in millivolts is `3299.9998`, not `3300`: 3.3 has no exact binary form.

@fig dimensions Adding and subtracting need the same quantity; multiplying and dividing make a new one, if it has a name.

Quantities print in their base unit, with up to three decimals:

@run 02/quantity-print.ae

Minutes print as seconds, kibibytes as bytes, and degrees as radians (`90.0 deg` is 1.571 rad).

Adding different kinds of quantity is the classic mistake. The compiler names both:

@run 02/units-mismatch.ae

Only products with a name are allowed. A metre times a metre is an area, which has no named quantity in M1:

@run 02/unnamed-dimension.ae

### Durations and instants

`Duration` is the exception among quantities: it's a whole number of nanoseconds in an `Int64`, so timing never rounds. `clock.now()` gives an `Instant`, a point in time since the system started. An `Instant` minus an `Instant` is a `Duration`; an `Instant` plus a `Duration` is an `Instant`:

@run 02/durations.ae

### Temperatures are points

`18.5 degC` is a point on a scale, of type `Celsius`. The difference of two such points is a `TempDelta`, written in kelvin (`K`). A `Celsius` plus a `TempDelta` is a `Celsius` again:

@run 02/temps.ae

@fig affine `Celsius` values are points on a scale; their differences are `TempDelta`s.

Adding two temperatures has no physical meaning, so it's refused, and the help says how to take a mean:

@run 02/temps-add.ae

::: planned Kelvin as an absolute temperature
The guide lists `Kelvin` as an absolute temperature type. In M1, `K` literals are always `TempDelta`.
:::

## Range types

A range type is an integer type with bounds that the compiler tracks:

@run 02/range-types.ae

`describe(50)` is fine: a constant has a known value. A value is accepted into `Percent` only if the compiler can show it fits. A plain `UInt8` could be anything from 0 to 255:

@run 02/range-reject.ae

The compiler tracks the interval of each expression: a constant is one value; `raw % 101` is 0 to 100; arithmetic on intervals gives intervals. But it doesn't learn from tests. Inside `if raw <= 100`, `raw` is still any `UInt8`:

@run 02/range-no-narrowing.ae

@fig range-types Which values convert into `Percent` without a run-time check.

There are three ways in: arithmetic that proves the bound, `try_from` with a run-time check, and `clamp`:

@run 02/range-convert.ae

## Arrays, tuples and options

An array has a fixed length, part of its type: `[UInt8; 4]`. `[0; 4]` repeats a value. Indices are `Size`, and `&xs[1..4]` borrows a slice of elements 1 to 3:

@run 02/arrays.ae

An index the compiler can't prove in range gets a run-time check. A failure raises `ContractFault`:

@run 02/array-bounds.ae

`{s:?}` prints a slice's elements, like an array's, and `[]` for an empty one:

@run 02/slice-debug.ae

A tuple groups values of different types. Take it apart with a pattern:

@run 02/tuples.ae

There is no `.0` field syntax:

@run 02/tuple-field.ae

`T?` is short for `Option<T>`: `Some(value)` or `None`. `unwrap_or` gives the value or a default:

@run 02/options.ae

## Names: let, var, const and type

`let` binds a name that can't be assigned again; `var` binds one that can. A later `let` with the same name *shadows* the earlier one: it's a new binding, which may even have a different type.

@pair 02/shadowing.ae 02/let-assign.ae

`const` declares a value the compiler works out, at the top level of a file. `comptime assert` checks a fact about constants when compiling:

@run 02/constants.ae

When the fact is false, the build stops and the note shows the values compared:

@run 02/comptime-fail.ae

`type` gives a type another name. It's the same type, so values move freely between the two names:

@run 02/aliases.ae

## Common mistakes

::: mistake Mixing integer widths
`a + b` with `a: UInt8` and `b: UInt16` is `E0201`. Widen with `as`: `(a as UInt16) + b`.
:::

::: mistake Narrowing with `as`
`as` never loses a value, so `UInt16 as UInt8`, `Float32 as Int32` and `Char as UInt8` are all `E0205`. Use `try_from`, `clamp`, or `round`.
:::

::: mistake Expecting a test to narrow a range
`if raw <= 100 { let p: Percent = raw }` is still `E0802`. Convert with `Percent.try_from(raw)` or `Percent.clamp(raw)`.
:::

::: mistake Adding temperatures
`(a + b) / 2.0` on two `Celsius` values is `E0203`. Use `a + (b - a) / 2.0`.
:::

## Summary

- Integer types have fixed widths; arithmetic is checked, and overflow or division by zero is an `ArithmeticFault`.
- `as` only widens; `try_from` and `clamp` narrow at run time; floats become integers through `round`, `floor` or `ceil`.
- Quantities carry dimensions, checked by the compiler. Temperatures are points, and their differences are `TempDelta`.
- Range types are integers with tracked bounds; intervals come from constants and arithmetic, not from tests.

## Exercises

1. A 5 V rail draws 120 mA. Compute the power and print it in milliwatts. Why isn't it exactly 600?
2. A 12-bit ADC gives a `UInt16` from 0 to 4095. Convert it to `Percent` (`UInt8 range 0..=100`) by dividing by 41 and clamping. Would `try_from` succeed for a reading of 3000?
3. Compute the mean of 18.5 °C and 24.0 °C without an error.
4. Fix `mixed-ints.ae` by widening, then try to fit the sum back into a `UInt8` with `try_from`.
5. Write a `UInt8` counter, starting at 253, that goes back to 0 after 255 instead of faulting.

## Solutions

**1.** `5 V * 120 mA` is a `Watt`. In milliwatts it prints `599.99994`, because quantities are `Float32`, and 0.12 has no exact binary form:

@run 02/ex1-power.ae

**2.** `3000 / 41` is `73`, in range, so `clamp` gives 73 and `try_from` gives `Ok(73)`:

@run 02/ex2-percent.ae

The division alone isn't enough: `raw / 41` is still a `UInt16`, a different type from `Percent`, and as far as the compiler knows `raw` could be 65535. Converting needs `clamp` or `try_from`:

@run 02/ex2-direct.ae

**3.** Average through the difference:

@run 02/ex3-average.ae

**4.** The sum, 1200, doesn't fit a `UInt8`, so `try_from` gives `Err(OutOfRange)`:

@run 02/ex4-sum.ae

**5.** Test before adding, so the addition never overflows:

@run 02/ex5-wrap.ae
