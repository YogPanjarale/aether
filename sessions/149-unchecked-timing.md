# Sitting 149: say what wasn't checked

**The goal:** an audit found places where Aether let a reader believe something had been checked when it hadn't. The help for `E0205` led to rounding methods that saturate silently. A wrong `@wcet` was never noticed: a task declared `@wcet(1 us)` that ran for 5 ms still got "all deadlines met". A real-time task without `@wcet` passed `check` without a word. And the help for contracts recommended `assert`, which doesn't parse. This sitting makes the compiler, the simulator and the schedule report say so.

## Done

- **`E0205`, float to integer** (`aether_types/src/ops.rs`, SPEC 5.1): a note that rounding saturates, and a help with a form for each target. What `round()`, `floor()` and `ceil()` do hasn't changed.

  ```text
  error[E0205]: `Float32` can't be converted to `Int16` with `as`
   --> tests/ui/types/float-to-int.ae:5:33
    |
  5 | fn small(x: Float32) -> Int16 { x as Int16 }
    |                                 ^^^^^^^^^^ this conversion could lose the value
    |
  note: `round()`, `floor()` and `ceil()` return `Int32` and saturate: a value past its limits becomes the limit, with no error
  help: round, then check the range: `Int16.try_from(x.round())` gives a `Result`; `x.floor()` and `x.ceil()` work the same way
  ```

  - For `Int32`, `UInt32`, `UInt64` and `Size`, a saturated value can pass `try_from`, so the help adds "if `x` may be past `Int32`'s limits, compare it with them before rounding". For `Int64` the form is `x.round() as Int64`, with the same warning.
  - In a constant, `round()` isn't allowed (`E0131`), so the old help was wrong there too. It's now "write the integer; a constant can't be rounded with `round()`".
  - Narrowing integers and `Char` already suggested `try_from`.
- **The simulator notices a wrong `@wcet`** (`runtime/aether_rt/src/sched.rs`, SPEC 11.1), once per task, and counts such tasks at the end of the summary line. It isn't a fault, and the exit code doesn't change. From `tests/ui/run/wcet-exceeded.ae`:

  ```text
  [25.55 ms] warning slow: ran for 5.5 ms, longer than its @wcet(1 us)
  [60 ms] warning cut: ran for 48.849 ms, longer than its @wcet(2 ms)
  [60 ms] finished · 0 deadline misses · 0 faults · 0 packets received · 0 writes refused as busy · 2 tasks over their @wcet
  ```

  `cut` was still running when the run ended.
- **`--timing`** lines have a fifth field, the longest own execution: `timing wcet-exceeded.Over reader 3 50050 50`. The 50 us are an ADC read.
- **`aether report schedule` compares too** (SPEC 12.3). It no longer says "all deadlines met" when a run shows a `@wcet` to be wrong:

  ```text
    utilisation 10.0 % · 1 @wcet exceeded, so the responses don't hold

    assumptions (2):
      fast  @wcet(1 ms)                                                                    tests/ui/m1/report-schedule-exceeded.ae:8
      slow  @wcet(1 us) exceeded: 5.5 ms measured, the longest of 200 activations in 10 s  tests/ui/m1/report-schedule-exceeded.ae:13
    (exceeded: by the simulator's cost model; raise the @wcet, or make the task faster)
  ```

- **`W0606`, the first warning with a code** (SPEC 10.2, `aether explain W0606`), from `check` (also as JSON, so editors show it) and `build`. The exit code stays 0:

  ```text
  warning[W0606]: the deadlines of system `Mixed` are only partly checked: `guidance` and `housekeeping` have no `@wcet`
    --> tests/ui/m1/w0606-partly-checked.ae:10:10
     |
  10 |     task guidance every 50 ms priority 3 {}
     |          ^^^^^^^^ not analysed
  ...
  15 |     task housekeeping every 1 s priority 1 {}
     |          ------------ not analysed
     |
  note: `telemetry` isn't analysed either: a task without `@wcet` can delay it
  help: give every task a `@wcet`; `aether report schedule` estimates the missing ones on the simulator
  ```

- **Contracts and `assert`:** the help for `requires` and `ensures` said to use `assert` in the body, which was `E0101`. It now gives something that works. `assert` as a statement is its own `E0190`, "`assert` is not supported yet", with the same help: "check the condition in the body and raise a fault, `if x < 0 { raise BadInput.Negative }`, where `BadInput` is your own `@fault` enum; or give the value a range type, such as `Int32 range 0..=100`". `tests/ui/run/check-by-hand.ae` runs what the helps say to write.
- **Tests:** `tests/ui/types/float-to-int.ae`, `tests/ui/parse/assert.ae`, `tests/ui/run/check-by-hand.ae`, `tests/ui/run/wcet-exceeded.ae`, `tests/ui/m1/report-schedule-exceeded.ae`, `tests/ui/m1/w0606-partly-checked.ae`; unit tests for the forms of `E0205`, when `W0606` appears, the comparison in the report (simulator and board) and `assert`; and a build test for the summary line, the exit code and the timing lines. No existing expected output under `tests/ui` changed.

