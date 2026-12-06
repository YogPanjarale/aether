# Sitting 24: memory budgets and `aether report memory`

Sixth sitting of the analysis row (split in `sessions/19-moves.md`).

**Goal:** SPEC 10.1 and 12.4. Static and pool memory are checked against `@budget` (`E0505`, `E0502`), and `aether report memory` prints.

**Done when:**

- **Sizes and alignments** for every type in SPEC 4, with enum layout decided.
- **`E0502` and `E0505`:** the label is at the largest contributor, with a note listing every contributor.
- **`aether report memory`** matches `tests/ui/m1/report-memory.stdout`, and its `known-bug` line goes.
- **Tests:** unit tests and a UI test.

## Done

Done across two sessions; the first stopped at its usage limit with the report working but the errors untested.

**Built:**

- **`aether_analysis/src/layout.rs`:**
  - sizes and alignments (SPEC 4);
  - sizes printed as reports need them (`N B`, then KiB or MiB with one decimal);
  - the report table formatter (SPEC 12.2).
- **`aether_analysis/src/memory.rs`:**
  - each system's pools (slots, slot size, bitmap) and static parts (channels, and each task's `state` laid out as a struct);
  - `E0502` and `E0505`: a primary label at the largest contributor, a secondary label at `@budget`, a note with the total, the budget and a table of contributors, and a help;
  - when the total and the budget round to the same text ("1.0 KiB over 1.0 KiB"), the note gives exact bytes.
- **`aether_analysis::memory_report`**, and `aether report memory` in the driver. The report prints only when the check finds no errors, one report per system.
- **Tests:**
  - unit tests in `layout.rs` (formatting, records, tables);
  - `aether_analysis/tests/memory.rs` (sizes of each kind of type, empty sections, budgets at and over the limit);
  - UI test `tests/ui/memory/over-budget.ae`;
  - `tests/ui/m1/report-memory` matches its expected output, and its `known-bug` line is gone.
- **Docs:**
  - SPEC 4 (enum, `Vec`/`Ring` and peripheral layout) and 10.1 (the form of `E0502` and `E0505`);
  - the PLAN check-in.

**Decided (the owner may want to look):**

- **Enum layout:** a tag (the `@repr` type, or `UInt8`) followed by the largest payload. SPEC 4 only said "tag + payload". This sets the size of `Option`, `Result` and user enums in the reports.
- **`Vec` and `Ring` align to 8.** Their 8-byte length makes them 8-aligned, so N × size(T) + 8 rounds up to a multiple of 8.

**Left:** sitting 25, the schedule analysis (`E0603`) and `aether report schedule`.
