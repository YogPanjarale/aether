# Sitting 90: async tasks in native programs

M3's OS row, sitting 2 of 3 (the split is in `sessions/89-os-platform.md`).

## Done

- **Async tasks in native programs** (SPEC E.11):
  - `E0190` is gone for `native`; it stays for `realtime`.
  - **Scheduling:** async tasks rank 0, below every real-time task, and have no deadline. `priority`, `deadline` and `@wcet` on one are `E0406`, and `aether explain E0406` covers it.
  - **Rules:** a loop in a native async task must `.await` (`E0504`, "never gives way"). Unbounded blocking is still `E0402`, with a note for async tasks. `E0405` doesn't apply, so async tasks may allocate.
- **The simulator runs async tasks** (`runtime/aether_rt/src/sched.rs`). Each has its own thread, as other tasks do, and each turn is one poll. A task is polled again when its channel holds a message or its time comes; a fault restarts its body. Real-time tasks preempt it at loop iterations.
- **On Linux,** the shared event loop already polled async tasks, so the same program prints the same lines in the simulator and on Linux, at real times.
- **Parser fix:** an attribute before `async task` was refused as "attributes in a system can only go on tasks".
- **Tests:**
  - **New UI tests:** `tests/ui/native/async` (run: channel waits, `sleep`, allocation, a fault and restart), `async-mistakes` and `async-loop`.
  - **Removed:** `tests/ui/native/profile.ae`, which expected `E0190`.
  - **Updated:** two outputs (async rank 0 in the AIR dump, and the `realtime` note).
  - **New build test:** `native_async_tasks_run_on_linux_as_on_the_simulator` builds `tests/ui/native/async.ae` for Linux and checks it prints the lines the simulator's recorded output has, times aside.
  - **Totals:** 422 tests pass. fmt and clippy are clean for the host, wasm32, the RP2040 and `os`.

## Decided

- **Waiting in `epoll`** moves to sitting 91. With no file descriptors yet, it would only replace `sleep`. It arrives with the first file descriptor: `signalfd`, for Ctrl-C.

## Not done

- **Sitting 91:** `epoll` with `signalfd` for Ctrl-C, file descriptors in the loop, and an example.
- **`priority background` written out:** it's still `E0190`; async tasks are in the background without it.
- **The schedule report** doesn't list async tasks, or say they run in the background.
- **Timing margins:** the Linux test's last line is 10 ms before its 120 ms run ends; a heavily loaded machine could push it out.
