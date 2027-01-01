# Aether at a glance

This page shows most of the language in one pass. Each section links to the chapter that explains it properly.

:::planned What isn't built yet
This tour shows the design, and today's compiler has only part of it.

- **Not built:** [contracts](#contracts-and-range-types) (range types are), [register access](#hardware) (`device` blocks are only checked), [HTTP, MQTT](#networking-and-the-web), [schemas and services](#schemas-and-services), and [tagged literals, your own derives and macros](#extending-the-language).
- **Partly built:** in [Ownership](#ownership-and-borrowing), a function can't return a borrow, as `frame.bytes()` does. In [Bounded memory](#bounded-memory), only a task can use a pool by name, not a function. In [Systems](#systems-tasks-and-channels), there is no `supervise` (each task has `on fault restart` or `ignore`), and async tasks run in native programs and web pages, without `priority background`, not in `realtime` systems.
:::

## Values, functions and types

```aether
const MAX_RETRIES = 3

fn clamp(x: Int, lo: Int, hi: Int) -> Int {
    if x < lo { lo } else if x > hi { hi } else { x }
}

let limit = clamp(140, lo: 0, hi: 100)   // named arguments are optional
var attempts = 0                          // `var` is mutable, `let` is not
attempts += 1
```

Blocks are expressions, the last expression is the result, and statements end at the newline. See [Bindings and types](basics/bindings-and-types.md) and [Functions](basics/functions.md).

## Structs, enums and matching

```aether
struct Reading {
    temp: Celsius
    battery: Volt
}

enum Mode {
    Nominal
    Safe
    Fault(FaultCode)
}

fn describe(op_mode: Mode) -> Str {
    match op_mode {
        Mode.Nominal => "nominal"
        Mode.Safe => "safe"
        Mode.Fault(code) => code.name()
    }
}
```

`match` must be exhaustive. See [Structs and enums](basics/structs-and-enums.md).

## Physical units

```aether
let v = 3.7 V
let i = 450 mA
let p: Watt = v * i          // V × A = W, checked at compile time
let t = 21.5 degC
```

Units cost nothing at runtime. Adding a voltage to a current is a type error. See [Physical units](correctness/units.md).

## Ownership and borrowing

```aether
fn checksum(bytes: &[UInt8]) -> UInt16 { ... }   // shared borrow
fn reset(frame: &var Frame) { ... }              // exclusive borrow

let frame = Frame.empty()
let sum = checksum(frame.bytes())
link.send(frame)          // `frame` moves into the link
// frame.bytes()          // error[E0301]: use of moved value
```

See [Ownership and moves](memory/ownership.md) and [Borrowing](memory/borrowing.md).

## Bounded memory

```aether
pool frames: Pool<Frame, 32>                 // 32 slots, reserved statically

fn build(r: &Reading) -> Option<Owned<Frame>> uses alloc(frames) {
    var f = frames.take(Frame.empty())?      // None when the pool is full
    f.write(r)
    Some(f)
}

var history: Ring<Reading, 64> = Ring.new()  // capacity is part of the type
history.push_overwrite(r)                    // drops the oldest when full
```

Boards have no heap. Native and browser programs can declare heaps, each with a name and a limit. Allocation is an effect, named in the signature of every public function that does it. See [Where values live](memory/where-values-live.md) and [Effects](memory/effects.md).

## Contracts and range types

```aether
type BatteryPct = Int range 0..=100

fn charge(v: Volt) -> BatteryPct
    requires 3.0 V <= v and v <= 4.2 V
{
    let pct = ((v - 3.0 V) / 1.2 V * 100.0).round() as Int
    pct as BatteryPct    // accepted: the precondition proves 0 <= pct <= 100
}
```

The design is to prove contracts where possible, insert runtime checks elsewhere, and report which is which. See [Range types and contracts](correctness/contracts.md).

## Systems, tasks and channels

```aether
@profile(realtime)
@budget(stack = 8 KiB, pool = 16 KiB)
system Obc {
    channel readings: Channel<Reading, capacity = 16, overflow = drop_oldest>

    @wcet(2 ms)
    task sample every 100 ms deadline 20 ms priority 3
        owns adc = board.adc1
    {
        readings.tx.send(sensors.read(&var adc).or_raise(SensorFault.ReadFailed))
    }

    async task downlink priority background
        owns uart = board.uart1
    {
        loop {
            let r = readings.rx.recv().await
            telemetry.send(&var uart, r).await
        }
    }

    supervise {
        sample => restart(limit: 3, window: 10 s)
        otherwise => enter safe
    }
}
```

See [Systems and tasks](concurrency/systems-and-tasks.md), [Channels](concurrency/channels.md) and [Faults, supervision and modes](concurrency/faults-and-supervision.md).

## Hardware

```aether
device Adc {
    reg SR @ 0x00: UInt32 read { field eoc: Bool @ 1 }
    reg CR2 @ 0x08: UInt32 read_write { field adon: Bool @ 0; field swstart: Bool @ 30 }
    reg DR @ 0x4C: UInt16 read
}

fn start(adc: &var Adc) uses hw {
    adc.CR2.modify(|r| { r.adon = true; r.swstart = true })
}
```

Registers declare their access, and peripherals are owned values. See [Devices and registers](hardware/devices-and-registers.md).

## Networking and the web

```aether
let res = api.get(url"https://ops.example.com/passes?station={id}").await?
let passes: Passes = res.json().await?

pub const HK: mqtt.Topic<Housekeeping, codec = Packet> = topic"fleet/{sat: UInt16}/hk"
mq.publish(HK(sat: 7), &hk, qos: .AtMostOnce).await?
```

HTTP reads like JavaScript's `fetch`, MQTT topics have types, and the same code compiles to WebAssembly for the browser. Only what you use is linked. See [Networking overview](networking/overview.md), [Publish/subscribe and MQTT](networking/pubsub.md) and [WebAssembly and the browser](networking/webassembly.md).

## Schemas and services

```aether
schema Housekeeping {
    op_mode: Mode                     @ 1
    temp: Celsius per 0.01 degC    @ 2
    faults: Vec<FaultCode, 16>     @ 3
    reserved @ 4
}

service GroundOps {
    rpc list_passes(PassQuery) -> PassList    @deadline(5 s)
}
```

Schemas number their fields like Protocol Buffers, so old and new versions keep talking, and `aether schema check` rejects changes that would break them, including a changed unit or scale. Services are typed remote calls over HTTP, MQTT or a radio link, and both export to `.proto` for other languages. See [Schemas](contracts/schemas.md), [Services](contracts/services.md) and [Interface formats](contracts/interchange.md).

## Extending the language

```aether
let gateway = ip"10.0.0.1"                      // tagged literal, parsed at compile time

@derive(Json, Describe)                          // derives, including your own
struct Reading { temp: Celsius, battery: Volt }

#state_machine Door {                            // a macro
    Closed --open--> Open
    Open --close--> Closed
}
```

Libraries can add operators, literals, derives and `#macros`, and replace runtime services such as the clock or network stack, but the result is always checked as ordinary Aether. See [Operators, literals and derives](extending/operators-literals-derives.md), [Macros](extending/macros.md) and [Layers and runtimes](extending/runtimes.md).

## The compiler tells you what it proved

```sh
$ aether build
Built target/host/debug/obc
$ aether report schedule
$ aether report memory
```

`aether build` stops with an error if a check fails. The reports show the numbers behind the checks, and which of them are assumptions. See [Compiler reports](targets/reports.md).
