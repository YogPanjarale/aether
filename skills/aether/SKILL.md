---
name: aether
description: Write, check, run and fix programs in Aether (.ae files), a systems language for satellites, robots and flight controllers whose compiler checks units, ownership, blocking, deadlines and memory budgets. Use when creating or editing .ae files, working in a project with an aether.toml, running the `aether` command, or explaining an Aether error code such as E0504.
---

# Writing Aether

Aether looks like Rust and isn't. Rust habits are the main source of errors, so read this before writing any, and run `aether check` after every edit.

**What to trust.** The compiler first, then `SPEC.md` in the Aether repository. The guide (the `docs/` folder and the website) describes the whole planned language: `supervise`, `mode`, `shared`, `select`, `with_timeout`, `requires`, `net.http` and much else there **does not exist yet**. Old sections of `SPEC.md` say "not in M1" about things its appendices later add (generics, traits, closures, iterators, `native`); the appendices win. Don't invent an API: if it isn't here, in [reference.md](reference.md) or in `SPEC.md`, assume it doesn't exist and ask `aether check`.

Every sample here is part of a complete program in [examples/](examples/). Start from the one nearest your task:

| File | Shows |
| --- | --- |
| `satellite.ae` (+ `.sim`) | SimSat: ADC, channel, sporadic task, faults, `@wcet`, a simulation script |
| `modules/` | Two files: a CCSDS packet, a pool, a UART, a bounded `while` |
| `board.ae` | The Shrike-Lite (RP2040) board: LED and ADC |
| `native.ae`, `files.ae` | Linux: heap, `List`, `Text`, parsing bytes, async tasks, `io.fs` |
| `page.ae` | A web page (WebAssembly) |
| `units.ae`, `numbers.ae`, `shapes.ae` | Quantities; conversions; methods, traits, closures, iterators |
| `mistakes/` | One rejected program per common error, with the compiler's output |

## The loop

```sh
aether new my_sat                          # a SimSat project: aether.toml, src/main.ae
aether check                               # in a project; or: aether check file.ae
aether sim --for 2s                        # build and run on the simulator
aether sim --script test/faults.sim        # with scripted sensor inputs and expectations
aether explain E0504                       # what a code means, usually with an example
aether report schedule                     # worst-case response times against deadlines
aether report memory                       # stack, pools and static memory against @budget
aether fmt src                             # standard layout
```

1. Write the smallest version, and `aether check` it. Exit code 0 and no output means it passed.
2. Fix the **first** error, then check again: a syntax error hides later ones. Read the `help:` line; it is usually the fix.
3. `aether sim`, and read the log lines and the summary. Checking isn't running: index, overflow and deadline faults happen at run time.

`aether sim` runs SimSat and `native` programs, not pages or Shrike-Lite programs. It exits 0 at the end of the time, 1 if a fault stopped the program, 3 if a script's expectation failed.

## Program shape

One file is the entry. A runnable program has exactly one `system`, which holds everything that runs; there is no `main` function. Items go in any order.

```aether
@profile(realtime)
@budget(stack = 4 KiB, static = 1 KiB)
system Power {
    board = SimSat.take()

    channel readings: Channel<Reading, capacity = 4, overflow = drop_oldest>

    @wcet(1 ms)
    task sample every 100 ms deadline 20 ms priority 2
        owns adc = board.adc1
        state count: UInt32 = 0
        on fault restart
    {
        let raw = adc.read(BATTERY_CH).or_raise(PowerFault.ReadFailed)
        let battery = Volt.from_counts(raw, full_scale: 3.3 V, bits: 12) * 2.0
        count += 1
        readings.tx.send(Reading { battery, taken_at: clock.now() })
        if count % 5 == 0 {
            log.info("sample {count}: {battery}")
        }
    }

    @wcet(200 us)
    task watch on readings.rx min_interval 100 ms deadline 50 ms priority 3
        on fault ignore
    {
        let r = readings.rx.take()
        if r.battery < 3.3 V {
            raise PowerFault.LowBattery(r.battery)
        }
    }
}
```

