# Sitting 34: linking and `run-pass` tests

Sixth sitting of the LLVM row. Done in the same session as 32 and 33.

**Goal:** `aether build` produces a program that runs, and the UI runner runs it.

**Done when:**

- **`aether build`** links an executable with the runtime.
- **`//@ run-pass` tests** build, run and compare output.
- **The demo** builds and runs.

## Done

**Built:**

- **Linking** (`aether_llvm/src/link.rs`):
  - `cc -fuse-ld=lld <program>.o libaether_rt.a -lpthread -ldl -lm -lc`. The simulator runtime uses `std`, so `cc` provides libc and start-up files; `-lm` also covers `roundf` and friends.
  - The runtime is found through `AETHER_RT_LIB`, or next to the `aether` binary where `cargo build` leaves it. If it is missing, the error says how to build it.
- **The backend interface:** `Request` gained `link`, and `Output` gained `executable`.
- **`aether build`:**
  - writes `<dir>/<name>.o` and links `<dir>/<name>`;
  - `--no-link` stops at the object file;
  - a program without a `system` has nothing to run, so linking it is an error naming `--no-link`.
- **`run-pass` in the UI runner:**
  - `aether build` into a temporary directory must succeed without output;
  - the program runs with `--for` (`//@ run-for`, default `1s`);
  - its exit code must match `//@ run-exit` (default 0), and stdout and stderr are compared with the expected files.
  - The runner builds the runtime first with a nested `cargo build -p aether_rt` into a separate target directory (`ui-runtime`), because `cargo test` holds the lock on the main one.
- **`run-pass` tests** in `tests/ui/run/`:
  - `hello`: one task, one log line.
  - `log_values`: every printable kind, quantities with units, `{x:?}` of structs, enums, options, tuples, arrays and strings, and `{{ }}`.
  - `channels`: a sporadic task released at the instant of each send; `reject` returning `Full(x)`; `drop_oldest` overwriting; `drain` and `try_recv`.
  - `pools`: taking until the pool is empty, and slots coming back when `Owned` values are dropped after a trip through a channel.
  - `faults`: `restart` makes the state again, `ignore` keeps it, and `fault_log.count()` counts both; a user fault and an arithmetic one.
  - `fault_stops`: an arithmetic fault without a handler stops the program with exit code 1.
  - `encode`: header, fields, CRC, the sequence count rising only on success, both errors, a telecommand header, and an exact rounding tie (2.5 → 2).
  - `board`: the ADC, the UART and an output pin, through the simulator's stand-ins.
- **The demo:** `the_demo_builds_and_runs` (`compiler/aether/tests/build.rs`) builds and links it, then runs it for 5 simulated seconds. It must exit 0 and print nothing.
  - On the simulated board the battery reads about 3.95 V, the temperature about 22 °C, and the UART takes every frame. So no fault is raised and no downlink fails.
  - Release builds of the demo and the `run-pass` programs give the same output as debug builds; this was checked by hand, not by a test.

**Found:** the simulator's first ADC levels (about 1.2 V on every channel) put the demo's battery at 2.4 V, so `health_check` raised `LowBattery` every 100 ms. That was the stand-in's fault, not the compiler's. The levels are now per channel, documented in `board.rs` and SPEC 11.1.

**Left:**

- **The demo prints nothing,** because it only logs when a downlink fails. "Emits telemetry frames" (the runtime row's done-when) needs the simulated link and a way to show frames: `aether sim` traces, sitting 38 onwards.
- **Stack sizes** into `aether report memory` (sitting 35).
- **End-to-end tests and loose ends,** and deleting `spikes/llvm_hello` (36–37).
