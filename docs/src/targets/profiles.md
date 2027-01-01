# Targets and profiles

Aether is a general-purpose systems language with three primary target families:

- **Embedded**: microcontrollers and small SoCs, with or without an RTOS, where deadlines, memory and power are fixed.
- **Browser**: WebAssembly in a web page, for dashboards, tools, editors and games.
- **Native**: Linux, macOS and Windows on servers, desktops and onboard computers, for databases, message brokers, game engines and ground systems.

Every language feature is designed for all three, and anything a family cannot support is kept out of it by the compiler rather than by convention. What changes between them is what the program may assume about its machine: a microcontroller has a fixed amount of memory and deadlines to meet; a server has many cores, a large heap and a disk.

An **execution profile** selects the runtime services a program can use and the rules the compiler enforces. You choose it in `aether.toml` or with `@profile(...)` on the system.

| Profile | Family | Status | Typical target |
| --- | --- | --- | --- |
| `bare-metal` | Embedded | Planned | Small MCU, no OS |
| `realtime` | Embedded | Built for the simulator and the RP2040, without an RTOS | MCU or SoC |
| `wasm-browser` | Browser | Built | A web page |
| `native` | Native | Built for Linux x86-64; Windows without sockets; macOS planned | Servers, desktops and onboard computers |
| `wasm-wasi` | — | Planned | WebAssembly runtimes outside the browser |

:::planned Partly available
The table and sections below describe the whole design. In today's compiler, `realtime` runs on Aether's own scheduler and has no async tasks, interrupt handlers, network, files or heaps. `native` runs its tasks one at a time without preemption or `SCHED_FIFO`, with `epoll` for sockets, and has no `unsafe`, SIMD or C libraries. No profile has `gpu` or `os`, and `aether check --all-profiles` doesn't exist. `SPEC.md` has the details: section 8.2 and Appendices B, D and E.
:::

## What each profile provides

| | `bare-metal` | `realtime` | `wasm-browser` | `native` |
| --- | --- | --- | --- | --- |
| Scheduler | Aether's static scheduler | Fixed-priority preemptive (RTOS) | The browser's event loop | OS threads; work-stealing or thread-per-core executors |
| Real-time tasks | Yes | Yes | No | Yes, advisory timing |
| Async tasks | Yes, one cooperative executor | Yes | Yes | Yes, across all cores |
| Dynamic tasks (`TaskGroup`) | No | Bounded | Yes | Yes |
| [Threads and parallelism](../performance/parallelism.md) | No | Planned (SMP RTOSes) | Planned (Web Workers) | Yes |
| Interrupt handlers | Yes | Yes | No | No |
| `hw` | Yes | Yes | No | Through `/dev` and UIO on Linux |
| [Heaps and growable collections](../performance/allocators.md) | No | Bounded-time heaps only | Yes | Yes |
| `net` | Only with a [declared stack](../extending/runtimes.md#example-a-radio-as-a-network-interface) | Embedded TCP/IP stack | `fetch` and WebSocket | Sockets on `io_uring`, `kqueue` or IOCP |
| [Files and storage I/O](../performance/io.md) | No | Flash and block devices | Browser storage | Yes, including direct and durable I/O |
| `gpu` (WebGPU) | No | No | Yes | Yes |
| `web` (DOM, events) | No | No | Yes | No |
| `os` (processes, environment) | No | No | No | Yes |
| `block` effect | Yes | Yes | Forbidden | Yes |
| Schedule analysis | Full | Full | Not applicable | Advisory |
| Size budget | `flash`, `ram` | `flash`, `ram` | `memory`, `download` | Optional |

## One portable core

Code that uses no hardware, no `block`, no interrupts and no real-time tasks compiles for every profile. In practice that is a large and valuable part of a project: data types, [schemas](../contracts/schemas.md), [packets](../hardware/packets.md), codecs, unit conversions, protocol definitions, control laws, physics and game logic. Put it in a library package and the firmware, the server and the web client build from the same source.

```text
                          portable core
        types · schemas · packets · codecs · algorithms · game logic
             ┌────────────────────┼────────────────────┐
      embedded                 browser                 native
  bare-metal ⊂ realtime      wasm-browser         servers, desktops,
          └─────────── ⊂ native (host) ──────────┘  simulation, tests
```

`aether check --all-profiles` builds a library against every profile and reports which ones it supports, so a package can promise to stay portable.

## Profiles nest

A program written for `bare-metal` is valid for `realtime`, and one written for `realtime` is valid on `native`. Each step outward adds services and loosens no rule that would make existing code unsafe. That is what lets you run flight code in the simulator on your laptop and then build it for a microcontroller by changing only the parts that name the board.

`wasm-browser` sits beside this chain rather than in it. The compiler tells you exactly what stands in the way when code crosses between profiles:

```diag
error[E0110]: module `boards.SimSat` is not available in profile `wasm-browser`
 --> src/main.ae:1:8
  |
1 | import boards.SimSat
  |        ^^^^^^^^^^^^^ requires profile `realtime`
  |
note: a web page has no hardware
help: share the portable code (types, packets, unit conversions) in a module both programs import
```

## `bare-metal`

The whole program is the system. Aether's runtime provides a static scheduler, built from the system declaration at compile time, plus channels, pools, supervision and the async executor, and only the pieces the program uses are linked. There is no RTOS and no dynamic task creation. This is the smallest footprint and the easiest to analyse.

## `realtime`

Tasks map onto threads of a real-time operating system. Bindings for FreeRTOS and Zephyr are planned; today Aether's own scheduler runs the tasks on the RP2040. With an RTOS, it provides preemption, timers and drivers; Aether still owns the task set, priorities, channels and pools, and generates the RTOS configuration from the system.

```toml
[target]
profile = "realtime"
rtos = "zephyr"
```

## `wasm-browser`

Async tasks run on the browser's event loop, the page's main thread never waits, and the download size is a budget the build enforces. See [WebAssembly and the browser](../networking/webassembly.md).

## `native`

The native profile is for programs that own a whole computer, or a large share of one: databases, message brokers, game engines, servers, desktop tools and the simulator itself. It adds what those programs need:

- **Heaps and growable collections**, still with allocation visible as an effect ([Allocators](../performance/allocators.md)).
- **Threads, parallel iteration, atomics and lock-free structures**, with data races ruled out by ownership ([Threads and parallelism](../performance/parallelism.md)).
- **Async I/O at scale**, on `io_uring` on Linux, `kqueue` on macOS and IOCP on Windows, with work-stealing or thread-per-core executors ([Storage and high-performance I/O](../performance/io.md)).
- **`unsafe`, SIMD and layout control** for the code that has to be as fast as the hardware allows ([Unsafe code, SIMD and layout](../performance/low-level.md)).

`native` is also where Aether meets existing software: the `os` module provides processes and the environment, and `extern "C"` declarations call C libraries.

Real-time tasks are allowed on `native`, which is useful for audio callbacks, control loops on a Linux onboard computer and frame loops in games. On Linux the runtime gives them `SCHED_FIFO` priorities and locked memory.

:::warning Timing on general-purpose operating systems
Even with `PREEMPT_RT`, a Linux system's worst-case latency depends on the kernel configuration, drivers and other processes, and macOS and Windows make no real-time promises at all. Aether reports the schedule as advisory on `native` and never as proven. Use the analysis to find problems; don't present it as a guarantee.
:::

:::planned `wasm-wasi`
A profile for WebAssembly runtimes outside the browser, for edge and plugin hosts, is designed but scheduled after the primary targets are complete.
:::