| | `realtime` on SimSat | `realtime` on Shrike-Lite | `native` | `wasm_browser` |
| --- | --- | --- | --- | --- |
| Import | `boards.SimSat` | `boards.ShrikeLite` | none | none |
| `board = X.take()`, first item | yes, if it uses hardware | yes | not needed | no (`E0110`) |
| `priority`, `deadline`, `@wcet` | yes | yes | yes, on periodic and sporadic tasks | no (`E0406`) |
| `async task`, `.await` | no (`E0190`) | no | yes | yes |
| `heap`, `List`, `Text`, `HashMap` | no (`E0403`) | no | yes | yes |
| Blocking (`adc.read`, a `block` channel) | bounded only | bounded only | bounded only | no (`E0403`) |
| Run it | `aether sim` | `aether flash`, `aether monitor` | `aether sim`, or `aether build` and run | `aether build`, then load the `.js` from a page |

## Tasks

- **Periodic:** `task name every 100 ms`. The body runs once per period, so don't write a loop around it.
- **Sporadic:** `task name on ch.rx min_interval 100 ms`. `min_interval` is required. `ch.rx.take()` gives the message, and only works there.
- **Async** (`native`, `wasm_browser`): `async task name { ... }` starts once and may `loop`, if the loop awaits.
- Header clauses go between the release and `{`, in any order, **with no commas**. Higher `priority` numbers win. The deadline defaults to the period and can't be longer than it.
- `owns x = board.adc1` takes a peripheral for this task alone. `board` can't be used in a body.
- `state n: UInt32 = 0` lives between activations; a plain `var` doesn't. The initial value is a constant or a call such as `Ring.new()`, not `clock.now()`. `state` and `owns` can't be moved out of the task.
- **Channels, pools, `owns` and `state` are visible only in task bodies**, not in functions: pass `&var adc` or a value, and send from the body.

## Channels

Tasks share data only through channels. Each has one sending task and one receiving task (`E0601`): for two receivers, make two channels and send twice.

| `overflow =` | `ch.tx.send(x)` |
| --- | --- |
| `drop_oldest` | always succeeds, returns `()` |
| `reject` | returns `Result<(), Full<T>>`, which must be used |
| `block` | waits; an error in a real-time task (`E0402`) |

Receive with `for m in ch.rx.drain() { }`, `ch.rx.try_recv()` (an option), `take()` in a sporadic task, or `ch.rx.recv().await` in an async task. Sending moves the value unless its type is `@derive(Copy)`.

## Syntax that differs from Rust

| Rust | Aether |
| --- | --- |
| `a::b`, `Mode::Safe` | `a.b`, `Mode.Safe`; `.Safe` in a pattern |
| `let mut x` | `var x` |
| `&mut x`, `&mut self` | `&var x`, `&var self` |
| `&&`, `\|\|`, `!x` | `and`, `or`, `not x` |
| `i32`, `u8`, `f32`, `usize`, `bool`, `&str` | `Int` (or `Int32`), `UInt8`, `Float` (or `Float32`), `Size`, `Bool`, `Str` |
| `Option<T>` | `T?`, with `Some` and `None` |
| `struct P { x: i32, y: i32 }` | members on separate lines, or `;`: a comma is an error |
| `P { x: 1, y: 2 }` | the same: values do use commas |
| `impl P { }` | `extend P { }`; `impl Trait for P { }` is as in Rust |
| `#[derive(Clone, PartialEq)]` | `@derive(Copy, Eq, Debug)`; also `Hash`, `Default` |
| `println!("{}", x)` | `log.info("{x}")` |
| `f::<T>(x)` | no explicit type arguments; write the type on the binding |
| `Vec<T>` | `Vec<T, 8>` (fixed capacity), or `List<T, in heap>` with a heap |
| `x.unwrap()`, `expect`, `panic!` | `let ... else`, `match`, `?`, `.unwrap_or(d)`, `.or_raise(F.X)` |
| `while c { }` in a task | `while c bound 16 { }` |
| lifetimes, `unsafe`, macros, `use`, `mod`, `/* */`, tuple structs | none |

