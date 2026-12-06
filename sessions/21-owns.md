# Sitting 21: peripheral ownership

Third sitting of the analysis row (split in `sessions/19-moves.md`).

**Goal:** each peripheral is owned by one task (SPEC 9.3), and a system's `board` is where SPEC 7.1 says it must be. This is demo rejection 1.

**Done when:**

- **`E0702`:** taking a `board` path that was already taken, or a path and its parent, is an error. Paths are compared across every `owns` in the system, in task declaration order. The secondary label is on the first `owns`.
- **What "taken" means:** a path is taken when an `owns` initializer moves it, by itself, as an argument, or as the receiver of a method taking `self`. A receiver borrowed for a call isn't taken.
- **`tests/ui/m1/e0702-peripheral-owned-twice`** produces its hand-written output, and its `known-bug` line goes.
- **`board` placement:** `board = SimSat.take()` must be the first system item, given once. `owns` using `board` in a system without one is an error. SPEC had no code for these, so a new one is added: `E0704`.
- **Tests:**
  - unit tests;
  - UI tests;
  - the demo has no errors.

## Done

**Built:**

- **`aether_analysis/src/owns.rs`:** `E0702`.
  - It walks each `owns` initializer for `board.…` paths, and records one as taken when it's moved. Borrows, `&self`/`&var self` receivers, operands and indices aren't taken.
  - It reports a repeated path, a path inside one already taken ("already owned, as part of `board.pins`"), and a path containing one already taken ("already partly owned", labelled "taken whole by task `t`").
  - The help names the peripheral by its type: the pin, the ADC, the UART, the pins.
- **The resolver (`resolve.rs`):** `E0704`.
  - "`board` must be the first item of a system";
  - "a system has one `board`", with a secondary label at the first;
  - "this system has no `board`" at the first use of `board` in an `owns`, reported once per system.
- **`storage.rs`:** a borrow kept in `owns` now says "a task's `owns`", not "a task's `state`".
- **The driver:** the `E0001` note now says the peripheral checks run, and that effects, real-time rules, budgets and the schedule come from sitting 22.
- **Tests:**
  - `aether_analysis/tests/owns.rs` (three tests);
  - three `E0704` cases in `aether_resolve/tests/resolve.rs`;
  - the renderer test's lines for `e0702` moved up by one;
  - UI tests `tests/ui/moves/owns.ae` and `tests/ui/resolve/board-placement.ae`;
  - UI totals: 49 passed, 6 ignored.
- **Checked:**
  - demo rejection 1 matches its expected output (the only change is the line numbers, after removing `known-bug`);
  - the demo has no errors;
  - no guide block panics or gets `E0702`/`E0704`.
- **Docs:**
  - SPEC 7.1 (`E0704`), 9.3 (what counts, messages), and the new `E0704` row in section 14;
  - DEVELOPING.md and CLAUDE.md crate lists;
  - PLAN check-in, with the count of sittings left.

**Decided (the owner may want to look):**

- **A new code, `E0704`, for `board` placement.** It follows `E0703` (malformed device) in the hardware family. A second `board` uses it rather than `E0113`, so every `board` rule has one code.
- **One task taking the same path twice is `E0702` too,** with "taken again by task `t`" naming the same task.
- **The UI tests for moves, borrows and `owns` share `tests/ui/moves/`.** Renaming it to `ownership/` would be tidier; it's left for the owner.

**Left:** sitting 22 is effects and `uses` (`E0401`), and fault handlers (`E0901`).