- **Two bugs sitting 154 found,** fixed after this was merged:
  - Scaling a quantity by an integer said "convert it with `as Float`", which is itself `E0205` for anything over 16 bits. The help now depends on the type (`tests/ui/types/scale-by-integer.ae`).
  - `every 0 s` was accepted, and the task was released for ever at one instant. A period, `min_interval` or deadline below 1 ns is `E0102` (`tests/ui/types/task-durations.ae`).

## Decided

- **The declared figure goes to the runtime** as a last field of the task table (`abi::Task::wcet_ns`, 8 bytes a task), rather than having `aether sim` compare `--timing` output afterwards. Then a program built with `aether build` reports it too, and the line appears at the time it happened. The risk was small: the field comes last, every platform's runtime reads the same `abi.rs`, and only the simulator uses it.
- **Like with like:** the schedule analysis adds `@wcet` and the blocking bound separately, so `@wcet` is compared with time on the processor less the time in `Adc.read`. Comparing the whole time would have accused correct programs that read the ADC. The board's times include blocking, so there the limit is `@wcet` plus the blocking bound: no false reports, but a small overrun can hide in the bound.
- **The simulator's figures come from a cost model.** A report means the model ran for longer than declared. Silence doesn't prove the `@wcet` on a real processor, and SPEC says so.
- **The report now runs programs whose tasks all have `@wcet`,** which it didn't before, except two kinds. Native programs aren't run only for this, since a run reads and writes real files. A program for a real board isn't compared with the simulator's cost model, only with times from its board.
- **`W0606` only when a system mixes the two.** One `@wcet` shows that the author wants the analysis; with none, `check` prints what it always did. One warning per system, naming every task. `sim` doesn't print it.

## Not done

- **Runtime faults in a task without `on fault`** stop the whole program, and nothing says so at compile time. Nothing was clearly good enough to build now. The options:
  1. *A warning at each operation that can fault.* Every `x + 1` would have one. No.
  2. *One warning per system that has `on fault` on some tasks and not on others,* like `W0606`. But leaving it out is often meant: three of the demo's tasks have it, and `downlink` and `uplink` don't, so the demo would warn.
  3. *A section in `aether report assumptions`* listing each task without `on fault`, with the first place it can raise `ArithmeticFault` or `ContractFault`. AIR has those checks as explicit asserts, with the provable ones left out, so they can be found by following calls from the task's body. Calls through `fn` values and `dyn` need a cautious answer. Any task with a deadline can also raise `TimingFault`, so the list is every task without a handler, and the places are the useful part. This is the one to build, and it changes the output for programs that now say "none: nothing is taken on trust", so it's the owner's call.
- **Rounding still saturates.** Whether `round()` should fault or return a `Result` is the owner's decision.
- **Estimates count blocking twice:** a task without `@wcet` uses its longest whole activation as its execution time, and the analysis adds the blocking bound again. That's pessimistic, not wrong. The new field would fix it, and would change recorded reports.
- **The board and native programs don't print the warning** as they run; a board's times reach it through `report schedule`. A simulation script can't expect it (`expect never wcet`) either.
- **The guide** was brought up to date when this was merged: the list of diagnostics, the limits and real-time pages, and the `E0205` help in the accidents page.

## Checks

- `cargo fmt --all --check`, `cargo clippy --workspace --all-targets` (no warnings), and the runtime built for its other platforms: `cargo build-os`, `build-browser` and `build-rp2040`. The RP2040 image wasn't run on a board.
- `cargo test --workspace --no-fail-fast`: 49 suites, 610 passed, 0 failed (the `.ae` tests count as one suite).
- One failure on the way that isn't from this sitting: `the_batcher_runs_and_stops_on_sigint` failed once in a full run, with a `TimingFault` at 20.853 ms on the real clock of a loaded machine. It passed in the full run before, and three times alone. Native programs don't use the simulator's scheduler, which this sitting changed.
- **The course:** chapters 1 to 8 were run again with the new compiler. Only `course/examples/02/float-cast.out` changed (the new note and help), and it's updated with the real output. In chapters 9 and 10 only `web-priority` was run.
