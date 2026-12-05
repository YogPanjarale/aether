# Sitting 18: derives, unused values, attributes, and polish

Sittings 14–17 type-checked the whole demo. What's left of the type checker is the rules that depend on `@derive`, unused values, and the attributes, which nothing checks yet. This is the last planned type-checker sitting; sitting 19 is the buffer. (The split of sittings 14–19 is in `sessions/14-function-bodies.md`.)

**Goal:** the type checker covers every type rule in SPEC.md, and the demo still has no errors.

**Done when:**

- **Attributes (SPEC 3.11):**
  - Each attribute is checked against the item it's on: `@profile` and `@budget` on a system, `@wcet` on a task, `@derive` on a struct or enum, `@repr` and `@fault` on an enum, and `@ccsds` on a packet. Anywhere else is `E0115`, and so is the same attribute given twice.
  - An unknown attribute is `E0190`.
  - `@profile(realtime)` is required on a system. A system without it is `E0115` (whose description now covers a missing attribute), and other profiles are `E0190`.
- **`@derive` (SPEC 5.6):**
  - Its arguments are `Copy`, `Eq` and `Debug`; anything else is `E0190`.
  - **Rules for each field (struct fields and enum payloads):**
    - **`Copy`** needs every field to be `Copy`. Otherwise it's `E0304`, naming the field and its type.
    - **`Eq` and `Debug`** need every field to support them in the same way. That's also `E0304`, whose description is widened to cover any derive.
  - **What supports what:**
    - **Built-in types:** numbers, quantities, `Bool`, `Char`, `Instant` and range types support all three.
    - **Containers:** tuples, arrays, options, results and `Full` support whatever their parts support.
    - **Borrows:** a `&T` is `Copy`, and is `Eq` or `Debug` if `T` is.
    - **Errors:** the SimSat error enums, `RangeError` and `EncodeError` support all three.
    - **Never `Copy`:** peripherals, channels and their endpoints, pools, `Owned`, `Vec` and `Ring`, as SPEC 5.6 says.
- **Uses of derives:**
  - `==` and `!=` need `Eq` (`E0201`, with help to add `@derive(Eq)`).
  - `{x:?}` in a `log` format needs `Debug` (`E0201`).
  - `Vec.get` needs a `Copy` element (`E0201`, with help to iterate instead).
- **Unused values (SPEC 6.1):**
  - An expression statement whose value isn't `()` or `!` is `E0206`, with help to use it or write `let _ = …`.
  - This includes the last expression of a block whose value isn't used, such as a unit function's body, a loop body, or a branch or `match` arm in statement position.
  - A `Result` gets a note that it may hold an error.
- **Polish:**
  - `E0602`'s note says where the channel is declared ("at file:line"), so `tests/ui/m1/e0602-wrong-message-type` produces its hand-written output, and its `known-bug` line goes.
  - The `E0001` note names what's left: moves, borrows, effects and the analyses (sittings 20–27).
- **Tests:**
  - unit tests per rule;
  - UI tests for `E0206`, `E0304` and `E0115`;
  - the demo still has no errors.

## Done

**Built:**

- **`aether_types/src/attrs.rs`:**
  - checks where each attribute goes, that it's given once, and that every system has `@profile(realtime)`;
  - collects each struct's and enum's derives into `Types::derives`;
  - `supports(type, Copy | Eq | Debug)`;
  - checks every field and payload against its type's derives (`E0304`).

  `analyse` runs it after lowering. An attribute mistake doesn't stop constant evaluation or type checking, so it doesn't hide other errors.
- **Uses of derives in the checker:** a shared `require` check gives the same `E0201` shape for `==`/`!=` (`Eq`), `{x:?}` (`Debug`) and `Vec.get` (`Copy`). The help is "add `@derive(Eq)` to `M`" for user types; otherwise a note says which part fails.
- **Unused values:** `E0206` on expression statements, and on the last expression of a block whose value isn't used. That covers unit function bodies, loop bodies, and branches and `match` arms in statement position. `if`, `match`, blocks and loops are skipped themselves, since their parts are checked. A `Result` gets a note that it may hold an error.
- **Polish:** `E0602`'s note ends with where the channel is declared (" at file:line").

**Rules implemented:** everything listed in the brief.

**Decisions:**

- **`E0304` covers every derive:** `Eq` and `Debug` need their fields to support them, like `Copy`. The SPEC 14 description now says "A derive on a type with a field that doesn't support it".
- **A missing `@profile` is `E0115`,** whose description now covers a required attribute that's missing.
- **What supports which derive** is now written in SPEC 5.6. In particular, peripherals aren't `Debug`, so `{adc:?}` is an error.
- **Recorded in SPEC:** 3.11 (attribute errors), 5.6 (support and uses), 6.1 (block tails), 14 (`E0115`, `E0304`).

**Tests:**

- **`aether_types/tests/check.rs`:** four new tests: attributes, derives, uses of derives, unused values. `log_formats` now formats `{n:?}` instead of `{adc:?}`.
- **New UI test:** `tests/ui/types/derives.ae`, with `E0115`, `E0304` (twice), `E0206` and `==` without `Eq`.
- **Expected output updated:**
  - **The m1 `e0602` program** produces its hand-written output, and its `known-bug` line is gone. The `.stderr` and the renderer test in `aether_diag/tests/m1_examples.rs` moved up a line to match, as the `e0203` ones did in sitting 14.
  - **`check/not-implemented.ae` and `types/type-errors.ae`** gained `@profile(realtime)` so they test what they're meant to.
  - **`types/tasks.stderr`** gained the declaration location.
  - **The E0001 note** in `check/not-implemented.stderr` and `lex/all-literals.stderr` was updated.
- **Demo and guide:**
  - The demo has no errors.
  - All 190 guide code blocks ran without panics, with no new errors. Six of them pass every check, and none of those trips the new rules.

**Different from the brief:** none.

**Left for later (sittings 20–27):**

- moves and borrows (`E0301`, `E0302`, `E0306`);
- `owns` (`E0702`), and `board` as the first system item;
- effects and `uses` (`E0401`, `E0402`), and `on fault` being required (`E0901`);
- real-time rules (`E0504`);
- budgets and schedule analysis, with their reports.

**Time:** one sitting. The type checker took sittings 12–18, so sitting 19, its buffer, is free.
