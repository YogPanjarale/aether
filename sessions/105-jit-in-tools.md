# Sitting 105: the JIT in the tools

The JIT row, sitting 2 of 2 (sitting 104 is `sessions/104-jit.md`).

**Goal:** use `aether sim --jit` where the compiler and its tests run simulator programs, as a check on the JIT and to make them faster.

**Done when:**
- `report schedule`'s estimating run goes through the JIT;
- the UI tests' `run-pass` programs do too, still compared with linked code;
- every test passes with the same expected output.

## Done

- **`aether sim --timing`** passes the simulator's `--timing` on. It's listed in the help as "for tools".
- **`report schedule`** (`measure` in `main.rs`): a simulator program's estimating run is `aether sim --jit --timing --for 10s <file>`. It runs as a child process of the same `aether`, so the program's output stays out of the report.
  - **Boards:** a program for a board, which `aether sim` refuses, keeps the old path: built for the simulator and linked.
  - **Failures:** a run that fails before any timing line, such as `E0501`, now says "tasks without @wcet aren't estimated" with the first line of the error, rather than "stopped early".
  - **Checked:** the three `report: schedule` UI tests give their recorded output.
- **The UI runner** (`aether_tests`): a `run-pass` test runs its debug build with `aether sim --jit`, dropping `sim`'s summary line (`is_summary`, with a unit test). Its release build is still built with `aether build` and run. The two must match, so each `run-pass` test checks the JIT against a linked program, and the message says so when they differ. All 29 match.
- **Docs:** DEVELOPING.md's `run-pass` row, SPEC 11.4 ("Where it's used"), SPEC 12.3 and the `aether sim` row, and the PLAN check-in, closing the row.

## Measured

One run each, debug `aether`, in WSL:

| What | Before | After |
| --- | --- | --- |
| `cargo test --test ui` | 28.5 s | 18.8 s |
| `aether report schedule` on `report-schedule-estimates.ae` | 0.81–1.19 s | 0.52–0.55 s |

The schedule report's remaining time is mostly the 10 s of simulated time.

## Decided

- **The debug run in the JIT and the release run linked,** rather than both in the JIT. One link per test is kept, and the JIT is compared with linked code on every `run-pass` test.
- **A child process for `report schedule`'s run,** not the JIT in-process. The program's output would mix with the report's, and the runtime's state allows one program per process.

## Not done

- **A REPL** (a row of its own when chosen). It needs the runtime reset between runs, or a process per input.
- **The build tests** in `compiler/aether/tests/build.rs` still build and link. They test those paths on purpose.
