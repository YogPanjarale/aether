# Aether implementation plan

A plan in **sittings**: focused blocks of 3–4 hours, working with Claude Code, that each end with all tests passing and a commit. Three milestones in priority order; each ends in a demo, so work can stop after any of them.

| Milestone | Demo at the end | Sittings | Running total |
| --- | --- | --- | --- |
| **M1 Satellite demo** | The satellite program runs in the simulator; four broken programs are rejected; memory and schedule reports | 57 (1–57, done; planned ~58) | 57 |
| **M2 Browser** | Live satellite telemetry decoded and shown on a page compiled from Aether to WebAssembly | 25 (58–82, done) | 82 |
| **M3 Native** | A ground-station server in Aether: simulated satellite → ground station → browser dashboard | 21 (83–103, done; planned ~31) | 103 |

Fast track (see "Cuts if behind"): about 44 + 21 + 27 = **~92 sittings**.

## Architecture decisions

| Decision | Choice |
| --- | --- |
| Compiler language | Rust |
| Pipeline | Source → AST → typed AST → **AIR** → backend interface → **LLVM** → object files → **lld** |
| Backend | LLVM directly through `inkwell`, behind a small backend interface (as rustc does with `rustc_codegen_ssa`), so a Cranelift debug backend can be added later. No C backend. |
| Targets from one backend | `SimSat` host simulator (M1), `wasm32` (M2), the host OS (M3) |
| Runtime | Rust `no_std`, in two layers: a portable core (scheduler, channels, pools, faults) and a platform layer (simulator, browser, OS) |
| Profiles | `@profile` exists from sitting 2; real-time, browser and native rules are checked per profile |
| Ownership checking | Lexical, on the typed AST, for M1. Moves to AIR when flow-sensitive borrows arrive (the step Rust took in 2018 with non-lexical lifetimes) |
| Stack sizes | LLVM's stack-size section, fed back into the memory report |
| Releases (after M3) | LLVM and lld linked into the `aether` binary, so users never install LLVM |

## M1: Satellite demo (sittings 1–58)

