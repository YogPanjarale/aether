# Hardware and spacecraft

::: objectives
- take a board's peripherals and give each to one task with `owns`;
- read the ADC and convert counts to volts;
- declare CCSDS packets, encode and decode them, and know their byte layout;
- send packets down a UART to the simulator's ground side, and receive commands;
- drive the simulator with scripts, and check expectations;
- follow the onboard-computer demo end to end, and the mistakes it's built to catch;
- know what changes on the Shrike-Lite board.
:::

## The board

A real-time program can declare a board as its first system item: `board = SimSat.take()`. `SimSat` is the simulated satellite board built into the compiler. It has an ADC with 19 channels, two UARTs and 32 pins. A task takes what it needs in its header, with `owns`:

@run 08/led.ae

`board.pins.pa5.into_output()` takes pin `pa5` out of the board and configures it as an output. The task owns the pin from then on; its body uses it as `led`. Pins in the simulator keep their level without showing it, so this program logs what it did.

### One owner per peripheral

The point of `owns` is that the compiler knows who uses each peripheral. Two tasks can't own the same one:

@run 08/owned-twice.ae

Taking a whole peripheral after a part of it is taken is the same mistake:

@run 08/owned-parent.ae

@fig ownership-tree The board's peripherals form a tree; each path can have one owner, and taking a part rules out taking its parent.

The help gives the design rule this enforces: one task owns a device, and others send it requests through a channel. `board` must come first in the system:

@run 08/board-not-first.ae

### The ADC

`adc.read(ch)` returns a 12-bit count, or `Err(.Timeout)`. It takes 50 µs in the simulator, so its effects are `hw, block(50 us)`. `Volt.from_counts` converts a count to volts, given the full scale and the number of bits:

@run 08/adc.ae

The simulated ADC holds channel 0 at about 1.97 V, plus a small step every 100 ms, so successive readings differ by a few counts. The first log line is at 50.09 µs, after the read.

## Devices

Real peripherals are registers at addresses, with bit fields. `device` declares that layout:

@run 08/device.ae

The compiler parses device declarations and accepts this one. It doesn't generate register access from them yet: SimSat's peripherals are built into the compiler, and so are the Shrike-Lite's.

The compiler does check the layout. Overlapping fields, an offset that isn't a multiple of the register's size, and a field past the end of its register are all `E0703`:

@run 08/device-bad.ae

So is a field with more access than its register, such as a writable field in a `read` register, or a readable one in a `write_only` register:

@run 08/device-access.ae

These checks cover offsets and bit ranges written as literals. Ones written with named constants aren't checked yet.

## CCSDS packets

Spacecraft talk to the ground in CCSDS space packets: a 6-byte primary header, the data, and here a 16-bit CRC. A `packet` declares one, with each field's type on the wire and, for quantities, its scale:

@run 08/packet.ae

Read the fields:

- `op_mode: Mode as UInt8`: an enum, sent as its `@repr` value.
- `temp: Celsius as Int16 per 0.01 degC`: 21.48 °C is sent as 2148.
- `battery: Volt as UInt16 per 1 mV`: 3.95 V is sent as 3950.
- `samples: UInt8` and `faults: UInt16`: integers, as they are.

`DATA_SIZE` is the field bytes, 8; `WIRE_SIZE` adds the header and CRC, 16. `encode` returns how many bytes it wrote. The second activation's bytes differ in byte 3 (the sequence count, which the runtime increments for each packet) and in the CRC.

@fig ccsds The 16 bytes of the first packet, and the first two bytes bit by bit.

The CRC is CRC-16/CCITT-FALSE over everything before it, big-endian, like every multi-byte field.

### Decoding

`decode` checks a whole packet: its length, its header, its CRC, then each field's range:

@run 08/packet-decode.ae

Changing byte 6 (the mode) breaks the CRC before the range check is reached, so it's reported as `Crc`. Flipping a bit of the CRC is `Crc` too; five bytes are the wrong length.

### Encoding errors

A value that doesn't fit its wire type is an error at run time: 3.3 V is 330 in units of 10 mV, which doesn't fit a `UInt8`. A buffer shorter than `WIRE_SIZE` is refused:

@run 08/packet-range.ae

The scale is checked against the field. A volt field counted in milliamps is `E0203`:

@run 08/packet-units.ae

A quantity field needs a scale, or the count would have no unit:

@run 08/packet-no-per.ae

Without `as`, a field's type must already be an integer. A `Bool` needs an integer wire type, such as `as UInt8`:

@run 08/packet-bool.ae

## Talking to the ground

`uart1` on SimSat is the downlink. A packet written to it travels at 115 200 baud to the simulator's *ground side*, which decodes each packet the program declares and prints it:

@run 08/downlink.ae

The packet is 14 bytes (6 of header, 4 + 2 of data, 2 of CRC). At 86.8 µs a byte it takes 1.215 ms on the wire, and the ADC read before it 50 µs, so it arrives 1.266 ms after the task's release. `write` never blocks: it queues the bytes, or returns `Err(.Busy)` when the 1 KiB transmit buffer is full.

### Simulation scripts

A *script* changes the simulated world as the program runs, and states what should happen. Events set ADC levels, ramp them, make the ADC fail or stick, disconnect a UART, or send a command up. Expectations are checked after the run:

@code 08/script.sim

@run 08/downlink-script.ae

The ramp starts at 600 ms. The packet at 1.25 s was written while the link was down: `write` returned `Disconnected`, and its sequence number, 5, never reached the ground. All three expectations were met, so the run exited with 0; an unmet one makes it exit with 3.

### The uplink

`uart2` carries commands up. `read` never blocks: it returns the bytes that have arrived, which may be part of a packet, so the task keeps them in its `state` until there's a whole one:

@code 08/uplink.sim

@run 08/uplink.ae

## The onboard computer

`examples/obc/` in the repository is the program the first milestone was built for: a small satellite's onboard computer. The course has a copy in `examples/08/obc/`. It has five tasks:

| Task | Released | Does |
| --- | --- | --- |
| `sample` | every 100 ms, deadline 20 ms | reads the thermistor and the battery from the ADC |
| `health_check` | on each reading, at most every 100 ms | raises faults for implausible temperatures and a low battery |
| `build_telemetry` | every second | averages the last ten readings into a housekeeping packet in a pool frame |
| `downlink` | every 100 ms | writes waiting frames to `uart1` |
| `uplink` | every 100 ms | reads `SetMode` commands from `uart2` |

@fig obc-architecture The onboard computer: tasks, channels, the pool and the peripherals.

### The types and the sensors

`types.ae` declares the data and the faults:

@code 08/obc/src/types.ae

`sensors.ae` reads the two channels. `read` is public, so it declares its effects: two reads of 50 µs.

@code 08/obc/src/sensors.ae

`to_celsius` divides a voltage difference by a voltage, which gives a plain number, and multiplies by `1.0 K` to make a temperature difference.

### Telemetry and commands

`telemetry.ae` declares the housekeeping packet, the frame that carries it, and `summarise`, which averages a window of readings. Temperatures are averaged through their differences from 0 °C, as in chapter 2.

@code 08/obc/src/telemetry.ae

`comptime assert` checks, at compile time, that a packet fits a frame. `commands.ae` declares the one telecommand:

@code 08/obc/src/commands.ae

### The system

@code 08/obc/src/main.ae 1-39

`sample` owns the ADC and sends each reading on two channels, one for telemetry and one for the health check. `health_check` is sporadic, released by `to_health`, with the highest priority. Its faults are ignored: they're recorded in the fault log, which the telemetry reports.

@code 08/obc/src/main.ae 41-72

`build_telemetry` drains the readings into a ring of the last ten, and applies any mode change. In safe mode it sends a packet every 5 s instead of every second. It takes a frame from the pool, encodes the packet into it, and sends the `Owned` frame, an 8-byte handle, on `frames`. If the pool is empty or the channel full, it counts a dropped frame instead of waiting.

@code 08/obc/src/main.ae 74-119

`downlink` writes each frame; at the end of each iteration the frame is dropped, and its slot returns to the pool. `uplink` collects bytes, decodes whole `SetMode` packets, and shifts any bytes left over to the front, with bounded loops.

### Checking it

@code 08/obc-check.cmds
@out 08/obc-check

The memory report shows each task's stack, the 32 frames of 264 bytes, and the channels and task state, each against the system's budget. The schedule report shows every task meeting its deadline: `downlink` and `uplink`, at the lowest priority, could wait 9.3 ms in the worst case. `health_check`'s period is shown as `≥ 100 ms`, its `min_interval`. Every number rests on the five `@wcet` values, which the report lists as assumptions.

### Running it

@code 08/obc-sim.cmds
@out 08/obc-sim

A housekeeping packet each second, decoded by the ground side. The first, at 1.491 ms, averages the one reading taken so far.

