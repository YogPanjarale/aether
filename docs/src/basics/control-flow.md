# Control flow

:::planned Partly available
Everything here is built except reading a device's registers (`adc.SR.read()` in the `while` examples) and the `bare-metal` profile.
:::

## `if` and `else`

`if` is an expression. Conditions must be `Bool`; there is no truthiness.

```aether
let label = if temp > 60.0 degC { "hot" } else { "ok" }

if battery < 3.3 V {
    enter_low_power()
} else if battery < 3.6 V {
    reduce_downlink_rate()
}
```

## `match`

`match` compares a value against patterns and must cover every case. It is described in detail in [Pattern matching](pattern-matching.md).

```aether
let rate = match op_mode {
    Mode.Nominal => 1 Hz
    Mode.Safe => 0.1 Hz
    Mode.Fault(_) => 0.0 Hz
}
```

## `for` loops

`for` iterates over ranges, arrays, slices and collections. Arrays, `Vec` and `Ring` have a fixed capacity, so a `for` loop over one has a known maximum number of iterations. Collections in a heap, such as `List`, don't.

```aether
for i in 0..8 { ... }               // 0 to 7
for i in 0..=8 { ... }              // 0 to 8
for r in &history { ... }           // borrow each element
for (i, r) in history.iter().enumerate() { ... }
```

## `while` and `bound`

A `while` loop runs as long as its condition holds. In code that must have a bounded execution time, such as a real-time task or an interrupt handler, the compiler needs to know how many times it can run. You give it that bound:

```aether
while not adc.SR.read().eoc bound 1_000 {
    // spin until conversion completes, at most 1000 iterations
}
```

If the loop would run past its bound, it stops and the expression `while ... bound` evaluates to `false` so you can react:

```aether
let done = while not adc.SR.read().eoc bound 1_000 { }
if not done { raise SensorFault.Timeout }
```

:::design Why bounds are written in the code
Bounding loops is standard practice in flight software. NASA/JPL's "Power of Ten" rules, for example, require a fixed upper bound on every loop. Aether makes the bound a checked part of the syntax instead of a comment, so the worst-case analysis can use it and a reviewer can see it.
:::

In an `async` task, a `while` loop that awaits may be written without a bound. Periodic tasks need the bound in every profile, `native` and web pages included.

## `loop`

`loop` repeats forever and is allowed only where running forever makes sense: the main loop of an `async` task, or the top level of a `bare-metal` program. In a real-time task it is rejected:

```aether fails
task sample every 100 ms deadline 20 ms priority 3 {
    loop { poll() }
}
```

```diag
error[E0504]: unbounded loop in real-time task `sample`
  --> src/main.ae:2:5
   |
 2 |     loop { poll() }
   |     ^^^^ this loop has no bound
   |
note: real-time task bodies must finish before their deadline (20 ms)
help: a periodic task already repeats; move the body out of the loop,
      or write `while cond bound N { ... }`
```

## `break` and `continue`

`break` and `continue` work in all loops. `break` can carry a value out of a `loop`:

```aether
let frame = loop {
    let f = rx.recv().await
    if f.is_valid() { break f }
}
```

## Ranges

`a..b` is a half-open range and `a..=b` is inclusive. Ranges also appear in [range types](../correctness/contracts.md) and in register field positions: `field channel: UInt8 @ 4..8`.
