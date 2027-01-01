# Physical units

:::planned Partly built
Today's compiler checks the units in the literal table below. Energy (`Joule`), data rates, absolute `Kelvin`, integer-backed quantities, `to_int_in` and units of your own aren't built; each is marked where it comes up. `SPEC.md` 2.4 and 5.3 have the details, and [what Aether checks](limits.md) says what unit checking can't catch.
:::

Embedded software is full of physical quantities: volts, amps, degrees, metres per second, milliseconds. In most languages they are all just `float`, and the only thing preventing you from adding a voltage to a temperature is a comment. In Aether, quantities are types.

```aether
let v = 3.7 V
let i = 450 mA
let p = v * i            // Watt: 1.665 W

let bad = v + i
```

```diag
error[E0203]: cannot add `Volt` and `Ampere`
  --> src/power.ae:5:11
   |
 5 | let bad = v + i
   |           - ^ - `Ampere`
   |           |
   |           `Volt`
   |
note: `Volt` is a voltage and `Ampere` is a current; adding needs the same kind of quantity
```

Unit checking happens entirely at compile time. At runtime a `Volt` is a `Float32`, with no wrapper and no overhead. (A `Duration` is an `Int64` count of nanoseconds.)

## Literals

A number followed by a unit symbol is a quantity literal. The space is optional.

| Quantity | Type | Units |
| --- | --- | --- |
| Time | `Duration` | `ns`, `us`, `ms`, `s`, `min`, `h` |
| Frequency | `Hertz` | `Hz`, `kHz`, `MHz` |
| Voltage | `Volt` | `mV`, `V` |
| Current | `Ampere` | `mA`, `A` |
| Power | `Watt` | `mW`, `W` |
| Temperature | `Celsius` | `degC` |
| Temperature difference | `TempDelta` | `K` |
| Length | `Meter` | `mm`, `m`, `km` |
| Angle | `Radian` | `rad`, `deg` |
| Velocity | `MeterPerSecond` | `m/s`, `km/s` |
| Acceleration | `MeterPerSecondSquared` | `m/s^2` |
| Mass | `Kilogram` | `g`, `kg` |
| Force | `Newton` | `N`, `kN`, `lbf` |
| Impulse | `NewtonSecond` | `N*s`, `kN*s`, `lbf*s` |
| Pressure | `Pascal` | `Pa`, `kPa` |
| Data size | `Bytes` | `B`, `KiB`, `MiB` |

:::planned More units
Energy (`Joule`), data rates (`BitRate`, with `bps`, `kbps` and `Mbps`) and absolute temperatures in `Kelvin` are designed but not in the compiler. `K` is always a difference.
:::

Prefixes scale the stored value: `450 mA` is stored as `0.45` in an `Ampere`. Conversions between compatible units are exact constants folded at compile time.

## Arithmetic

Multiplication and division combine dimensions, and the result type is derived automatically. The result must be one of the quantities in the table: `Watt * Duration` is an energy, which has no type yet, so it's `E0190`.

```aether
let speed: MeterPerSecond = 7.66 km / 1 s
let period: Duration = 1.0 / 10 Hz         // 100 ms
let ratio = 3.3 V / 5.0 V                  // dimensionless: a plain Float
```

The same rule relates forces, masses and motion, so a rocket burn reads as the physics does:

```aether
let thrust = 2.2 kN
let j = thrust * 30 s          // NewtonSecond: 66000 N*s
let dv = j / 500 kg            // MeterPerSecond: 132 m/s
let a = thrust / 500 kg        // MeterPerSecondSquared: 4.4 m/s^2
let wrong = thrust + j         // error[E0203]: a force and an impulse
```

`lbf` and `lbf*s` are converted to newtons and newton-seconds when the literal is read, as `km` is to metres, so `1000 N*s + 100 lbf*s` is `1444.822 N*s`. There is no imperial quantity type to mix up with the SI one.

Dimensionless results are ordinary numbers, which is how you leave the unit system on purpose: `let pct = ratio * 100.0`.

## Temperatures are affine

Absolute temperatures and temperature differences are different things. Adding two absolute temperatures is meaningless, but subtracting them gives a difference:

```aether
let inside = 21.5 degC
let outside = -40.0 degC
let delta: TempDelta = inside - outside     // 61.5 K
let warmer = outside + 10.0 K               // Celsius + TempDelta = Celsius
let nonsense = inside + outside             // error[E0203]
```

## Getting numbers in and out

Hardware gives you raw counts and wire formats need integers. Conversions are explicit and name the unit:

```aether
let raw: UInt16 = adc.DR.read()                     // planned: register access isn't built yet
let v = Volt.from_counts(raw, full_scale: 3.3 V, bits: 12)

let f: Float = v.value_in(V)                        // leave the unit system
let mv = Int16.clamp(v.value_in(mV).round())        // whole millivolts
```

`from_counts` is only on `Volt`. A [packet](../hardware/packets.md) field converts for you: `battery: Volt as UInt16 per 1 mV`. A shorter `v.to_int_in(mV)` is planned.

## Integer-backed quantities

:::planned Not in the compiler yet
`Quantity<Int16, mV>` doesn't exist yet. Every quantity is a `Float32`, except `Duration`.
:::

On targets without an FPU, or for exact fixed-point arithmetic, a quantity can use an integer representation:

```aether
type MilliVolt16 = Quantity<Int16, mV>

let cell: MilliVolt16 = 3_712 mV
let sum = cell + 15 mV              // stays Int16 millivolts; overflow is checked
```

## Defining your own units

:::planned Not in the compiler yet
`unit` and `quantity` are reserved words, and declaring either is `E0190`. The syntax below is the design.
:::

Units and quantities for your domain will be declared alongside the standard ones:

```aether
unit rpm = 1.0 / 60.0 * (1 / s)
quantity WheelSpeed = Float of rpm
```

:::design Prior art
Units as types appear in F# (units of measure), in Ada through dimension aspects in GNAT, and in C++ and Rust as libraries. Aether builds them into the language so that literals, error messages and register conversions all understand them, and so that packet definitions can state a field's unit and scale.
:::
