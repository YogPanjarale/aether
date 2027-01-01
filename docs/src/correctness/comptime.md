# Compile-time evaluation

:::planned Mostly not built
Today's compiler evaluates constant expressions only: `const` items (arrays included) and `comptime assert` without a message, using literals, other constants, arithmetic, comparisons and a packet's `WIRE_SIZE` (`SPEC.md` 3.2). `const fn`, `static`, `comptime if`, `size_of`, `assert` and the `target.*` and `build.*` constants aren't in the compiler.
:::

Much of what an embedded program needs can be computed before it ever runs: lookup tables, CRC polynomials, register configurations, buffer sizes. Aether lets ordinary code run at compile time, an idea it borrows from Zig's `comptime`.

## `const fn`

A `const fn` can be called at compile time. It must be pure:

```aether
const fn crc16_table(poly: UInt16) -> [UInt16; 256] {
    var table = [0; 256]
    for i in 0..256 {
        var crc = (i as UInt16) << 8
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 { (crc << 1) ^ poly } else { crc << 1 }
        }
        table[i] = crc
    }
    table
}

static CRC_TABLE: [UInt16; 256] = crc16_table(0x1021)   // evaluated by the compiler, stored in flash
```

The same function can still be called at runtime. Whether it runs at compile time depends on where it is used: initialising a `const` or `static`, or a capacity, forces compile-time evaluation.

## Compile-time assertions

`comptime assert` checks a condition during compilation. It is the cheapest test you will ever write:

```aether
comptime assert TelemetryFrame.WIRE_SIZE <= 256, "frames must fit one SpaceWire packet"
comptime assert size_of<Reading>() == 16
comptime assert SAMPLE_RATE * WINDOW == 1 s
```

## Compile-time configuration

`comptime if` selects code based on constants such as the target profile or a feature flag. The branch not taken is not compiled, so it may use modules the target does not have:

```aether
comptime if target.profile == Profile.Native {
    import os.fs
    fn persist(r: &Reading) uses io { fs.append("history.bin", r.encode()) }
} else {
    fn persist(r: &Reading) { }       // no storage on bare-metal builds
}
```

Available constants include `target.profile`, `target.arch`, `target.board`, `build.release` and features from `aether.toml`.

## Computing register values

Clock trees and baud-rate dividers are classic sources of bugs. Computing them at compile time turns a wrong configuration into a build error:

```aether
const fn uart_divisor(clock: Hertz, baud: UInt32) -> UInt16 {
    let div = (clock.value_in(Hz) / baud as Float).round() as UInt32
    let actual = clock.value_in(Hz) / div as Float
    assert (actual - baud as Float).abs() / baud as Float < 0.02, "baud error above 2%"
    div as UInt16
}

const UART1_DIV = uart_divisor(84 MHz, 115_200)
```

An `assert` that fails while a `const fn` is being evaluated at compile time becomes a compile error at the call site, so `UART1_DIV` can never hold a divisor with more than 2% baud error.

## Limits

Compile-time code runs in an interpreter inside the compiler with a step limit (one million steps by default, configurable in `aether.toml`). It cannot perform effects, read files or access the network, so builds stay reproducible.