- **Newlines end statements** and separate members; `;` also works. A line that ends in an operator, `,`, `.` or `(` continues. Don't start a line with `.method()` or an operator.
- **Imports:** `import telemetry.{Housekeeping, Frame}` loads `telemetry.ae` beside the entry file. Exported items, functions and struct fields need `pub`. No `as`, no `*`.
- **Reserved words that make tempting names:** `mode`, `state`, `message`, `packet`, `channel`, `task`, `system`, `board`, `device`, `link`, `bus`, `field`, `reg`, `initial`, `enter`, `raise`, `select`, `schema`, `shared`, `test`, `type`, `unit`, `uses`, `from`, `as`, `in`, `bound`, `quantity`, `protocol`. Use `op_mode`, `msg`, `uplink`. The full list is in `reference.md`.
- **Results must be used** (`E0206`): handle them, or write `let _ = v.push(x)`.

## Units

A number with a unit is a typed quantity: `3.3 V`, `100 ms`, `25.0 degC`, `2.2 kN`. Names, not symbols, are the types: `Volt`, `Duration`, `Celsius`, `Newton`.

```aether
fn delta_v(thrust: Newton, burn: Duration, mass: Kilogram) -> MeterPerSecond {
    let impulse = thrust * burn         // Newton * Duration = NewtonSecond
    impulse / mass                      // NewtonSecond / Kilogram = MeterPerSecond
}

fn average(a: Celsius, b: Celsius) -> Celsius {
    a + (b - a) / 2.0                   // Celsius - Celsius = TempDelta
}
```

| Type | Literals | | Type | Literals |
| --- | --- | --- | --- | --- |
| `Duration` | `ns us ms s min h` | | `Kilogram` | `g kg` |
| `Hertz` | `Hz kHz MHz` | | `Newton` | `N kN lbf` |
| `Volt`, `Ampere`, `Watt` | `mV V`, `mA A`, `mW W` | | `NewtonSecond` | `N*s kN*s lbf*s` |
| `Celsius`, `TempDelta` | `degC`, `K` | | `MeterPerSecondSquared` | `m/s^2` |
| `Meter`, `MeterPerSecond` | `mm m km`, `m/s km/s` | | `Pascal` | `Pa kPa` |
| `Radian` | `rad deg` | | `Bytes` | `B KiB MiB` |

- `Kilogram`, `Newton`, `NewtonSecond`, `MeterPerSecondSquared` and `Pascal` are newer than release v0.0.1. If `5 kg` is refused, the compiler is that old.
- Write compound units **without spaces**: `5 N*s` is an impulse, `5 N * s` multiplies by a variable `s`.
- **Into a quantity:** multiply by one unit, `x * 1 V`, where `x` is a float. **Out of one:** `v.value_in(mV)`, or divide, `d / 1 s`. `as` does neither.
- **Scaling a quantity takes a float,** never an integer (`E0201`). The help says `as Float`, which works up to 16 bits; for an `Int`, write `pulse * (count as Float64)`. Dividing two alike quantities gives a `Float`.
- Different quantities don't add or compare (`E0203`). `lbf` converts as it's read, so `1000 N*s + 100 lbf*s` is right.
- **Celsius is absolute.** You can't add, scale or average two of them directly; go through `TempDelta`, as above.
- A product with no name in the table, such as `Newton * Meter`, is `E0190`. There's no area, energy, torque or user-declared unit: reorder the formula, or take floats out with `value_in`.
- Quantities are `Float32`, so `(3.3 V).value_in(mV)` prints `3299.9998`. `Duration` is whole nanoseconds.

