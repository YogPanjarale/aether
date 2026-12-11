# Sitting 89: native programs on Linux

M3's OS row: "OS platform layer on Linux; async executor on `epoll`", 3 sittings (89–91). Until now, native programs ran only on the simulator.

## The row, split

| Sitting | Work |
| --- | --- |
| 89 | **The OS runtime:** `aether build` links a native program into a Linux executable that runs its tasks on the real clock: one thread, an event loop, deadlines checked. The event loop is shared with the browser runtime, which already ran tasks without preemption on a real clock. |
| 90 | **Async tasks on `native`:** lift `E0190`. The loop waits in `epoll_wait` instead of `sleep`, with timers for `sleep(d).await` and wake-ups for channel messages. Async tasks don't promise deadlines, so they may allocate (`E0405`). |
| 91 | **Loose ends and an example:** file descriptors in the loop, ready for the TCP row; Ctrl-C ending a program cleanly (through `signalfd`); and a native example that runs on Linux. |

## Sitting 89

**Goal:** `aether build` turns `examples/native/tally` into a program that runs on Linux, and prints what the simulator prints, at real times.

**Done when:** a test builds native programs for Linux and runs them: their output, a `TimingFault` at a deadline, priorities, and a bad command line.

## Done

- **The OS runtime** (SPEC E.10): `aether_rt` with a new `os` feature, built by `cargo build-os`.
  - **Where it's built:** for `x86_64-unknown-linux-gnu` explicitly, so it lands in its own directory and doesn't replace the simulator's library. `AETHER_RT_OS_LIB` overrides where the compiler looks.
  - **The program:** `program [--for <duration>]`. It sleeps between releases; the example uses about 1% of a core.
- **One event loop for pages and Linux** (`runtime/aether_rt/src/events.rs`), moved out of `browser.rs`:
  - The browser keeps only what's about pages: JavaScript's clock and output, signals, calls from JavaScript.
  - The parts only an operating system needs are compiled in only for `os`: priorities, and deadlines raising `TimingFault` at a loop iteration or as an activation ends.
  - The page's size after gzip is unchanged (19.9 KiB); before gzip the runtime is 0.1 KiB bigger. `examples/web/demo.expected` is re-recorded.
- **The compiler:**
  - AIR modules record `native`, and `Target::Host` is used for native programs: it links with the OS runtime.
  - `aether sim` still runs native programs on the simulator, and so does the new `aether build --sim`.
  - The UI test runner builds `run-pass` tests with `--sim`, so recorded outputs stay deterministic.
  - The help text covers both.
- **Tests:**
  - **New build test:** `native_programs_run_on_linux` builds `examples/native/tally` and `compiler/aether/tests/late.ae` for Linux and runs them. It checks the tally's messages (times vary), that the higher-priority task runs first, `TimingFault` at a 2 ms deadline, and exit code 2 for a bad `--for`.
  - **New helper:** `aether_tests::build_os_runtime` builds the runtime for it.
  - **Totals:** 419 tests pass. fmt and clippy are clean for the host, wasm32, the RP2040 and the new `os` build.
- **Docs:** SPEC E.1, E.10 and the `aether build` row; DEVELOPING.md (the `os` runtime, `cargo build-os`).

## Decided

- **One thread, no preemption, for now.** The runtime's state assumes one task runs at a time, and the browser's loop already did this on a real clock.
  - Threads that preempt would need the runtime's shared state locked, or made per thread. The scoped-threads row is the place for that.
  - The schedule report stays advisory on `native`, as SPEC E.1 already said.
- **`TimingFault` on a real clock.** It's checked at loop iterations and as an activation ends, so a long call with no loop isn't stopped midway. That's the same as the simulator.
- **x86-64 Linux only.** The runtime's target is named explicitly. Other machines and operating systems are deferred until after M3, as `PLAN.md` says.

## Not done

- **Async tasks on `native`** (sitting 90).
- **Ctrl-C** kills the program without running any cleanup; sitting 91 adds a clean exit.
- **The schedule report** doesn't say yet that a native program runs without preemption on Linux; it only calls the analysis advisory.
