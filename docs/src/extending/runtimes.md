# Layers and runtimes

The previous chapters were about flexibility at the level of syntax. This one is about flexibility underneath: which parts of the standard library a program depends on, and how to replace the services the runtime provides, such as the clock, the log output or the network stack, without forking the compiler.

:::planned Not in the compiler yet
Today's compiler has three profiles (`realtime`, `native` and `wasm_browser`), each with a fixed runtime. `@runtime(...)`, the service traits, `network` items, `aether check --all-profiles` and the `bare-metal` and `wasm-wasi` profiles aren't built. The library is a small set of modules: the boards, `web.dom`, `net.ws`, `net.tcp`, `net.ws_server` and `io.fs`.
:::

## The library in layers

Aether's standard library is split into layers. A program depends only on the layers it imports, and each layer is available only in the profiles that can support it.

| Layer | Contains | Available in |
| --- | --- | --- |
| `core` | Types, traits, units, fixed-capacity collections, codecs, `comptime` | Every profile |
| `rt` | Systems, tasks, channels, topics, pools, the executor, supervision | Every profile |
| `hw` | Devices, boards, interrupts | `bare-metal`, `realtime`; `native` through UIO |
| `net` | Sockets, TLS, HTTP, WebSockets, MQTT | Any profile with a network stack |
| `os` | Files, processes, environment | `native`, `wasm-wasi` |
| `web` | DOM, events, `#html`, browser storage | `wasm-browser` |

Libraries should depend on as little as possible. A package that only uses `core` can be used by flight software, a Linux service and a web page alike, which is how the [`fleet` package](../example/ground-dashboard.md#the-project) is shared. `aether check --all-profiles` builds a library against every profile and tells you which ones it supports.

## Runtime services are traits

The runtime needs a few things from the platform: a clock, somewhere to write logs, a source of randomness, a network stack. Each is a trait with a default implementation per profile:

| Service | Trait | `bare-metal` / `realtime` | `native` | `wasm-browser` |
| --- | --- | --- | --- | --- |
| Monotonic clock | `rt.Clock` | Hardware timer or RTOS tick | `CLOCK_MONOTONIC` | `performance.now()` |
| Log output | `log.Sink` | First UART on the board | `stderr` | `console` |
| Randomness | `rt.Entropy` | Hardware RNG, if the board has one | `getrandom` | `crypto.getRandomValues` |
| Network stack | `net.Stack` | Embedded TCP/IP stack | Kernel sockets | `fetch` and `WebSocket` |
| TLS | `net.tls.Provider` | Embedded TLS library | OS library | The browser |
| Persistent storage | `rt.Store` | A flash region from the board | Files | `localStorage` |

A system replaces any of them with `@runtime(...)`:

```aether
@profile(realtime)
@runtime(log = CanLog.new(board.can1, id: 0x7F0), clock = board.rtc)
system Rover { ... }
```

### Writing a replacement

Here is a log sink that sends log records over a CAN bus, for a robot whose only debug connection is the vehicle bus:

```aether src/can_log.ae
pub struct CanLog { bus: Can, id: CanId }

extend CanLog {
    pub fn new(bus: Can, id: UInt16) -> CanLog { CanLog { bus, id: CanId.standard(id) } }
}

impl log.Sink for CanLog {
    const MAX_RECORD: Size = 64

    fn write(&var self, record: &log.Record) uses hw, block(400 us) {
        for chunk in record.bytes().chunks(8) {
            self.bus.transmit(self.id, chunk, timeout: 50 us).ok()
        }
    }
}
```

The trait is where the guarantees live. `log.Sink.write` is declared with an upper bound of `uses hw, io, block(1 ms)`, because real-time tasks call `log`. An implementation may do less, never more. A sink that could wait without a bound is rejected at the `@runtime` line, before it can break the schedule analysis of every task that logs:

```diag
error[E0404]: `FileLog` cannot be used as `log.Sink`
  --> src/main.ae:2:22
   |
 2 | @runtime(log = FileLog.open("obc.log"))
   |                ^^^^^^^^^^^^^^^^^^^^^^^^ `FileLog.write` uses `block`, which is unbounded
   |
note: `log.Sink.write` allows at most `uses hw, io, block(1 ms)` because real-time tasks call `log`
help: buffer records in a channel and write the file from an async task
```

The `@wcet` and stack bounds of a replacement count like any other code, so the [reports](../targets/reports.md) stay complete.

### Example: a radio as a network interface

The network stack takes its link layer from the `net.Interface` trait. Implement it for a radio, and the whole `net` layer, MQTT included, runs over the radio:

```aether
impl net.Interface for Radio {
    const MTU: Size = 223                     // e.g. one Reed–Solomon codeblock of payload
    fn transmit(&var self, frame: &[UInt8]) -> Result<(), net.LinkError> uses hw, block(2 ms) { ... }
    fn receive(&var self, into: &var [UInt8]) -> Option<Size> uses hw { ... }
}

system Obc {
    network space_link: net.Stack<sockets = 2, buffers = 8 KiB>
        over board.radio as net.Ipv4(address: ip"192.168.50.7/24")
    ...
}
```

This is also how `bare-metal` programs get networking: there is no default stack in that profile, but nothing stops you declaring one over an interface you provide.

## What cannot be replaced

The analyses are not services. Ownership, borrowing, effect checking, budgets, the schedule analysis and the reports are part of the compiler, and no attribute, macro or runtime replacement switches them off. The trait bounds above are what make that possible: a replacement must declare its effects, stack and timing like everything else, so the compiler can still reason about the whole program.

:::design Flexible core, fixed guarantees
Many embedded languages and frameworks are flexible by being permissive: swap the allocator, the scheduler or the I/O layer, and the safety story is now yours to maintain. Aether makes the replaceable parts traits with declared effects and bounds. You get to choose the clock, the network stack or the log output; the compiler keeps checking that your choice fits the rest of the system.
:::

:::planned Custom profiles
A profile is itself a set of layers, rules and default services. In a later release, profiles become packages, so that support for a new RTOS (RTEMS and NuttX are common in space) or a new kind of host can be published without changing the compiler:

```toml
[target]
profile = { package = "rtems-profile", version = "0.1" }
```
:::
