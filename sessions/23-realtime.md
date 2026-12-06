# Sitting 23: real-time rules

Fifth sitting of the analysis row (split in `sessions/19-moves.md`).

**Goal:** demo rejection 2 (SPEC 8.2). A real-time task must not block without a bound (`E0402`), or loop without a bound (`E0504`), in its body or in anything it calls.

**Done when:**

- **`E0402`:** a task body that blocks without a bound. If the blocking is directly in the body, the error points at the operation and names it. If it comes through a call, it points at the call and gives the path to the blocking operation.
- **`E0504`:** a `loop`, or a `while` without `bound`, in the body or in anything it calls. The error points at the loop, or at the call with the path to the loop.
- **Both demo programs** (`tests/ui/m1/e0402-blocking-call` and `e0504-unbounded-loop`) produce their hand-written output, and their `known-bug` lines go.
- **The schedule analysis's input:** each task's total blocking bound is available to sitting 25.
- **Tests:**
  - unit tests;
  - a UI test;
  - the demo has no errors.

## Done

**Built:**

- **`E0402` and `E0504`** come out of sitting 22's summaries (`effects.rs`). The task's summary covers its body and everything the body calls.
  - Each place where blocking or a loop comes from records the call in the task body and the functions on the way, for the label and the note.
  - Blocking that's unbounded only because it's inside an endless loop is reported once, as `E0504`. A real unbounded block anywhere else in the same task still gives `E0402`.
  - A `for` without a known bound around bounded blocking gives `E0402` at its `for` keyword, with a help to loop over something with a known size or use `while … bound N`.
  - The `E0504` help depends on the task: "a periodic task already repeats" for `every`, "a sporadic task runs again for each message" for `on … min_interval`, and "give the loop a bound" through a call.
  - Functions that no task calls aren't checked against these rules.
- **`aether_analysis::task_blocking`** gives each task's total blocking bound in nanoseconds (`None` when it has no bound), keyed like `TaskConsts`. Sitting 25 uses it for the "own blocking" row of `E0603`.
- **The `E0001` note** now says budgets and the schedule come from sitting 24.
- **Tests:**
  - `aether_analysis/tests/realtime.rs` (five tests, including `task_blocking`);
  - UI test `tests/ui/effects/effects.ae` (`E0401` with a too-small bound, `E0901`, `E0504` through a call, and `E0402` after an endless loop);
  - `e0402` and `e0504` match their hand-written output (only their line numbers moved, when `known-bug` went);
  - the renderer test's lines moved up by one;
  - UI totals: 52 passed, 4 ignored (`e0603`, `report-memory` and `report-schedule` are still marked `known-bug`, and the `run-pass` test waits for the backend).
- **Checked:**
  - the demo has no errors;
  - no guide block panics or gets an effect or real-time error.
- **Docs:**
  - SPEC 8.1 (`E0401`'s form, calls, branches, the checks on `uses`), 8.2 (`E0402` through calls, `E0402` together with `E0504`, functions no task calls) and 8.3 (`E0901`'s form);
  - DEVELOPING.md and CLAUDE.md crate lists;
  - PLAN check-ins for sittings 22 and 23.

**Pace:** the real-time rules came almost free from sitting 22's summaries, so this sitting was light. It went into tests and the input for the schedule analysis. M1 stays one sitting ahead; PLAN isn't shortened, as sitting 25 (the schedule) is the heaviest of the row.

**Found, not changed (the owner may want to decide):** `for ch in 0..4 { adc.read(ch) }` is rejected with `E0802`. SPEC 5.4's known intervals don't include a `for` variable over a constant range, so `ch` counts as any `UInt8` rather than `0..3`. Adding loop variables to SPEC 5.4 would accept it. It's a small change in the type checker, but it changes the language, so it's left for the owner.

**Left:** sitting 24, memory budgets (`E0505`) and `aether report memory`.
