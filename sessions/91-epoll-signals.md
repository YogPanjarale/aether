# Sitting 91: `epoll`, Ctrl-C, and an example

M3's OS row, sitting 3 of 3 (the split is in `sessions/89-os-platform.md`).

**Goal:**
- The Linux loop waits in `epoll`, ready for sockets and files.
- Ctrl-C ends a native program cleanly.
- An example shows a native program with an async task.

**Done when:** a test stops a Linux build with SIGINT and checks its last line and exit code, and the example runs on the simulator and on Linux.

## Done

- **Waiting in `epoll`** (`runtime/aether_rt/src/os.rs`, `Waiter`):
  - The loop waits in `epoll_wait` on two descriptors:
    - a `timerfd`, set to the next release with nanosecond precision;
    - a `signalfd` for SIGINT and SIGTERM, which are blocked so they arrive there.
  - The calls are declared in the runtime, which still has no dependencies (x86-64, glibc).
  - If Linux refuses any of the set-up, the loop sleeps as before.
- **Signals** (SPEC E.10): SIGINT and SIGTERM end the program between steps. It prints `[t] stopped by SIGINT` (or `SIGTERM`) and exits with 130 or 143. Checked by hand with both signals, and SIGINT in a test.
- **The example, `examples/native/batcher`:**
  - A periodic task samples a made-up reading every 10 ms.
  - An async task collects the readings in batches of 10, in a `List` from the file's default heap (`@default_alloc`), and writes each batch's summary into a `Text`.
  - It prints the same batches on the simulator and on Linux.
- **Tests:**
  - **New build test:** `the_batcher_runs_and_stops_on_sigint`.
    - It runs the example on the simulator and checks the first two batches.
    - It then builds it for Linux, sends SIGINT after 250 ms, and checks the same batches, the `stopped by SIGINT` line and exit code 130.
  - **Totals:** 423 tests pass. fmt and clippy are clean for the host, wasm32, the RP2040 and `os`.
- **Docs:** SPEC E.10, `CLAUDE.md`'s layout row for `examples/native/`, and the `PLAN.md` check-in.

## Decided

- **Signals wait for the step to end.** The runtime's state isn't safe to touch from a signal handler, and an activation is bounded by its deadline. SIGQUIT and SIGKILL still end a stuck program.
- **The exit codes** follow the shell's convention (128 plus the signal's number), so scripts can tell an interrupted run from a fault (1).
- **Nothing is cleaned up yet** besides the final line: the operating system frees memory at exit. Files and sockets, from the next rows, will need closing or flushing; this is where that goes.

## Not done

- **No API for other descriptors** in the `epoll` instance: the TCP row adds the first ones (2 sittings, from sitting 92).
- **Timing in the test:** the test sends SIGINT after 250 ms and expects two batches (at about 90 and 190 ms). A heavily loaded machine could delay the second.
