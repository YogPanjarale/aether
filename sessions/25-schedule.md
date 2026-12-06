# Sitting 25: schedule analysis and `aether report schedule`

Seventh sitting of the analysis row (split in `sessions/19-moves.md`).

**Goal:** demo rejection 4 (SPEC 10.2). Response-time analysis finds tasks that can miss their deadlines (`E0603`), and `aether report schedule` prints (SPEC 12.3).

**Done when:**

- **Response time:** `R = C + S + Σ ⌈R / Tⱼ⌉ · (Cⱼ + Sⱼ)` over the tasks with a priority at least as high, iterated in whole nanoseconds. `S` is each task's blocking bound from sitting 23.
- **`E0603`:** `R > D`, in the guide's form, with a note that breaks `R` down.
- **`aether report schedule`** matches `tests/ui/m1/report-schedule.stdout`, and `e0603-deadline-miss` matches its `.stderr`. Both `known-bug` lines go.
- **`E0001` is retired** once `aether check` runs every analysis SPEC 11 asks of it.
- **Tests:** unit tests, and the demo passes `aether check`.

## Done

**Built:**

- **`aether_analysis/src/schedule.rs`:**
  - **Task data:** period (or `min_interval`), deadline (default: the period), `@wcet`, and the blocking bound.
  - **Priorities:** written ones are used as given. Tasks without one get deadline-monotonic ranks below every written priority, ties by declaration order (SPEC 7.1).
  - **The iteration** stops when `R` settles, or when it passes the period, reported as "more than T".
  - **What's analysed:** a task without `@wcet`, with unbounded blocking, or with an unanalysed task of at least its priority isn't analysed.
- **`E0603`:**
  - The primary label is on `deadline …` in the header. Without a written deadline it's on `every …` ("(the period)") or `min_interval …`.
  - The note's table has a row for own execution (with the `@wcet` location), own blocking (`uses block(t)`), and each interfering task ("higher priority" or "same priority", with its number of releases).
  - The help asks to relax the deadline to at least `R`. When `R` passes the period, it asks to reduce execution times instead.
- **The schedule report** (SPEC 12.3):
  - rows by priority, with `auto` for assigned priorities and `≥ T` for sporadic periods;
  - `?` for anything not analysed;
  - utilisation over analysed tasks, ending in "all deadlines met" or "N tasks not analysed";
  - an assumptions table.
- **The driver:** `aether report memory` and `aether report schedule` share one path, and print nothing on errors.
- **`E0001` retired:** `aether check` succeeds with exit code 0 on a program without errors.
  - The `check/not-implemented` UI test is replaced by `check/clean-system` (check-pass).
  - `lex/all-literals` is now check-pass.
  - The VS Code README no longer describes `E0001` as current.
- **Tests:**
  - `aether_analysis/tests/schedule.rs` (deadlines, the period label, "more than", equal priorities, own blocking, the report, `auto` priorities, sporadic tasks, unanalysed tasks);
  - `e0603` and `report-schedule` match their hand-written output (only line numbers moved, when `known-bug` went);
  - the renderer test's lines moved up by one;
  - UI totals: 56 passed, 1 ignored (the `run-pass` test, which waits for the backend).
- **Checked:**
  - **The demo passes `aether check` (exit 0), and both reports print for it.** Every response is within its deadline, and utilisation is 3.8 %.
  - The same six guide blocks pass `check`, now outright. No guide block panics in `check` or either report.
- **Docs:**
  - SPEC 10.2 (priorities, labels, "more than", same priority), 12.3 (`auto`), and the `E0001` row;
  - DEVELOPING.md and CLAUDE.md crate lists;
  - the VS Code README;
  - the PLAN check-in.

**Decided (the owner may want to look):**

- **The report shows assigned priorities as `auto`.** It doesn't show the computed rank, because an assigned priority has no number the user wrote.
- **A task with unbounded blocking isn't analysed** in the schedule. `E0402` already rejects the program, so this only matters for the report on a program with errors, and that report never prints.

**Milestone:** all four demo rejections fire, both reports print, and no `known-bug` tests remain. The analysis row is done, two sittings ahead of the original plan. Sitting 26 was planned as its buffer, so the AIR row can start there.
