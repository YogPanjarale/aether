# Sitting 38: execution time and preemption

First sitting of the runtime row (planned 40–44, now 38–42). Its done-when: "The demo runs for 10 simulated seconds and emits telemetry frames".

Sitting 33 already wrote a first runtime: the scheduler on simulated time, channels with their overflow policies, pools, fault restarts, log lines, and CCSDS counters and CRC. What's left of the row:

| Sitting | Work |
| --- | --- |
| 38 | Activations take simulated time; tasks of higher priority preempt |
| 39 | Deadlines and `TimingFault`; measured execution times (the host-simulator estimate SPEC 10.2 uses for tasks without `@wcet`) |
| 40 | The simulated UART link: the 1 KiB TX buffer drains at the baud rate, and `Busy` when it's full. A ground side that decodes CCSDS packets and prints telemetry frames |
| 41 | Sensor models, and sim scripts (`--script`) with `expect` |
| 42 | `aether sim`, its summary line, the demo running 10 s and emitting telemetry frames, docs |

**Goal:** an activation takes simulated time, the same in debug and release builds, and a task of higher priority that is released meanwhile runs first.

## Done

- **A cost model, not a measurement.** Each AIR block adds its statement count plus one (its terminator) to a global cycle count, `aether_rt_cycles`, when it starts. The simulated processor runs one cycle per 10 ns (100 MHz). Counting AIR, not machine code, gives the same time in debug and release builds, which `run-pass` checks. The figures aren't any real processor's; they give tasks a plausible length so that ordering and preemption can be tested.
- **Runtime operations charge their declared time:** `Adc.read` takes 50 us, its bound in appendix B. The rest take no time for now.
- **Preemption points.** AIR lowering puts a call to a new built-in, `tick`, at the start of each loop iteration. It has an unwind edge, because sitting 39 will make it raise `TimingFault`. Its LLVM call returns a status like a raise; for now the runtime always returns 0. `send`, `try_send` and `Adc.read` are preemption points too, so a message can release a task of higher priority straight away.
- **The scheduler on threads** (`runtime/aether_rt/src/sched.rs`). Each task runs on its own host thread, but a baton (a mutex and a condition variable) lets only one run at a time, so the simulation is deterministic. At a preemption point the running task checks whether a task of higher priority is released by now, or the time is up; if so it hands the baton back, and the scheduler resumes it later. So a preemption lands at the first preemption point after the release, not at the release itself.
- **Log lines and `clock.now()`** give the simulated time as it is during the activation. Every `run-pass` output changed for this and was reviewed: times moved by nanoseconds to microseconds, and in `channels` the consumer now runs as soon as the producer's `send` releases it.
- **`tests/ui/run/preemption.ae`:** a 3.3 ms loop in a 10 ms task, preempted each millisecond by a task of higher priority.
- **A type-checker bug, found writing that test:** `i as Int64` with `i` from `0..30000` was rejected (`E0205`, "`{integer}` can't be converted"). `as` doesn't constrain its operand, so an open literal type now takes its default (`Int`) first, as SPEC 5.1 says. `tests/ui/types/casts-default.ae` covers it.
- The JIT tests in `aether_llvm` stand in for `aether_rt_tick` and `aether_rt_cycles`.

**Decided:**

- One cycle per AIR statement and terminator, 10 ns each. This is provisional and in SPEC 11.1.
- Threads with a baton, rather than switching stacks by hand: the runtime's `sim` platform has `std`, and threads keep compiled code unchanged. The embedded platform will need its own context switch.

**Left:**

- A task with no loop, `send` or ADC read can't be preempted until its activation ends.
- **Sitting 39:** deadlines, `TimingFault`, and measured execution times.
- **Still open from before:** `Duration` overflow from `d * 2` saturates, and the AIR validator doesn't check built-in argument types.