## Numbers

Nothing converts by itself, and nothing loses a value quietly.

```aether
/// `None` for an empty slice.
fn mean(xs: &[UInt16]) -> Float64? {
    if xs.len() == 0 { return None }
    var sum: UInt32 = 0
    for x in xs { sum += *x as UInt32 }         // widening: allowed
    // Float32 holds every integer up to 24 bits and Float64 up to 53, so
    // a UInt32 goes to Float64, and a Size (64 bits) needs try_from first.
    let Ok(n) = UInt32.try_from(xs.len()) else { return None }
    Some((sum as Float64) / (n as Float64))
}
```

- **`as`** only widens (`E0205` otherwise). `UInt32 as Float` is refused, because `Float32` can't hold every `UInt32`.
- **Narrowing:** `UInt8.try_from(n)` gives a `Result<UInt8, RangeError>`; `UInt8.clamp(n)` gives the nearest value. Both take integers only.
- **Float to integer:** `x.round()`, `x.floor()` and `x.ceil()` give an `Int` and saturate: `(1.0e12).round()` is `2147483647`, with no fault. Check the range first if that matters.
- **Overflow and division by zero** of integers raise `ArithmeticFault` in every build. There are no wrapping operations, and integers have no `abs`, `min` or `max`: write an `if`. Floats have `abs`, `sqrt`, `sin` and `cos`; quantities have only `value_in`.
- **Indices are `Size`.** `for i in 0..xs.len()` gives one; an `Int` is `E0201`. A bad index raises `ContractFault`.
- **Range types:** `type Percent = UInt8 range 0..=100`. Testing `if x < 100` doesn't narrow `x`; use `Percent.try_from(x)` or `Percent.clamp(x)`.

## Loops, recursion and borrows

- In a real-time task, and anything it calls, `loop` and plain `while` are `E0504`. Use `for` over a range or collection, or `while cond bound N`, which gives `false` if it hit the bound:

```aether
        var step: UInt32 = 1
        let found = while step < 1000 bound 16 { step *= 2 }
```

- **No recursion,** in any profile (`E0503`). Use a loop and a `Vec`.
- **Borrows are lexical.** `let r = &v` borrows `v` until the end of the block, not until its last use (`E0302`). Borrow in the call instead (`f(&v)`), or put the borrow in an inner `{ }`.
- **Borrows can't be returned or stored** in a struct, tuple, option or collection (`E0190`). Return a value or an index, or fill in a `&var` parameter.
- `for x in &xs` gives `&T`: write `*x` for the number. A `.iter()` chain gives copies of `Copy` elements, so there it's just `x`.
- **Bind a slice before calling a method on it:** `let part = &buf[0..n]`, then `part.len()`. In release v0.0.1, `buf[0..n].len()` passes `check` and then crashes the compiler; newer ones compile it.

## Faults and effects

There are no exceptions or panics. A `@fault` enum is raised, which ends the task's current activation:

```aether
@fault
enum PowerFault {
    ReadFailed
    LowBattery(Volt)
}
```

- `raise PowerFault.LowBattery(v)`, or `result.or_raise(PowerFault.ReadFailed)` on a `Result` or an option.
- A task that can raise needs **`on fault restart`** (resets its `state`) or **`on fault ignore`** (keeps it), or it's `E0901`. Both carry on at the next release. Neither touches the task's peripherals or other tasks: after a `restart`, a pin stays as it was while `state` says otherwise. If `state` mirrors something outside the task, use `ignore`.
- No code runs on a fault and none can catch it: to react, return a `Result` and `match`.
- `ArithmeticFault`, `ContractFault` and `TimingFault` (past the deadline) aren't checked for a handler. In a task without `on fault`, they **stop the program**.
- Fault lines print the variant but not its payload. Log the value first if you need it.
- `?` works on a `Result` only in a function with the **same** error type, and on an option only in one returning an option. Nothing converts errors.
- **A `pub fn` must declare its effects** (`E0401`): `uses hw, block(50 us), alloc(main), raise(MathFault)`. Private functions are inferred. Copy the clause from the error's `help`.