The eclipse script makes things go wrong. `health_check` raises `LowBattery` on every reading once the battery passes 3.3 V, ten a second, so the command filters those lines out:

@code 08/obc/test/eclipse.sim

@out 08/obc-eclipse

@fig eclipse The eclipse script's events, and what the run printed.

What happened, in order: the battery sags from 2 s; the link drops at 5 s, so the packet built then is lost (there's no `seq=5`); the low-battery faults start at 5.6 s and the `faults` count in each packet climbs; at 7 s the ADC fails for 250 ms, and `sample` raises `ReadFailed` three times, restarting each time. Every expectation was met.

Commands go the other way. The ground switches the satellite to safe mode and back:

@code 08/obc/test/command.sim

@out 08/obc-command

In safe mode, the satellite sends its next packet at once (seq 3, `op_mode=Safe`) and then one every 5 s, so there's none at 4 and 5 s.

### The mistakes it catches

The demo's point is the errors. Each line below copies the program, makes one change with `sed`, and checks it: a second task owning the ADC; a blocking channel; adding a voltage to a temperature; a deadline too short for the schedule; the wrong message on a channel; and a pool over its budget.

@code 08/obc-mistakes.cmds
@out 08/obc-mistakes

## The Shrike-Lite board

The Shrike-Lite is a small board with an RP2040 microcontroller (Cortex-M0+, 264 KB of RAM) beside an FPGA that Aether doesn't use. `boards.ShrikeLite` has an ADC (channels 0 to 3, and 4 the chip's temperature sensor), the USB serial port as a `Uart`, and pins `gpio0` to `gpio29`; the user LED is on `gpio4`. The repository's `examples/shrike/` has four programs, copied into `examples/08/shrike/`. This is the first one:

@code 08/shrike/blink/src/main.ae

This course didn't have a board attached, so the programs were checked and built, not flashed:

@code 08/shrike.cmds
@out 08/shrike

`aether build` makes an ELF file and a `.uf2` image, which the board's USB boot loader accepts as a file copy. `aether flash` puts it on the board and `aether monitor` shows its output; neither was run here. The simulator runs SimSat programs only, so `aether sim` refuses a Shrike-Lite program.

On the board, according to `SPEC.md` B.2: releases come from the chip's 1 MHz timer; a task of higher priority preempts straight away, not at a loop iteration as in the simulator; deadlines raise `TimingFault` as in the simulator; log lines and packets go out over USB as text. The memory report doesn't count the runtime's own frames, about 290 bytes per preemption level in the debug runtime, and there's no guard below the stack yet, so leave a generous margin in `@budget(stack = ...)`.

## Common mistakes

::: mistake Sharing a peripheral
`E0702`. Give it to one task and send that task requests.
:::

::: mistake Waiting on a full channel in a sampling task
A `block` channel is `E0402`. Use `drop_oldest` for data where the newest matters, `reject` where every item must be accounted for.
:::

::: mistake Assuming a write reached the ground
`uart.write` succeeding means the bytes were queued. The link can go down afterwards, and the packet is lost; the sequence count lets the ground see the gap.
:::

## Summary

- `board = X.take()` first; `owns` gives each peripheral to one task, checked by the compiler.
- `packet` declares CCSDS packets with wire types and scales; `encode` and `decode` check sizes, ranges, headers and the CRC.
- The simulator's ground side decodes downlinked packets and sends commands up; scripts change the world and check expectations.
- The OBC demo combines all of it, and its six mistakes show the checks at work.

## Exercises

1. Make two tasks blink two different pins, at 1 Hz and 4 Hz.
2. Declare a `Power` packet with a rail voltage (per 1 mV), a current (per 1 mA) and a heater flag. Encode one and decode it again.
3. Write a task that raises `PowerFault.Brownout` when ADC channel 0 is below 1.5 V, and a script that sags the supply to check it.

## Solutions

**1.** Different pins, different owners:

@run 08/ex1-two-leds.ae

**2.** The flag needs `as UInt8`, since a `Bool` isn't an integer. 13 bytes: 6 of header, 2 + 2 + 1 of data, 2 of CRC. The values come back as written:

@run 08/ex2-power.ae

**3.** The ramp goes from 2.0 V at 300 ms to 1.2 V at 600 ms, passing 1.5 V at about 488 ms; the next reading, at 500 ms, raises the fault, and so does the one at 600 ms. From 700 ms the supply is back.

@code 08/ex3.sim

@run 08/ex3-brownout.ae
