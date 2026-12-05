# Sitting 8: systems and tasks

**Goal:** parse `system` (SPEC 7): `board = …`, channels, pools and tasks with their headers. After this every M1 item kind parses, and `examples/obc/src/main.ae` parses.

**Done when:**

- **AST:** `ItemKind::System` with members: `Board`, `Channel`, `Pool` and `Task`. A task has attributes, a name, a release (`every T`, or `on path min_interval T`), an optional deadline and priority, `owns` and `state` clauses, an optional `on fault restart|ignore`, and a body.
- **Parser:**
  - Task headers span lines up to the body's `{` (rule 4). Struct literals are off in header expressions, so `owns adc = board.adc1 {` reads the `{` as the body.
  - `board` is accepted as a name in expressions, since `owns` expressions use it (SPEC 7.1).
  - Contextual words: `every deadline priority min_interval on fault restart ignore` (SPEC 2.2).
  - The clauses after the release may come in any order, but each at most once.
- **Errors:**
  - System items outside M1 give `E0190`: `async task`, `interrupt`, `shared`, `mode`, `initial`, `supervise`, `topic`, `link`, `bus`, `network`, `params`, and `priority background`.
  - Duplicate clauses, a missing release, and an unknown fault policy each get their own message.
- **Tests:**
  - Parser tests for every system item and header form.
  - `main.ae` parses.
  - UI tests; fuzz test.

## Done

**Built:**

- **AST:** `ItemKind::System` with `SystemMember::{Board, Channel, Pool, Task}`. `TaskDecl` holds attributes, name, `Release::{Every, On}`, deadline, priority, `owns`, `state`, `FaultPolicy` and body (boxed, because it is much larger than the other members).
- **Parser:** `parser/system.rs`.
  - Task headers use the sitting-6 header rule, so they wrap freely up to `{`.
  - Header expressions have struct literals off, and a header expression can't start with `{`, so a missing value doesn't swallow the body.
  - The clauses after the release may come in any order; `deadline`, `priority` and `on fault` at most once each.
  - `board` parses as a name in any expression.
  - The `E0001` "not implemented yet" stub for items is gone: every M1 item kind parses.
- **Errors:**
  - A missing release, `on` without `min_interval`, duplicate clauses, an unknown fault policy, and `on` without `fault`.
  - Attributes on non-task members, and unknown system items.
  - `E0190` for the system items outside M1 (SPEC 7), each with help.
  - A broken task leaves the other tasks parsed.
- **SPEC 7:** the grammar now lists the clauses as `{ task_clause }` in any order, and notes the header-expression rule and `board` as a value.
- **Tests:**
  - 7 system tests: members, 10 header forms, the header/body boundary, the demo's `main.ae`, 13 error headlines, recovery, and a 20,000-case fuzz test.
  - 2 UI tests (`ok-system`, `system-errors`).
  - `tests/ui/parse/later-items` is deleted (nothing is "later" any more), and the sitting-6 tests that used `system` as the unimplemented example were updated.

**Demo status:** `aether check` reaches "name resolution is not implemented yet" on `main.ae`, `types.ae` and `sensors.ae`. `telemetry.ae` has 3 errors, all from `mode` used as a name: the open keyword question.

**Left for later:** sitting 9 is the demo parsing end to end (after the keyword decision) and 20+ syntax-error tests overall (there are now well over that). Sitting 11 is name resolution.

**Time:** one sitting.