## Logging

`log.debug`, `info`, `warn` and `error` take **one string literal**. A placeholder is only `{name}`, `{a.b}` or `{e:?}`: no expressions, calls, indexing, `{}` arguments, width or precision. Compute into a `let` first. Structs, enums, options and results need `:?`, and your own types `@derive(Debug)`. Quantities print in their base unit: `0.066 W`, `100 ms`.

## Common mistakes

| You wrote | Error | Fix |
| --- | --- | --- |
| `a && b`, `!a`, `{ x: Int, y: Int }`, a name like `mode` | `E0101` | `and`, `not`, new lines, another name |
| `ch.tx.send(x)` in a function; `i32`, `println` | `E0111` | send from the task body; `Int`, `log.info` |
| `{x:.2}` or `{x + 1}` in a log | `E0190` | `let y = x + 1`, then `{y}` |
| `-> &T`, or a borrow in a struct | `E0190` | return a value or an index |
| `xs[i]` with `i: Int`; a float where a `Volt` goes; `1 s * n` | `E0201` | make `i` a `Size`; `x * 1 V`; `1 s * (n as Float64)` |
| A force added to an impulse | `E0203` | fix the physics, usually a missing `* duration` |
| `x as UInt8`, `f as Int` | `E0205` | `UInt8.try_from(x)`, `f.round()` |
| A `Result` ignored | `E0206` | handle it, or `let _ = ...` |
| A value used after `send` | `E0301` | use it first, or `@derive(Copy)` |
| `let r = &v`, then `v.push(x)` | `E0302` | inner block, or borrow in the call |
| `let n = 0`, then `n += 1` | `E0305` | `var n = 0` |
| A `pub fn` with no `uses` | `E0401` | copy the clause from the help |
| `heap` in `realtime` | `E0403` | `Vec<T, N>`, `Ring<T, N>` or a `pool` |
| `push` to a `List` in a task with a written `deadline` | `E0405` | remove `deadline`, or use `Vec` |
| `priority` or `deadline` in a page or an async task | `E0406` | remove it |
| A function that calls itself | `E0503` | a bounded loop |
| `while c { }` in a real-time task | `E0504` | `while c bound N { }` |
| Two tasks sending on one channel | `E0601` | a channel for each sender |
| A deadline shorter than the response time | `E0603` | read the note; change periods, priorities or `@wcet` |
| Two tasks owning one peripheral | `E0702` | one owner, and a channel to it |
| `raise` without a handler | `E0901` | `on fault restart` or `ignore` |

Errors look like this, with the cause and usually the fix:

```text
error[E0603]: task `slow` can miss its deadline
 --> e0603-deadline.ae:7:27
  |
7 |     task slow every 20 ms deadline 6 ms priority 1 { log.info("slow") }
  |                           ^^^^^^^^^^^^^ deadline 6 ms
  |
note: worst-case response time is 7 ms:
        own execution      4 ms  (@wcet, e0603-deadline.ae:6)
        interference fast  3 ms  (higher priority, 1 release)
help: relax the deadline to at least 7 ms, or reduce the execution time of `slow` or of higher-priority tasks
```

Don't silence an error by weakening the program. Lowering `@wcet` to pass `E0603`, adding `let _ =` to a failed send, or `on fault ignore` to a fault that matters hides the problem the compiler found.

## What not to claim

`@wcet` figures are declared, not measured, and the simulator's times come from a cost model. A clean `aether check` means the program stays within its declared limits, not that it is safe or meets hard real-time deadlines on hardware. Say so when you report results.

For packets, pools, collections, heaps, async, files, web pages, closures, simulation scripts and the board, see [reference.md](reference.md).