| Sittings | Work | Done when |
| --- | --- | --- |
| 1 | Repo, Rust workspace, test runner for `.ae` files; **LLVM spike**: pin a version, build `inkwell`, emit and link a "hello" object | `aether --version` runs; the spike links a binary |
| 2–3 | Core spec (`SPEC.md`) with profiles, the four rejections and two reports; error-message rendering | Spec agreed; a sample error matches its expected-output test |
| 4–9 | Lexer with unit literals; parser for expressions, functions, structs, enums, match, bounded loops, systems, tasks, channels, `device`, `board`, `packet`; error recovery | The demo parses |
| 10 | **Editor support**: a VS Code extension with a TextMate grammar (colours for keywords, types, quantity literals and units, attributes, strings, comments), highlighting for `aether` code blocks in Markdown, the `.ae` file icon (Ori's visor), and comment and bracket settings. The guide's website highlights code with the same grammar | The demo and `SPEC.md` are coloured correctly in VS Code; the guide is built with the shared grammar |
| 11 | Name resolution; finish parser error recovery | The demo parses and resolves; 20+ syntax-error tests pass |
| 12–19 | **Inline errors in VS Code** (half a sitting: `aether check` on save, squiggles and the Problems panel), then types: inference, structs and enums, **units**, range types with runtime checks, built-in `Vec`/`Channel`/`Option`/`Result`, `?` and faults, systems and tasks | Errors show in the editor; the demo type-checks; the units rejection fires |
| 20–27 | Moves and lexical borrows, peripheral `owns`, effects and `uses`, real-time rules, memory budgets, schedule analysis, `report memory` and `report schedule` | All four rejections fire; both reports print |
| 28–30 | AIR design and lowering; backend interface | AIR dump of the demo is correct |
| 31–39 | LLVM backend: functions, data types, control flow, overflow traps and range checks, runtime calls for tasks and channels, linking with lld, stack sizes into the report, end-to-end tests | Compiled programs run with expected output |
| 40–44 | Runtime: scheduler on simulated time, channels with overflow policies, pools, fault restarts, `SimSat` board, CCSDS packets | The demo runs for 10 simulated seconds and emits telemetry frames |
| 45–49 | Demo program, polished rejections, `aether sim` traces, README and quickstart, demo script | A repeatable 5-minute demo |
| 50–58 | Buffer | |
| 51–57 (added) | **A real board**, the Vicharak Shrike-Lite (RP2040): LLVM's ARM target, a bare-metal runtime, flashing over USB; preemption and deadlines on the chip's timer; the ADC, and log lines and packets over USB serial; the ground side reading it from the PC; measured times in the reports | The demo runs on the board, and its packets decode on the PC |

The board row uses the 6 buffer sittings left after sitting 50, plus one more, so M1 ends at sitting 57 instead of 56:

| Sitting | Work |
| --- | --- |
| 51 | `thumbv6m` output, start-up code, linker script, UF2 files, `aether flash`; `boards.ShrikeLite` with its pins |
| 52–53 | Preemption by priority on the timer, a stack per task, deadlines and `TimingFault` |
| 54 | The ADC, and log lines and packets over USB serial |
| 55 | The ground side reads the board's serial port from WSL, through a PowerShell bridge |
| 56 | Measured execution times from the board in `report schedule`; the runtime's frames in stack sizes |
| 57 | The demo on the board; DEMO and docs |

The four rejections: two tasks owning one peripheral; an unbounded loop or blocking call in a real-time task; adding Celsius to Volts; a task set that misses its deadlines.

## M2: Browser (~25 sittings, 58–82)

M1 ended at sitting 57, so M2's sittings are numbered from 58.

| Sittings | Work |
| --- | --- |
| 58–59 (2) | `wasm-browser` profile rules (no blocking calls); LLVM `wasm32` output linked with `wasm-ld`; runtime built for `wasm32-unknown-unknown` |
| 60–64 (5) | Async tasks: state-machine lowering in AIR; executor on the browser event loop |
| 65–68 (4) | `extern "js"`, `@export(js)`, generated JavaScript glue |
| 69–70 (2) | Minimal DOM layer: create elements, set text, handle events |
| 71–72 (2) | WebSocket client |
| 73–75 (3) | Dashboard: a WebSocket bridge from the simulator; the page decodes telemetry with the same `packet` definition as the satellite |
| 76 (1) | Download-size report |
| 77–82 (6) | Buffer |

**Done when** the dashboard shows live housekeeping from the simulated satellite and the build reports the page's download size.

## M3: Native (~31 sittings, re-estimated at the end of M2)

| Sittings | Work |
| --- | --- |
| 6 | `native` profile: declared heaps, the `alloc` effect, growable `List`, `HashMap`, `Text` |
| 3 | OS platform layer on Linux; async executor on `epoll` |
| 2 | TCP sockets and a server-side WebSocket (was 3: the simulator's bridge already has the handshake, SHA-1 and base64) |
| 3 | Files and `Durable` tokens |
| 1 | Parallel threads with `Send` and `Share` checks: `par for` and `par { }` (was 5: done in one sitting; the guide's `thread.scope` needs closures, which come after M3) |
| 2 | Debug information, so native programs work in gdb, lldb and Visual Studio (was 2, then 3: types, locals and async frames all need describing; done in 2) |
| 4 | Ground-station demo: receive telemetry, store it durably, serve it to the M2 dashboard (was 5: `decode`, the dashboard and the bridge exist) |
| 10 | Buffer (was 5; 4 more from the threads row, 1 from debug information) |

**Done when** the three-part demo runs from Aether source that shares one `packet` definition.

## After M3

Chosen by the owner after M3, one row at a time from "Deferred until after M3".

| Sittings | Work |
| --- | --- |
| 2 | A JIT for development: `aether sim --jit` (104), then the UI tests' runs and `report schedule`'s timing runs through it (105). Done. A REPL is a later row of its own |
| 9 | Language features, split in `sessions/106-generics.md`: generic functions (2 of 3 planned: 106–107), generic structs and enums (2: 108–109), constant parameters (1: 110), traits and bounds (4: 111–114). Done in 9 sittings, as planned. The owner trimmed the row after 109: function types and closures (3), iterator adapters (1), and `thread.scope` and `spawn` are under "Deferred until after M3" |
| ~9 | The 0.0.x update, chosen by the owner after 0.0.1 went to review: the TODO list in `README.md`. Function types and closures (2: 115–116, including the analyses and the board), iterators (1: 117), `thread.scope` and `spawn` (1 of 2 planned: 118), default method bodies (119), `Default` (120), trait objects (3: borrowed in 121, boxed in 122, slots in 124), and generic traits (1: 123). Started in sitting 115; done in 124, in 10 sittings; the second `thread.scope` sitting wasn't needed |

## Cuts if behind

Use these only if the check-in at sitting 11 shows M1 behind pace:

- Range types deferred (units stay).
- Borrow checking limited to moves and `owns`.
- No fault restarts in the simulator; a fault stops it.
- `packet` without CCSDS encoding.
- Smaller buffers.

AIR stays in every case: every target depends on it.

## Deferred until after M3

- A real microcontroller board (Cortex-M through LLVM's ARM target): about 6–8 sittings. Do it first if real hardware matters for the competition.
- A Cranelift backend for fast debug builds.
- A JIT for development: `aether sim --jit`, running programs in LLVM's JIT (which the backend's tests already use) without writing and linking files, and later a REPL for learning the language. About 2–3 sittings, mostly for loading the runtime into the JIT. Only for development: programs keep being compiled ahead of time, since compiling while running would make timing unpredictable and doesn't fit a board or a page's download budget. **Started in sitting 104** (see "After M3").
- The rest of traits, left out of the language-features row (see `sessions/114-assoc-types.md`): `Default` and `T.default()` (done in 120), generic traits (`trait S<T>`, done in 123), default method bodies (done in 119), trait objects (borrowed in 121, boxed in 122, slots in 124), bounds on associated types in the trait (`type Output: Debug`, done in 125), and quantities as `Numeric`. About 2–3 sittings together.
- Function types and closures (about 3 sittings), then iterator adapters over slices (`map`, `filter`, `sum`; about 1), then `thread.scope` and `spawn`, which need closures. Taken out of the language-features row by the owner after sitting 109. **Closures done in 115–116, iterators in 117, and `thread.scope` and `spawn` in 118** (the 0.0.x row in "After M3").
- User-written generics (**started in sitting 106**, see "After M3"), flow-sensitive borrows, MQTT, HTTP, macOS and Windows targets, the Redis-like store (a first piece in 126: `examples/native/kv`).
- Release packaging with LLVM and lld bundled: about 3–4 sittings.

## Check-ins

- **Sitting 1:** done. Compiler development is in WSL; the LLVM spike works with LLVM 23.1, `inkwell` 0.11 and lld 23.1. The sitting took one sitting, as planned.
- **Sittings 2–3:** done in one session. `SPEC.md` was agreed when the owner started sitting 4. The open questions in SPEC 15 keep their drafted defaults until answered.
- **Sitting 4:** lexer done, on plan.
- **Sitting 5:** expression and statement parser done, on plan. Open question for the owner: `mode` and `pool` are reserved keywords but the demo uses them as names (see the sitting 5 brief).
- **Sitting 6:** items done, on plan. `types.ae` and `sensors.ae` from the demo parse; `telemetry.ae` waits on `packet` (sitting 7) and the keyword question.
- **Sitting 7:** `device`, `board` and `packet` done, on plan. Every item kind except `system` parses. The demo's remaining parse errors are all the open `mode` keyword question.
- **Sitting 8:** systems and tasks done, on plan. Every M1 item kind parses; `main.ae`, `types.ae` and `sensors.ae` parse. `telemetry.ae` waits only on the `mode` keyword question.
- **Sitting 9:** done, on plan. The whole demo parses; the parser milestone row (sittings 4–9) is complete. The owner settled the keyword question: keywords are never names, and the demo's `mode` is now `op_mode`.
- **Sitting 10:** editor support built, on plan. Waiting for the owner's check-in: install `editors/vscode/aether.vsix` and adjust colours.
- **Sitting 11:** name resolution done, on plan; the demo parses and resolves. **Pace check:** sittings 1–11 took 10 sessions (2–3 shared one), so M1 is one sitting ahead. The front end is on pace and no cuts are applied.
- **Sitting 12:** inline errors in VS Code and the type layer (types and item signatures) done, on plan. Waiting for the owner's check-in: install the new `.vsix`, set `aether.path`, save a file with a mistake. Sittings 13–19 continue the type checker.
- **Sitting 13:** constant evaluation done, on plan: `const` items, constants inside types, enum discriminants, task timing, `@budget`, `@wcet` and `@ccsds`. The demo's `comptime assert` holds (WIRE_SIZE = 16). Sittings 14–19 type expressions.
- **Sitting 14:** function bodies are type-checked, on plan: inference of literals, operators, units, calls, structs, mutability, control flow, casts and range types. The units rejection (demo rejection 3) fires, and both `e0203` programs pass. Sittings 15–19 are split in `sessions/14-function-bodies.md`.
- **Sitting 15:** enums, patterns, `match` with exhaustiveness (`E0207`), `if let`, `let ... else`, `Option`/`Result` and `?` done, on plan. The demo still has no errors.
- **Sitting 16:** methods and associated functions (user `extend`, collections, SimSat peripherals, packets' `encode`, number and quantity functions, services) and the known intervals of arithmetic and casts done, on plan. Every function in the demo is fully typed; task bodies remain.
- **Sitting 17:** systems and tasks done, on plan: the board, `owns`, `state`, task bodies, channels (`E0601`, `E0602`, `E0604`), pools, `raise` and `or_raise`, and `log` formats. The whole demo, task bodies included, type-checks with no errors.
- **Sitting 18:** attributes (`E0115`), `@derive` and its uses (`E0304`, `==`, `{x:?}`, `get`), unused values (`E0206`), and `E0602`'s note done, on plan. The `e0602` expected output is met, so its `known-bug` line is gone. Every type rule in SPEC.md is checked and the demo has no errors, so the type-checker row (sittings 12–19) is done one sitting early; sitting 19, its buffer, is unused and M1 is one sitting ahead.
- **Sitting 19:** the buffer went to the next row (planned as 20–27, now 19–26, split in `sessions/19-moves.md`). Moves (`E0301`, `E0306`) done in a new crate, `aether_analysis`; the `e0301` expected output is met and its `known-bug` line is gone. The demo has no errors. M1 stays one sitting ahead.
- **Sitting 20:** lexical borrows (`E0302`) done, on plan. So is the "not in M1" rule for borrows kept in types or returned (`E0190`). A type-checker bug was fixed: `None` couldn't be matched behind a borrow. The demo has no errors.
- **Sitting 21:** peripheral ownership (`E0702`) and the placement of `board` (`E0704`, a new code) done, on plan. Demo rejection 1 matches its expected output, and its `known-bug` line is gone. M1's planned work runs to sitting 49 and its buffer to 58. Being one sitting ahead, 27 sittings of work remain, plus the 9 of buffer.
- **Sitting 22:** effects (`E0401`, with checks on `uses` clauses) and fault handlers (`E0901`) done, on plan. The demo's declared `block(t)` bounds match what is inferred.
- **Sitting 23:** real-time rules (`E0402`, `E0504`) done, on plan. They use sitting 22's effect summaries, so the sitting also covered their tests, every path through them, and each task's blocking bound for the schedule analysis. **Demo rejections 1, 2 and 3 now fire**; 4 (the schedule) is sitting 25. M1 stays one sitting ahead.
- **Sitting 24:** memory budgets (`E0502`, `E0505`) and `aether report memory` done, on plan, across two sessions (the first hit its usage limit). The memory report matches its expected output. Enum layout, which SPEC 4 had left open, is now specified.
- **Sitting 25:** schedule analysis (`E0603`) and `aether report schedule` done, on plan. **All four demo rejections fire, and both reports print**, matching their expected output; no `known-bug` tests remain. `aether check` now runs every analysis SPEC 11 asks for, so `E0001` is retired: the demo passes `aether check` with exit code 0, and both reports print for it. The analysis row (planned 20–27, done as 19–25) is finished two sittings early, counting the original numbers. Sitting 26, its buffer, is free; the AIR row can start there.
- **Sittings 26–28:** the AIR row (planned 28–30), done in one session and split as in `sessions/26-air-design.md`. AIR's design, lowering of everything M1 type-checks (functions, patterns, loops, drops and unwinding, built-in operations, systems and tasks), the text dump (`aether debug air`), a validator, and the backend interface are in a new crate, `aether_air`. **The demo's AIR was reviewed function by function against its source**; it is recorded in `compiler/aether_air/tests/obc.air`. Every program that passes `check` in the tests and the guide lowers to valid AIR. Four lowering bugs found in review were fixed (constant patterns, board receivers, a drop flag on a `let … else` path, array-to-slice coercion), and two redundant slice checks were removed. M1 stays two sittings ahead: the LLVM row (planned 31–39) starts at sitting 29, and 19 sittings of work remain (29–47), plus the buffer.
- **Sittings 29–31:** the first third of the LLVM row, done in one session, split as in `sessions/29-llvm-functions.md`. The new crate `aether_llvm` compiles every part of AIR except the built-in operations that need the runtime: scalars, control flow and calls (29); data types with SPEC 4's layouts, places, equality, and the pure built-ins `clamp`, `try_from` and `from_counts` (30); and asserts, raising and drops (31). **A raise is a status flag every function returns**, not LLVM unwinding. `aether build` writes an object file. Tests run compiled code in LLVM's JIT, and the demo, with built-ins stubbed, compiles to valid LLVM IR. Two AIR lowering bugs were found and fixed (the numbering of parameters' drop flags, and `for` over a borrowed subslice). M1 stays two sittings ahead; sitting 32 (built-ins and the runtime interface) is next.
- **Sittings 32–34:** the middle of the LLVM row, done in one session.
  - **What compiles:** every built-in operation, inline (`Vec`, `Ring`, `encode`, `{x:?}`) or as a call into the runtime (32). Each system becomes tables for the scheduler, and the program gets a `main` (33).
  - **Running programs:** `aether build` links an executable with lld, and `//@ run-pass` tests build, run and compare output; there are eight (34).
  - **The demo** builds, links and runs for 5 simulated seconds in a test.
  - **Runtime work moved earlier:** `run-pass` needed something to run on, so a first runtime (`runtime/aether_rt`) was written now instead of in the runtime row. It covers the scheduler on simulated time, channels, pools, fault restarts, log lines, CCSDS counters and CRC, and SimSat stand-ins. Activations take no simulated time, and there is no link or sensor model yet. That row (planned 40–44, now 38–42) still has those, and should be lighter for it.
  - **Found and fixed:** `}}` in log formats wasn't unescaped.
  - M1 stays two sittings ahead; sitting 35 (stack sizes into `aether report memory`) is next.
- **Sittings 35–37:** the end of the LLVM row, done in one session.
  - **Stack sizes (35):** each function's frame comes from LLVM, and the deepest call path gives each task's stack. `aether report memory` has a stack table, and `E0501` fires from `aether build` and the report. `E0503` (recursion), required by SPEC but never checked, is checked now.
  - **End-to-end tests (36):** 11 `run-pass` programs, each run in debug and release builds, cover the core language, runtime checks and partial moves.
  - **Loose ends (37):** a use-after-free and a leak with partial moves, found by the new tests, are fixed with a drop flag per moved part. The LLVM spike is deleted, and the README no longer says there is no compiler.
  - **Pace:** the LLVM row (planned 31–39) is done as 29–37, so M1 stays two sittings ahead. The runtime row (planned 40–44, now 38–42) is next. Part of it was done early in sitting 33; what's left is timing, `TimingFault`, the simulated link and sensors, and telemetry frames from the demo.
- **Sitting 38:** the first sitting of the runtime row, on plan. The row is split in `sessions/38-execution-time.md`. **Activations now take simulated time**, from a cost model of one cycle per AIR statement at 100 MHz, the same in debug and release builds. A task of higher priority preempts at the next loop iteration, `send` or ADC read. The scheduler runs each task on its own thread, one at a time. A type-checker bug with `as` on literal types was found and fixed. M1 stays two sittings ahead; sitting 39 (deadlines and `TimingFault`) is next.
- **Sitting 39:** deadlines and measured times, on plan. **An activation still running at its deadline raises `TimingFault`**, which its `on fault` handler deals with. The simulator measures each task's processor time (`--timing`), and `aether report schedule` runs the program to estimate tasks without `@wcet`. Estimates are marked `~` and never make an error. The demo meets every deadline, and each task's measured time is within its `@wcet`. M1 stays two sittings ahead; sittings 40–42 (the link, sensors and `aether sim`) are next, to be committed together.
- **Sittings 40–42:** the end of the runtime row, done in one session and committed together.
  - **The link (40):** each UART is a simulated link at 115 200 baud with its 1 KiB buffer and `Busy`. The ground side decodes the CCSDS packets it receives, using a packet table the compiler now emits, and prints their fields.
  - **Sensors and scripts (41):** simulation scripts set and ramp ADC levels, stick or fail the ADC, and take links down, all as functions of time. Their expectations (`frames`, `fault`, `log`, `deadline_miss`) are checked after the run.
  - **`aether sim` (42):** builds and runs a program, ending with a summary line. The demo's `examples/obc/test/eclipse.sim` passes every expectation.
  - **Done-when met:** `aether sim examples/obc/src/main.ae` runs the demo for 10 simulated seconds, and the ground receives ten housekeeping packets.
  - **Pace:** the runtime row (planned 40–44) is done as 38–42, so M1 stays two sittings ahead. The demo row (planned 45–49, now 43–47) is next.
- **Sittings 43–47:** the demo row, done in one session.
  - **Project mode (43):** `aether.toml` and `src/main.ae`, found from the current directory; `aether new`; the demo is a project.
  - **Rejections (44):** the four demo rejections, and three from the pitch deck, read well as one-line edits to the real demo. E0301 now says who owns a value sent on a channel. `aether explain` covers every code the compiler emits.
  - **Traces (45):** `aether sim --trace` prints when activations start, are preempted and end. `--trace-file` writes a timeline for ui.perfetto.dev.
  - **README and quickstart (46):** `QUICKSTART.md`, and a "Try it" section in the README.
  - **Demo script (47):** `examples/obc/demo.sh` runs the demo; `DEMO.md` is the talk track. A test runs the script and compares its output with `examples/obc/demo.expected`.
  - **Done-when met, as far as a test can tell:** the demo is scripted and runs the same each time. Whether it fits in five minutes needs a rehearsal by a person.
  - **Pace:** the demo row (planned 45–49) is done as 43–47. M1's planned work is finished two sittings early. The buffer (planned 50–58) is untouched.
- **Sittings 48–50:** the first three buffer sittings, done in one session.
  - **Loose ends (48):** a `Duration` from floats that overflows raises `ArithmeticFault`, and the AIR validator checks built-in calls. Counting the runtime's frames in stack sizes waits for the board work, because it needs nightly Rust.
  - **The guide (49):** "Hello, Satellite", the simulation page and the onboard computer's run show M1's real commands and output. The diagnostics index lists M1's new codes.
  - **A fresh clone (50):** the quickstart and the demo work from a clean checkout. One fix: run the demo script with `bash`, because the repository doesn't record the executable bit.
  - **Pace:** 6 buffer sittings are left (planned 53–58, now 51–56). Next is the end-of-M1 decision: stop for the competition, or add the real board.
- **End of M1's planned work:** the owner connected a Vicharak Shrike-Lite (RP2040) and chose the real board. Its row is 7 sittings (51–57), the 6 buffer sittings plus one, so M1 is now ~57 sittings.
- **Sitting 51:** the first board sitting, on plan.
  - Aether programs for `boards.ShrikeLite` build into `.uf2` files, and `aether flash` puts them on the board.
  - A heartbeat blinked the board's LED as expected, as the owner saw: the first Aether program on real hardware.
  - Tasks run to completion for now; preemption is next.
- **Sittings 52–57:** the rest of the board row, done in one session, in the order 54, 55, 52–53, 56, 57, so that USB output could check the scheduling. The owner has only the board itself, so everything uses what's on it: the chip's temperature sensor and its USB port.
  - **USB serial and the ADC (54):** log lines, fault lines and packets go to the PC over the board's USB port, and the ADC reads GPIO 26–29 and the temperature sensor. `aether flash` restarts a running board into its boot loader over USB, so BOOTSEL is needed only once.
  - **The ground side on the PC (55):** `aether monitor` reads the port (through PowerShell in WSL) and decodes packets with the simulator's ground side.
  - **Preemption and deadlines (52–53):** a released task of higher rank preempts straight away, through PendSV, and activations nest on one stack rather than a stack per task. `TimingFault` at deadlines works as on the simulator.
  - **Measured times (56):** the board sends each task's longest activation; `report schedule` uses them, marked "measured on the board". Counting the runtime's frames in `report memory` is still to do, and is noted in SPEC B.2.
  - **The demo on the board (57):** `examples/shrike/obc`, the demo with the chip's temperature sensor and USB in place of SimSat's thermistor and UART. It has no battery reading, since the board has no battery sensor.
  - **Not yet checked on hardware.** The first USB build hung at start-up. The cause, taking the ADC out of reset before its clock ran, is fixed, but the fixed build wasn't flashed: the board was unplugged when its flash was due. Everything after sitting 51 is covered by tests on the PC (builds, images, the ground side and the report) but not seen running. **Done-when not met yet:** the next step is one flash and one `aether monitor` run.
  - **Pace:** the row is written at 57 sittings, as planned, but its done-when waits on that run.
- **Start of M2:** the owner moved on to M2 and will come back to the board later. The board's done-when stays open in the meantime.
- **Sittings 58–59:** M2's first row, on plan.
  - **The profile (58):**
    - `@profile(wasm_browser)` works.
    - Its tasks are the M1 kinds, run on the event loop until async tasks come.
    - New errors: `E0406` for real-time clauses, `E0403` for `block` and `hw`, and `E0110` for board imports.
    - A program's systems share one profile.
  - **WebAssembly (59):**
    - `aether build` writes `<name>.wasm` and an ES-module loader `<name>.js`.
    - The browser runtime (`cargo build-browser`) takes time and output from the loader, and is driven by `setTimeout`.
    - A test runs `examples/web/clock` in Node and checks its log lines.
    - **Not yet opened in a real browser:** the loader uses only standard APIs, but nobody has looked at the page.
  - **Size, measured once on the clock example:**
    - a debug build is 900 KB, nearly all the runtime's debug information;
    - a release build (stripped, release runtime) is 41 KB, 16 KB gzipped.

    The download-size report (76) will make this a number the build checks.
- **Sittings 60–64:** async tasks, M2's second row, on plan (five briefs, worked through in one go).
  - **Language:** `async fn`, `async task`, `.await`, `sleep(d)` and `ch.rx.recv()`, with `E0208`–`E0210`. A loop with no bound and no `.await` in a web page is `E0504`.
  - **State machines in AIR:** `Suspend`, `start`/`poll` of awaited calls, and frames chosen by liveness at the resume points.
  - **Backend and runtime:** each async function is a poll function over its frame. The browser runtime polls async tasks when their time comes or their channel has a message; faults restart them as other tasks.
  - **Example and tests:** `examples/web/beacon` runs in Node, in a test. `report memory` counts async frames as static memory.
  - **Not done:** `select`, `with_timeout`, `send(x).await` on `block` channels, and async tasks in `@profile(realtime)` (the guide's background executor).
  - **Fixed on the way:** a task body ending in `while … bound N` gave invalid AIR (its `Bool` went to the body's `()` result). This bug was there in M1.
- **Sittings 65–68:** JavaScript functions, M2's third row, on plan (four briefs, worked through in one go).
  - **Language:** `extern "js"` blocks with `@js(module = ...)`, and `@export(js)`. Numbers, `Bool`, `Str` and slices of numbers cross; `E1201` for what can't, `E1202` outside a web page. A program with no system that uses them is a web module.
  - **Backend and runtime:** imports and exports with the JS ABI; the runtime has a scratch area for arguments from JavaScript, and reports a fault in an export by name.
  - **Generated JavaScript:** the loader converts values, imports the `@js` modules (copied to `js/`), exports a wrapper for each export that throws `AetherFault` when it raises, and comes with a `.d.ts`.
  - **Example and tests:** `examples/web/gauge` and a web module run in Node, in tests.
  - **Not done:** `@derive(Js)`, `JsValue`, `String<N>`, strings returned from JavaScript, `Result` and `Promise` across the boundary, and the effects report's assumptions. Still not opened in a real browser.
- **Sittings 69–70:** the minimal DOM layer, M2's fourth row, on plan (two briefs, worked through in one go).
  - **`web.dom`** is written in Aether on top of `extern "js"`, and ships inside the compiler as the first standard module with source. It has `Element` handles, `query`, `create`, text, numbers, attributes and classes, `append`, `remove` and `clear`.
  - **Events:** `el.next_event(.Click).await` waits for an event. The loader queues each event's signal and delivers it between steps; the browser runtime wakes the waiting task.
  - **Language:** `or_raise` works on `T?` too.
  - **Example and tests:** `examples/web/panel` runs in Node against a small stand-in DOM, in a test.
  - **Fixed on the way:** an async task that raised as soon as it started, with `on fault restart`, restarted forever inside one step and froze the page (from sitting 63). It now restarts at the next step.
  - **Not done:** `#html` templates, `select` over events, reading an input's text, and freeing element handles. Still not opened in a real browser.
- **Sittings 71–72:** the WebSocket client, M2's fifth row, on plan (two briefs, worked through in one go).
  - **`net.ws`** is written in Aether like `web.dom`: `ws.connect(url).await`, `send_text`, `send_binary`, `recv(&var buf).await` giving `Text`, `Binary`, `TooBig` or `Closed`, and `close`. The loader queues each socket's messages so none are missed.
  - **Boundary:** standard modules may lend JavaScript a `&var [T]` of numbers to fill during a call.
  - **Example and tests:** `examples/web/link` shows a live reading and reconnects. Its `server.mjs`, a small WebSocket server in Node with no packages, streams readings; tests use it to check both directions, a message too big for the buffer, the close, and reconnecting.
  - **Not done:** `with_timeout`, close reasons, the server side and `net.http`. Still not opened in a real browser.
- **Sittings 73–75:** the dashboard, M2's sixth row, on plan (three briefs, worked through in one go).
  - **`decode`:** `Packet.decode(bytes)` checks the length, the header and the CRC, and that each enum field holds a variant, then reads the fields. Its errors are a new prelude enum, `DecodeError`.
  - **Bridge:** `aether sim --bridge <port>` runs the simulator in real time and sends each packet the ground side receives to WebSocket clients. The server, with its SHA-1 and base64, is in the simulator runtime.
  - **Dependencies:** `[dependencies] obc = { path = "../../obc" }` in `aether.toml` lets `import obc.telemetry` load the satellite's own file.
  - **Example and test:** `examples/web/dashboard` shows the demo's housekeeping. A test runs the demo with the bridge and the page in Node, and checks the page shows what the simulator's ground side printed.
  - **Not done:** telecommands from the page, log and fault lines over the bridge. Still not opened in a real browser.
- **Sitting 76:** the download-size report, M2's seventh row, on plan.
  - **`aether report size`** prints a web page's files with their sizes before and after gzip, and the module's bytes by owner: each program module, code the compiler generates, the runtime, data and the rest. The compressor is written in the compiler and comes within about 1% of `gzip -9` on the examples.
  - **Budget:** `[budget] download` in `aether.toml`; a release build over it is `E0507` and its `.wasm` is removed.
  - **Measured:** the dashboard downloads 55.2 KiB, 21.5 KiB after gzip. The runtime is 72% of its module, and the program's own code 3.0 KiB.
  - **Not done:** brotli, `--why` and `--diff`, and sizes for board programs.
- **Sitting 77 (buffer):** the pages in a real browser, for the first time.
  - **Result:** all six web examples (clock, beacon, panel, gauge, link, dashboard) were run in headless Chromium 147 against their real servers, and behaved as in Node. The dashboard showed the simulator's housekeeping through the bridge, live. A release build works too. Nothing needed fixing.
  - **Tests:** `browser.mjs` drives a headless Chromium over the DevTools protocol with no packages. The clock, panel and gauge run in it in one test; the dashboard test now checks the page in the browser as well as in Node. Without a browser these parts are skipped with a warning.
  - **M2's done-when is met:** the dashboard shows live housekeeping from the simulated satellite in a browser, and the build reports and checks the page's download size. Buffer left: 78–82 at the time; none after sittings 78 to 82.
- **Sitting 78 (buffer):** the language in the browser, for people learning it.
  - **Guide:** a new page, "Try it in the browser", under Getting Started. Six real programs run in frames, each beside its complete source, which is included from the repository when the guide is built. The guide's build compiles them with `aether` when it can find one.
  - **Corridors,** a new example: an original first-person maze game, ray-cast in Aether and drawn on a canvas through `extern "js"`. It's 20.2 KiB after gzip.
  - **The dashboard demo** replays a recording of the simulator's eclipse run, with one deliberately damaged packet, and can connect to a local simulator instead.
  - **Checked** in headless Chromium: all six demos inside the guide page, both of the dashboard's modes, and a scripted walk through the maze to the beacon. Corridors is in the browser test.
- **Sitting 79 (buffer):** the M2 demo, scripted like M1's.
  - `examples/web/demo.sh` and "The M2 demo" in `DEMO.md`, about four minutes:
    - the shared packet definition;
    - three rejected mistakes (`E0204`, `E0201`, `E0504`);
    - the size report and a budget the page doesn't fit (`E0507`);
    - the page live against the simulator's eclipse run;
    - the guide's learner page.
  - Its output without the live step is recorded and checked by a test, against the release browser runtime. The live step was checked by hand: it serves the page, starts and stops the simulator, and leaves no process or port behind.
- **Sitting 80 (buffer):** commands from the page to the satellite.
  - **The language:** `Uart.read`, which never waits.
  - **The simulator:**
    - the link carries bytes up as well as down;
    - scripts can `send` a packet;
    - the bridge sends what its clients send up `uart2`.
  - **The satellite** has an `uplink` task and a `SetMode` telecommand. The dashboard sends `SetMode` with a Send button and sees the mode change in the next packet.
  - **Checked:** in tests (script and browser), by hand in headless Chromium, and in the guide's live mode.
  - **The board:** `usb.read` builds for the RP2040 but hasn't been tried on the board.
- **Sitting 81 (buffer):** two gaps the Corridors game ran into.
  - **Array constants:** `const GAINS: [UInt8; 4] = [1, 2, 4, 8]`, and `[x; n]`, indexable in other constants. A use builds the array like a literal.
  - **Float methods:** `abs`, `sqrt`, `sin` and `cos`. In a web page `sin` and `cos` are the browser's `Math.sin` and `Math.cos`, imported only by programs that use them; the Rust math library's versions cost about 3 KiB after gzip. On the RP2040 they link but haven't been run on the board.
  - **Corridors** uses both: its map is now an array constant, and `screen.js` no longer lends `sin` and `cos`. Its first frame is pixel-identical, and it's 20.1 KiB after gzip, down from 20.2.
  - One buffer sitting (82) is left.
- **Sitting 82 (buffer):** commanding finished.
  - **Safe mode does something:** the satellite saves power by sending housekeeping every 5 s instead of every second. The first packet after a change still goes out at once.
  - **The satellite's log on the page:** the bridge sends the program's log and fault lines as text messages, and the dashboard shows the last five, using a new `web.dom` method, `set_text_utf8`. So a command is confirmed as soon as the satellite takes it. The guide's replay now includes the eclipse run's lines, re-recorded with a monotonic clock.
  - The `Housekeeping` packet is unchanged, so the M1 demo's story and the recorded packets stay as they were; its reports moved by a few bytes and lines.
  - **M2 is finished,** with all six buffer sittings used. M3 starts at sitting 83.
- **Sitting 83 (M3, native row 1 of 6):** the row is split in `sessions/83-native-heaps.md`: profile and heaps (83), runtime heaps and `List` (84), `Text` and text formatting (85), `HashMap` (86), `@default_alloc`, `E0405` and an example (87), and one spare (88).
  - **Done:** `@profile(native)`, `heap` declarations with `limit` and `exhausted`, the `alloc(h)` effect checked and carried through calls, and heaps in the memory report. On plan.
- **Sitting 84 (native row 2 of 6):** the runtime's heaps (a limit counted over the simulator's allocator) and `List<T, in h>` with `new`, `push`, `pop`, `len`, `get`, `for` and drop, for both `exhausted` policies (`MemoryFault.Exhausted`, `OutOfMemory(x)`). `push` produces `alloc(h)`. On plan; indexing with `list[i]` moves to sitting 85.
- **Sitting 85 (native row 3 of 6):** `Text<in h>` with `write("...")` (log's format strings), `push_str`, `push`, `len`, `clear` and `{t}`, both policies, all-or-nothing writes; `list[i]`; placeholders now count as reads for the move checker. On plan.
- **Sitting 86 (native row 4 of 6):** `HashMap<K, V, in h>` with `insert`, `get`, `contains_key`, `remove`, `len` and `for`, for both policies; `@derive(Hash)`; `Text` is `Eq` and `Hash`. On plan.
- **Sitting 87 (native row 5 of 6):** `@default_alloc(h)`, `clear()` on `List` and `HashMap`, and a native example (`examples/native/tally`). `E0405` and heaps in `wasm_browser` move to sitting 88 (see `sessions/87-default-alloc.md`); the row uses its spare.
- **Sitting 88 (native row 6 of 6, its spare):** `E0405` for tasks with a written `deadline` (the owner's decision: every native task is real-time until async tasks exist, so the guide's rule as written would forbid allocation); heaps in `wasm_browser` on the runtime's own allocator, checked in Node; the runtime's `Text` and `HashMap` fixed to 64-bit sizes, which web pages need. A JIT for development is added under "Deferred until after M3". **The native row is done in its 6 sittings (83–88), on plan.** The OS platform layer is next, from sitting 89.
- **Sitting 89 (M3, OS row 1 of 3):** the row is split in `sessions/89-os-platform.md`: native programs on Linux (89), async tasks on `native` with the event loop waiting in `epoll` (90), and Ctrl-C, file descriptors in the loop and an example (91).
  - **Done:** `aether build` makes a Linux program for `@profile(native)`, on the real clock: one thread, released tasks by priority, deadlines raising `TimingFault`. The browser's scheduler became an event loop that pages and Linux share. `aether build --sim` builds for the simulator, which the UI tests use. On plan.
- **Sitting 90 (OS row 2 of 3):** async tasks in native programs, in the background below every real-time task, on the simulator (a poll per turn on the task's thread) and on Linux (the shared event loop); their loops must wait, and they take no `priority`, `deadline` or `@wcet` (`E0406`). Waiting in `epoll` moves to sitting 91, with its first file descriptor. On plan.
- **Sitting 91 (OS row 3 of 3):** the Linux loop waits in `epoll_wait` on a `timerfd` and a `signalfd`; SIGINT and SIGTERM end a program between steps (`stopped by SIGINT`, exit 130 or 143); a new example, `examples/native/batcher`, with an async task, on the simulator and on Linux. **The OS row is done in its 3 sittings (89–91), on plan.** TCP sockets and a server-side WebSocket are next, from sitting 92.
- **Sitting 92 (TCP row 1 of 2):** `net.tcp`, a TCP server for native programs (`listen`, `accept`, `read`, `write_all`, `close`), written in Aether over the runtime's non-blocking sockets in the shared `epoll` loop; `extern "rt"` and `io_event` for standard modules; `E1203` outside native programs; `len()` on arrays and slices; a new example, `examples/native/echo`. On plan; the server-side WebSocket is sitting 93.
- **Sitting 93 (TCP row 2 of 2):** `net.ws_server`, the server side of WebSocket over `net.tcp`, written in Aether. The runtime answers the handshake with the bridge's SHA-1 and base64, now shared. Checked with a raw client and with headless Chromium. **The TCP row is done in its 2 sittings (92–93), on plan.** Files and `Durable` tokens are next, from sitting 94.
- **Sitting 94 (files row 1 of 3):** `io.fs`, files for native programs (`open` to read, write or append, `read`, `read_at`, `write`, `write_str`, `size`, `remove`), written in Aether over the runtime's files, which the simulator shares; the same results on both, in a test. The row is split in `sessions/94-files.md`: files (94), `sync` and `Pending`/`Durable` with `E1505` (95), `Durable.assume`, `aether report assumptions` and an example (96). On plan.
- **Sittings 95–96 (files row 2–3 of 3, merged at the owner's request):** `Pending` and `Durable`, with `E1505` for acknowledging a write that isn't durable; `fs.Durable.by_policy` (the guide's `Durable.assume`, renamed because `assume` is a keyword) and `aether report assumptions`; a store-and-forward example, `examples/native/store`. **The files row is done in its 3 sittings (94–96), on plan.** Scoped threads are next, from sitting 97.
- **Sitting 97 (threads row):** `par for` over ranges and borrowed arrays and slices, and `par { }`, on scoped threads in the simulator and on Linux (SPEC E.16). The checks: `E1502` (a value changed from several threads), `E1501` (moving a value into the threads, or using a channel, pool, heap or peripheral from them), `E1506` (leaving the body) and `E1507` (waiting, blocking, allocating or using hardware in it). Linux builds stopped counting simulator cycles, which all threads had been adding to one counter. **The row is done in 1 sitting instead of 5.** The guide's `thread.scope` and `spawn` need closures, which aren't in the language, so they move to after M3 with closures. The 4 sittings saved go to the buffer, now 9, so M3 stays ~31 sittings, ending around 113. Debug information is next, from sitting 98.
- **Sitting 98 (debug information row 1 of 3):** debug builds carry DWARF for Aether code (SPEC E.17). AIR now records a source position for every statement and terminator. Functions get subprograms, and variables are described with their types under Aether names (structs by field, enums as tag and payload). Async functions' locals are described in their frame. A build test checks the result with `llvm-symbolizer` and `llvm-dwarfdump`. Not yet checked in gdb or lldb, as neither is installed. That check, lexical scopes and a VS Code launch configuration are left for sitting 99, and the row may end there, a sitting early. On plan.
- **Sitting 99 (debug information row 2 of 3, closing it):** gdb, now installed with the owner's leave (Homebrew), shows Aether lines, functions, the call stack through async tasks, and values. That covers numbers, structs, slices, `Option`, enums and tuples, and a test checks them on every build. Lexical blocks, so shadowed names resolve. Each variable's own line. Pointer parameters kept in stack slots, so they don't show as optimised out. The VS Code extension declares breakpoints for `.ae`, and its README gives a gdb launch configuration (not yet tried in VS Code itself). **The row is done in 2 sittings instead of 3,** and the one saved goes to the buffer, now 10. lldb isn't installed and isn't checked. The ground-station demo is next, from sitting 100.
- **Sitting 100 (ground-station demo row 1 of 4):** `tcp.connect` for native programs (non-blocking, through `epoll`; IPv4 addresses and `localhost`, with a new `Refused` error), and `aether sim --link <port>`: the satellite's downlink as a raw TCP byte stream, with bytes sent back going up the uplink. `examples/native/ground` connects to it, frames CCSDS packets by their length field, and decodes them with the satellite's `Housekeeping`. A build test checks that it prints the same values as the simulator's ground side. On plan.
- **Sitting 101 (ground-station demo row 2 of 4):** the ground station keeps every packet in `telemetry.ccsds`, as it arrived, synced before it counts as stored (an `fs.Durable`), and reads the archive back when it starts again. One compiler bug fixed on the way: an array passed where a slice is wanted wasn't coerced if the callee's body hadn't been built yet, or through an `async` call (invalid AIR). On plan.
- **Sitting 102 (ground-station demo row 3 of 4):** the ground station serves the M2 dashboard, unchanged, on port 8090 with the bridge's protocol: packets down as binary messages (the latest at once to a page that connects), and the page's commands up the raw link. Three async tasks share packets, the link and the page through channels. A build test runs satellite, ground station and dashboard together, in Node and in headless Chromium, where Send turns the satellite Safe. On plan.
- **Sitting 103 (ground-station demo row 4 of 4, closing it):** the M3 demo. `examples/native/demo.sh` has four steps:
  1. the ground station uses the satellite's packet;
  2. three mistakes the compiler rejects (`E1505`, `E0201`, `E1203`);
  3. `report assumptions`;
  4. live: satellite, ground station and dashboard, with a command up and a restart that resumes from the archive.

  Its recorded output is checked by a test, and DEMO.md has "The M3 demo". The live step was run by hand with timed key presses, not in a browser. **The row took its 4 sittings.**
  - **M3 is finished** in 21 sittings (83–103) against ~31 planned. The rows that came in under their estimates were threads (1 of 5, by leaving `thread.scope` for after closures), TCP (2 of 3) and debug information (2 of 3). None of the 10 buffer sittings were needed. What comes next is the owner's choice, from "Deferred until after M3" or the gaps M3 left (E.12–E.18 "Not yet").
- **After sitting 4:** the owner added editor support at sitting 10 and inline errors at sitting 12 (+2 sittings: M1 is now ~58).
- **Sitting 10:** the owner tries the VS Code extension and adjusts colours before the grammar is shared with the website.
- **Sitting 11:** is the front end on pace? If not, apply the cuts. (Answered above: on pace.)
- **End of M1:** stop for the competition, or add the real board.
- **End of M2 (after sitting 77):** M3 re-estimated from actual pace.
  - **Pace:** M1 was planned at ~58 sittings and took 57. Every M2 row took exactly its estimate: 19 sittings, plus one of the six buffer sittings. So the estimates have held and the sizes stay as they were, except three rows changed by what M2 left behind: TCP and WebSocket 3 → 2, debug information 2 → 3, the ground-station demo 5 → 4. M3 is ~31 sittings instead of ~32.
  - **Where it starts:** at sitting 83, ending around 113, now that all of M2's buffer (77–82) is used. (Written as 78 and 108 before sittings 78 to 82 used the buffer.)
  - **Riskiest rows:** scoped threads (a new analysis with no M1 or M2 counterpart) and `Text`, which also brings text formatting.
- **Sitting 104 (after M3: JIT row 1 of 2):** the owner chose the JIT for development. `aether sim --jit` checks the program, measures its stacks from object code in memory (so `E0501` still stops it), and runs `main` in LLVM's MCJIT inside `aether`, with the simulator's runtime linked once into `libaether_rt_jit.so` and loaded. The demo's output is byte-for-byte the linked simulator's, and a test checks that. `sim --for 10ms` on the demo took about 0.12 s against 0.45 s, the link being most of the difference. On plan.
- **Sitting 105 (JIT row 2 of 2, closing it):**
  - **`report schedule`:** its estimating run is now `aether sim --jit --timing` in a child process; a program for a board keeps the linked build. On `tests/ui/m1/report-schedule-estimates.ae` the report took about 0.53 s against 0.8–1.2 s.
  - **The UI tests:** `run-pass` tests run their debug build in the JIT and their release build linked, and the two must match, so all 29 also check the JIT against linked code. The UI suite took 18.8 s against 28.5 s, one run each.
  - **`aether sim --timing`** is added. **The JIT row took its 2 sittings.** A REPL stays deferred.
- **Sitting 106 (after M3: language features row, 1 of ~14):** the owner chose language features. Generic functions (SPEC F.1):
  - `fn pick<T>(...)`, with type parameters inferred at each call from the arguments and the type wanted;
  - one copy built per set of type arguments;
  - checked as promising nothing: a `T` moves, and can't be compared, added or printed.
  
  Bounds, constant parameters, generic methods and generic `async` functions are rejected for now (`E0190`). The row's split is in `sessions/106-generics.md`. Generic functions were planned at 3 sittings and the core took 1; the next two go to what generic functions still lack (see the brief) before generic structs. On plan.
- **Sitting 107 (language features row, 2 of ~13):**
  - **Lifted:** generic methods, whatever their receiver, and generic `async` functions, each instance its own state machine.
  - **Exports:** a function exported to JavaScript can't be generic, and that is now a rule (`E0201`), not "not yet".
  - **New checks:** a build test builds a generic program for the Shrike-Lite and runs one in Node, async included. The VS Code grammar test now covers `<T>`.
  - **Pace:** generic functions are done in 2 sittings instead of 3, so the row is ~13. Generic structs and enums are next, from sitting 108.
- **Sitting 108 (language features row, 3 of ~13; generic types 1 of 2):** generic structs and enums (SPEC F.2):
  - `struct Pair<A, B>` and `enum Shape<T>`, written with their arguments in types;
  - their arguments inferred in literals, variants and patterns, from the type wanted or the values;
  - one layout per set of arguments, in AIR, channels, task state and `report memory`;
  - derives that hold when the arguments support them too.

  One bug found on the way and fixed: `==` compared two generic values' types before their inferred arguments were resolved. Methods on generic types are rejected for now and are sitting 109, which closes generic types. On plan.
- **Sitting 109 (language features row, 4 of ~13; generic types 2 of 2, closing it):** methods on generic types (SPEC F.3).
  - `extend Pair<A, B>` names the block's type parameters, and `Self` is `Pair<A, B>`.
  - A method call takes the receiver's type arguments, and an associated function infers them.
  - Methods can add their own type parameters and be async.
  
  **Generic types took their 2 sittings (108–109).** Constant parameters are next, from sitting 110.
- **Sitting 110 (language features row, 5 of ~9):** the owner trimmed the row to constant parameters and traits, with closures and iterator adapters deferred. Constant parameters (SPEC F.4):
  - `const N: Size` on functions, structs, enums and `extend` blocks;
  - `N` inferred from array lengths or the type wanted, and usable as a value, an array length (`[T; N]`, `[0; N]`) and a type argument (`Buf<T, N>`);
  - one copy per value.

  One fix on the way: constants written as a generic type's arguments (`Buf<Bool, 2>`) weren't evaluated. **Constant parameters took their 1 sitting.** Traits and bounds are next, from sitting 111.
- **Sitting 111 (language features row, 6 of ~9):** traits and `impl` (SPEC F.5):
  - `trait Shape { fn area(&self) -> Int32 }` declares method signatures;
  - `impl Shape for Square` and `impl Shape for Pair<A, B>` are checked against the trait (`E0211`: missing, extra or different methods, more effects), and calls go directly to the implementation;
  - traits work across modules, in the browser and on the board.

  On the way: a type's name used as a value is now an error instead of being accepted silently, and method names are checked across all of a type's `extend` and `impl` blocks. **On plan.** Bounds are next (112).
- **Sitting 112 (language features row, 7 of ~9):** bounds (SPEC F.6): `<T: Shape + Named>`, `where T: Shape`, and bounded `extend` blocks.
  - A bounded parameter has its traits' methods and associated functions (`x.area()`, `T.make()`).
  - Calls check type arguments against the bounds (`E0212`), and each instance calls its type's implementation directly.
  - A call through a bound has the effects the trait declares.

  **On plan.** The built-in derives as traits are next (113).
- **Sitting 113 (language features row, 8 of ~9):** the built-in traits as bounds (SPEC F.7): `T: Copy`, `Eq`, `Debug`, `Hash`, and the new `Ord` (comparisons) and `Numeric` (arithmetic on integers and floats).
  - The checker, the moves pass and `HashMap` keys take a type parameter's bounds into account, and each error on a type parameter now names the bound to add.
  - `impl Eq for T` is an error with help to derive it; `Default` and the other built-in traits stay `E0190` as bounds.

  On the way: `==` on two references compared their addresses, not their values; fixed in the LLVM backend. **On plan.** Associated types and the wrap-up of the row are next (114).
- **Sitting 114 (language features row, 9 of 9):** associated types (SPEC F.8):
  - `type Item` in a trait, `type Item = Int32` (or `= T`) in each `impl`, and `Self.Item` in both, checked by `E0211`.
  - `S.Item` in generic functions and `extend` blocks, with bounds in `where S.Item: Ord`. Each is a hidden type parameter, which each call decides from its type argument's `impl`, so instances need nothing new in AIR or the backends.

  **The language-features row is done in its 9 sittings (106–114).** What's left of traits is listed under "Deferred until after M3". The next row is the owner's choice.
- **Sitting 115 (0.0.x row, 1 of ~10):** function types and closures (SPEC F.9):
  - `fn(A) -> R` and `&fn(A) -> R` types, functions named as values, and closures (`|x| x + k`, `|| 3`, `|x: Int32| -> Int32 { ... }`, `|r| r.n += 1`);
  - calls of locals, fields (`(h.f)(x)`) and elements of function type;
  - closures typed from the expected function type, including in generic calls, where closure arguments are checked last;
  - a closure that captures is a `&fn`, so the borrow rules already keep it out of structs and return values.

  Each closure's body is a function of its own, taking an environment of borrows like a `par` body. It runs in the JIT, linked, and in a web page. **On plan.** The analyses (moves and borrows of captures, effects, the real-time rules, the stack measure) and the board come next (116).
- **Sitting 116 (0.0.x row, 2 of ~10):** the analyses for closures (SPEC F.9):
  - **Borrows:** writing a closure borrows what it uses, exclusively if it changes it, for as long as a borrow in its place would last. Moving a capture inside the body is `E0306`, and a closure can't return a borrow.
  - **Effects:** a closure's body, or a function named as a value, counts where it's written, with blocking unbounded there.
  - **Storage:** channels, pools, `state` and `owns` can't hold function values.
  - **Stack:** the measure follows calls through values: to functions used as values, and to capturing closures written on the call path.

  Closures build for the board. The guide and `README.md` say closures are done. **On plan:** the closure work took 2 of its 3 sittings, so the third goes to iterator adapters (117).
- **Sitting 117 (0.0.x row, 3 of ~10):** iterators (SPEC F.10):
  - **Sources:** `xs.iter()` on collections, and ranges in parentheses.
  - **Adapters:** `map`, `filter`, `take_while`, `take`, `skip` and `enumerate`.
  - **Consumers:** `count`, `sum`, `min`, `max`, `any`, `all`, `find`, `position`, `fold`, `for_each` and `collect_bounded`, plus `for` over a chain.
  - **How it's built:** the checker gives an internal `Iter<T>` type that can't be kept. A chain's borrows last until it's used up. AIR makes each chain one loop.
  - **A fix found on the way:** the checker didn't resolve the capacities of `Vec`, `Ring` and `Pool` types that inference decided.

  The board and browser programs use a chain. **On plan:** closures and iterators took 3 sittings, as planned (115–117).
- **Sitting 118 (0.0.x row, 4 of ~10):** scoped threads (SPEC F.11). `thread.scope(|s| { s.spawn(|| ...) })` on native programs.
  - **Captures:** a spawned closure borrows what's outside the scope and copies what's inside it, such as a loop's variable.
  - **Checks:** races as for `par { }`, with the scope and each spawn as threads, and a spawn in a loop counting as many; `par`'s rules on what a thread may use and do.
  - **Runtime:** `aether_rt_scope` and `aether_rt_spawn` queue the threads and run them on `par`'s pool.
  - **Tests:** a build test runs a program on the simulator and three times on Linux.

  **Ahead of plan:** planned as 2 sittings, done in 1. The analyses carried over from `par`, and the runtime reuses `aether_rt_par`. The row's count drops to about 9.
- **Sitting 119 (0.0.x row, 5 of ~9):** default method bodies (SPEC F.5).
  - **Checking:** a trait's method can have a body, checked once with `Self` bounded by the trait. Implementations may leave such methods out.
  - **Code:** each type that uses a default gets its own instance, whose calls reach the type's overrides.
  - **Effects:** a default body must keep to its declared effects, since calls through bounds count the trait's.
- **Sitting 120 (0.0.x row, 6 of ~9):** `Default` (SPEC F.7).
  - **The trait:** a built-in bound and derive. `impl Default for T` is the one built-in trait a type implements itself.
  - **Calls:** `T.default()`, `Int32.default()` and `Config.default()`; each instance builds its type's value.
  - **Not covered:** enums can't derive it, and `Vec`, `Ring` and `Text` don't have it.
- **Sitting 121 (0.0.x row, 7 of ~9):** borrowed trait objects (SPEC F.12).
  - **Types:** `&dyn Shape` and `&var dyn Shape` on every profile; `&T` becomes `&dyn Shape` where one is wanted.
  - **Calls:** go through a vtable per type and trait, reaching defaults and overrides; methods a vtable can't hold are `E0204`.
  - **Stack:** vtable methods count as indirect-call targets.
  - **Also:** `{c:?}` on a quantity, and quantity fields in `{x:?}`, print with their unit.
  - **Left:** owned trait objects (`Box`, `Slot`) for collections, since arrays of borrows aren't allowed yet.
- **Sitting 122 (0.0.x row, 8 of ~9):** boxes and owned trait objects (SPEC F.13).
  - **Types:** `Box<T, in h>` and `Box<dyn Trait, in h>`. `Box.new(x)` takes its heap from the context, has `alloc(h)`, and raises or gives `x` back by the heap's policy. `Box<T>` becomes `Box<dyn Trait>` where one is wanted.
  - **Values:** fields, methods and `*b` reach the value. A box moves, and dropping it drops the value and frees its memory, through the vtable for a `dyn` box: every vtable now starts with the type's drop, size and alignment.
  - **Tested:** a list of different shapes on the simulator, with a heap small enough that a leak would fault, and in a web page under Node.
  - **Left:** `Slot<dyn Sensor, 64>` for boards, which have no heap. That item stays on the TODO list; generic traits are next.
- **Sitting 123 (0.0.x row, 9 of ~9):** generic traits (SPEC F.14).
  - **Language:** `trait Convert<T>`, `impl Convert<Int64> for Raw` (or `impl Convert<A> for Pair<A, B>`), and bounds with arguments, `C: Convert<Int64>` or `C: Convert<T>` with `T` decided by `C`'s `impl`. Default bodies can use the trait's parameters.
  - **Checks:** argument counts (`E0202`), `impl` signatures with the arguments in place (`E0211`), and bounds that need the same arguments (`E0212`).
  - **Left:** one `impl` of a generic trait per type, trait objects of generic traits, and bounds on a trait's parameters. The 0.0.x row is done apart from `Slot`, which stays on the TODO list.
- **Sitting 124 (0.0.x row, 10 of ~9):** slots, `Slot<dyn Trait, N>` (SPEC F.15), the last TODO item.
  - **Language:** a trait object kept in place in `N` bytes, with its vtable, for boards; `Slot.new(x)` takes the trait and size from the context. Calls, `&*slot` as `&dyn`, arrays of slots, and drops through the vtable.
  - **Checks:** a value bigger than the slot is `E0506`; a slot of a type that isn't `dyn` is `E0201`.
  - **Board:** the RP2040 build test keeps two types in an array of slots.
  - **Row done:** the 0.0.x row took 10 sittings against ~9 planned. `README.md` has no TODO items left.
- **Sitting 125 (rest of traits, chosen by the owner):** bounds and defaults on associated types (`type Output: Debug = Int32`, SPEC F.8), and `Default` for `Vec`, `Ring`, `List`, `Text` and `HashMap` (F.7).
  - **Left:** quantities as `Numeric`, which needs the owner's choice of design, since `*` and `/` change a quantity's type; a `@default` variant for enums; several `impl`s of one generic trait per type, and `dyn` of generic traits. The owner asked for the smaller deferred items next.
- **Sitting 126 (smaller deferred items, 1):** a first piece of the Redis-like store, `examples/native/kv`: RESP over TCP with `PING`, `SET`, `GET`, `DEL`, `EXISTS` and `DBSIZE`, checked with `redis-cli` and a build test. A `Char` now converts to its code with `as` (SPEC 4).
  - **Left:** the store's design beyond the protocol (several connections, shards, expiry, persistence); `get` returning a borrow, and `Text` to and from bytes, which it worked around.
- **Sitting 127 (smaller deferred items, 2):** gaps the store found. `is_some`, `is_none`, `is_ok`, `is_err` and `unwrap_or` on options and results, and byte-string literals (`b"GET"`, a `[UInt8; N]`). The store uses both.
  - **Left:** `Text` to and from bytes, and `get` giving a borrow, which needs the flow-sensitive borrows work.
- **Sitting 128 (developer experience, chosen by the owner):** hover and go to definition in VS Code. `aether query hover|definition` (SPEC 12.5) answers for an offset in unsaved text, even with errors, and the extension (0.3.0) asks it.
  - **Left:** completion, next.
- **Sitting 129 (developer experience):** hover for built-in methods (their signatures), fields, keywords and built-in types; go to definition for fields.
- **Sitting 130 (developer experience):** completion as you type. `aether query complete` (SPEC 12.5) lists members after `.` and the names in scope elsewhere, on half-typed code; the extension (0.4.0) shows them.
  - **Left:** snippets. Struct literals and bounds were done after the owner's review, in the same sitting.
- **Sitting 131 (benchmarks, asked for by the owner):** `bench/`: four programs in Aether, C and Rust with a runner that checks their answers agree and times them. Profiling them showed every loop step called into the runtime; native programs now test a flag read once per function, and get O3. Loops in tasks without a deadline ran up to 30 times faster.
  - **Left:** `bench/hashmap` is about 1.8 times slower than Rust's. Each lookup is a call into the runtime, which hashes and compares through function pointers; generating the probe in the compiler would remove those calls.
- **Sitting 132 (server benchmarks, asked for by the owner):** `bench/appendlog` (a database's write path), `echo-latency`, `echo-bulk` and `kv` (a key-value server), in all seven languages; the server benchmarks serve one connection, from one Rust client. `append` dropped its `fstat` for files opened to append, and map lookups now probe the index in compiled code. The sitting ran past its first 20 minutes, at the owner's word.
  - **Left:** the guide's `TaskGroup` with `spawn` (and `bind_reuse_port`), so servers can be measured at many connections: an Aether program serves only as many at once as it declares tasks. A blocking channel `send`, for an in-process queue benchmark.
- **Sitting 133 (task groups, asked for by the owner):** `TaskGroup<capacity = N>`, with `spawn(f(args)) -> Bool` and `len()`, for native programs (SPEC E.19, `E0213`): a server starts a task per connection. Spawned tasks run on the runtime's event loop beside the async tasks. A new benchmark, `bench/conns`, serves 100 connections at once in all seven languages. Aether is 1.2 times as slow as C's `epoll` server; the servers on many threads (Go, Rust, Java) are over ten times as fast as any on one thread.
  - **Left:** a loop per core (`bind_reuse_port`), so one Aether server can use more than one core; `kv` at many connections; waiting for and cancelling a group's tasks; the extra `read` per message that ends in `EAGAIN`.
- **Sitting 134 (a loop per core, asked for by the owner):** the guide's `ThreadPerCore` executor: `executor cores: ThreadPerCore<cores = all>` and `@executor(cores)` on async tasks, run as one process per core, with `tcp.listen_reuse_port` (SPEC E.20, `E0407`). Aether's `conns` server went from 6.3 s to 617 ms, level with C's server of a thread per core (676 ms), Rust (459 ms) and Go (409 ms). `run.py` now counts every process of a server's memory.
  - **Left:** channels between cores, `core.id()`, `kv` at many connections, and executors in the memory report.
- **Sitting 135 (channels between cores, asked for by the owner):** `PerCore<Channel<...>>` with `of(i)` and `mine()`, and `cores.id()` and `cores.count()` (SPEC E.21). Each core's copy lives in memory shared between the processes, under a lock, and an `eventfd` per core wakes the receiving loop. Items are plain data. Also fixed: a type ending in `>>` at the end of a line ran on into the next line.
  - **Left:** an awaited `send` for `overflow = block`, replies routed to the requesting task, and `kv` sharded across cores at many connections.
- **Sitting 136 (reply slots, the next step the owner agreed to):** `PerCore<Replies<T, slots = N>>`, with `reserve`, `answer` and `wait` (SPEC E.22). A ticket is a `UInt64` naming the core, the slot and the reservation, so it travels in a request between cores, and the task that reserved it waits for the answer. Each slot is a one-item channel in shared memory, so the wake-ups of sitting 135 carry over.
  - **Left:** freeing the slot of a task that ends before waiting, a wait with a time limit, and the sharded `kv` benchmark.
- **Sitting 137 (speed, asked for by the owner):**
  - **Release builds link the release runtime.** Native release builds had been linking the runtime's debug build, unoptimised. Now they link `cargo build-os --release`'s, which halves `bench/hashmap`.
  - **Loop counters lose their overflow check.** A `var c = 0` counted up once an iteration of a `for` needs no check (SPEC 5.2), which lets LLVM vectorise `sieve`'s counting loop.
  - **Results:** `sieve` is now 1.1× C (from 1.5×), `hashmap` 0.7× Rust (from 1.3×) and `kv` 0.9× C (from 1.3×).
  - **Left:** wrapping arithmetic, and a full benchmark run for `RESULTS.md`.
- **Sitting 138 (tooling, asked for by the owner):**
  - **An outline:** `aether query symbols` (SPEC 12.5) gives a file's outline, which the extension (0.5.0) shows in the Outline view, the breadcrumbs and Go to Symbol. It only parses, so files with errors have one too.
  - **Snippets:** 27 of them, each checked by a test that its defaults parse.
  - **Left:** a formatter, find all references and rename, and signature help.
- **Sitting 139 (tooling): `aether fmt`** (SPEC 12.6).
  - **What it does:** lays files out by lines and tokens, so it never changes what a program means; each result is lexed again to check. It has `--check` for CI and `--stdin` for editors, and VS Code 0.6.0 uses it for Format Document.
  - **Tested on:** all 280 parseable files in the repository, which it now leaves unchanged.
  - **Left:** wrapping long lines, find all references and rename, and signature help.
- **Sitting 140 (code health, asked for by the owner):**
  - **Fuzzing:** mutated test programs, about 37,000 in all, went through the front end and, for those passing `check`, through code generation. It found three ways a program with no reported errors could crash the compiler: `self` on a free function, a struct name used as a variant in a pattern, and a module used as a value. All three are now errors.
  - **Also fixed:**
    - E0605 (a deadline past the period), which SPEC promised, is now checked.
    - The event loop held `&mut` to its state across calls into compiled code that take it again, which is undefined behaviour in Rust.
- **Sitting 141 (Windows W1):** `aether build --target windows` builds a native program in WSL as a Windows `.exe`, linked with `lld-link` and the PC's Visual Studio and SDK libraries. The runtime's Linux calls have Windows stubs. Native examples without sockets print the same on both systems. Next is W2: sockets.
- **Sitting 142 (bugs the course found):** six places where the compiler didn't do what SPEC says, all fixed with tests:
  - `-128` as a literal faulted at run time;
  - packet fields that aren't integers, and quantity scales in the wrong unit or missing, passed `check`;
  - `{:?}` printed a Char without quotes and a slice as `()`;
  - E0703 (device layouts) was never reported.
- **Sitting 143 (distribution D1):** the compiler finds its runtimes in a release folder (`lib/aether/<target>/` beside `bin/aether`). `dist/build.sh` makes a 33 MB archive, and `dist/smoke.sh` checks it away from Cargo's build folder. Linking still needs outside tools until D2.
- **Sitting 144 (distribution D2):**
  - native Linux programs are static musl executables;
  - `aether` can carry lld inside it (`bundled-lld`), so a release links native, web, Windows and RP2040 programs with no outside linker;
  - the release archive is 45 MB;
  - musl's allocator makes `bench/hashmap` about 18% slower, still to win back.
- **Sitting 145 (distribution D3):** Windows programs link against MinGW-w64, which ships in the release, with lld's MinGW driver. Users need no Visual Studio. A Claude session on the owner's Windows 11 PC ran the `.exe` files: Ctrl-C gives exit 130, files work, and sockets still wait for W2. The release archive is 47 MB.
- **Sitting 146 (error wording):** about 35 error messages no longer name the milestone "M1", stale help about async tasks and networking is fixed, and `5 kg` is reported as "`kg` is not a unit".
- **Sitting 147 (units for forces):** mass, force, impulse, acceleration and pressure (`kg`, `N`, `lbf`, `N*s`, `m/s^2`, `Pa`), with mass as an eighth base dimension, so `thrust * time / mass` is a speed.
- **Sitting 148 (honest docs):** the roadmap says what was built instead of the old team plan, and the guide has two new pages: what Aether checks and what it can't, and four real accidents with the compiler's real output.
- **Sitting 149 (say what wasn't checked):** the simulator and the schedule report say when a task passes its `@wcet`, `W0606` warns when only some tasks have one, and the help for `E0205`, `assert` and scaling by an integer suggests forms that compile. A period, `min_interval` or deadline of 0 is an error. Version 0.0.2 is prepared, not released.
- **Sitting 150 (the guide against the compiler):** every guide page now says what version 0.0.1 has and what is only designed. Error codes the compiler doesn't have are marked, and made-up output is replaced with real runs.
- **Sitting 151 (tests that run by themselves):** a GitHub workflow for formatting, clippy and `cargo test`, which hasn't run on GitHub yet, and a test that replays 306 of the course's 366 recorded commands.
- **Sitting 153 (install script):** `dist/install.sh` installs the newest release with one `curl … | sh` line. It checks the system first and the archive's checksum after, and never uses sudo or edits a shell profile. Not yet tried in a clean container.
- **Sitting 154 (agent skill and video script):** `skills/aether/` teaches coding agents Aether, with a script that checks its samples against the compiler, and `docs/video/` has a 90-second script to record. It found a compiler crash on `buf[a..b].len()`, now fixed.
- **Distribution (in progress, asked for by the owner; D1 to D3 done):** `DISTRIBUTION.md`. One archive per platform, so users need no Rust, C compiler or Visual Studio, as with Zig: the runtimes next to the compiler, `lld` built in, Windows linked with bundled MinGW libraries. About four sittings, D1 to D4.
- **Windows (planned):** `WINDOWS.md` sets out how Aether programs will be built for Windows, and how the compiler will run there: a `sys` layer in the runtime with Linux behind it unchanged, an I/O completion port event loop, `lld-link` with the MSVC libraries, and processes for `ThreadPerCore`. About six sittings, W1 to W6.

