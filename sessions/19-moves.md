# Sitting 19: moves

The type checker finished in sitting 18, a sitting early, so its buffer (sitting 19) starts the next row of `PLAN.md`: moves, borrows, `owns`, effects, real-time rules, budgets and the schedule. That row was planned as sittings 20–27; it now starts at 19 and is split like this:

| Sitting | Work |
| --- | --- |
| **19** | **Moves (`E0301`, `E0306`), and the `aether_analysis` crate the row's checks live in** |
| 20 | Lexical borrows (`E0302`) |
| 21 | Peripheral `owns` (`E0702`), and `board` as the first system item |
| 22 | Effects and `uses` (`E0401`), and fault handlers (`E0901`) |
| 23 | Real-time rules (`E0402`, `E0504`) |
| 24 | Memory budgets and `aether report memory` |
| 25 | Schedule analysis (`E0603`) and `aether report schedule` |
| 26 | Buffer: the four demo rejections polished against their expected output |

**Goal:** a value that isn't `Copy` can't be used after it moves (SPEC 9.1), and a non-`Copy` value can't be moved out of a borrow (SPEC 9.2).

**Done when:**

- **A new crate, `aether_analysis`,** runs after type checking on programs with no type errors. It reads the AST together with the checker's expression and binding types. The driver runs it, and `E0001` stays for programs that pass.
- **What moves (SPEC 9.1):** a place (a local, a parameter, `self`, `owns`, `state`, or a field path of one, as in `r.temp`) whose type isn't `Copy` moves when it's used as a value:
  - a `let` initializer or an assignment's value;
  - a function, method or `send` argument;
  - a `return`, `break` or block value;
  - a struct, tuple or array element;
  - the receiver of a method taking `self`;
  - the operand of `?`;
  - a `match`, `if let` or `let` value whose pattern binds part of it by value.
- **What doesn't move:** borrowing (`&x`, `&var x`), reading a field to use only the field, a method receiver taken as `&self` or `&var self`, comparison operands, `let _ = x`, and the paths in `log` formats.
- **`E0301`:** using a moved place, or a place inside or containing one, as in the guide's form. The secondary label marks the move, and says "into channel `a`" for `send`. A help says how to make the type `Copy` when it's a user type.
- **Control flow:**
  - **Branches:** a place moved in one branch of an `if` or `match` counts as moved after it, unless that branch never finishes (`return`, `break`, `continue`, `raise`).
  - **Loops:** a place declared outside a loop and moved inside it is `E0301` at its use in the next iteration, unless the move is always followed by leaving the loop.
  - **Re-initialisation:** assigning to a moved place makes it usable again, and a `let` inside a loop is a new value each time round.
- **`E0306`:** moving a non-`Copy` value out of a borrow or `Owned<T>` (`r.f`, `*r`), or out of an array element. The help is to borrow it instead, or make the type `Copy`.
- **`tests/ui/m1/e0301-use-after-move`** produces its hand-written output, and its `known-bug` line goes.
- **Tests:**
  - unit tests per rule;
  - the demo has no errors.

## Done

**Built:**

- **`compiler/aether_analysis`**, a new crate. `check(program, res, types)` runs over every function, method and task body. The driver runs it only when type checking found no errors, so one mistake gives one diagnostic. `E0001` still ends a clean check, and its note now says moves are checked too.
- **`moves.rs`** walks each body in evaluation order, keeping the places that have moved:
  - A place is a local, a parameter or `self`, or a field path of one. Channels and pools never move.
  - Branches join their states. A branch that ends in `return`, `raise`, `break` or `continue` adds nothing.
  - Loop bodies are walked twice, so a move meets the next iteration's use. `break` and `continue` states are joined at the loop's exit and head.
  - `let` and pattern bindings clear their own locals, so a `let` in a loop is new each time. Assigning to a place clears it, and assigning to a field of a moved value is a use.
  - A `&var` binding passed as an argument is reborrowed, not moved.
  - Matching on a borrow never moves. Matching on a value moves it only if the pattern binds a non-`Copy` part.
- **`E0301`** has the guide's form. It says "partly moved" when a field moved and the whole is used. The label says "into channel `a`" for `send`. When a loop move meets itself, there's one label ("value moved here, in the previous iteration of the loop") rather than two on the same spot.
- **`E0306`** covers moving a non-`Copy` value out of a borrow (`r.f`, `*r`), out of `Owned<T>`, out of an array element, or out of a task's `owns` or `state`.
- **`aether_types`:** `Types::consumes` records the method calls whose method takes `self` by value, so their receivers move.
- **Tests:**
  - six unit tests in `aether_analysis/tests/moves.rs`;
  - UI test `tests/ui/moves/moves.ae`;
  - `tests/ui/m1/e0301-use-after-move` matches its hand-written output, and its `known-bug` line is gone (the renderer test's lines moved up by one);
  - UI totals: 45 passed, 7 ignored.
- **Checked:**
  - the demo has no errors;
  - no guide block panics or gets a move error.
- **Docs:**
  - SPEC 9.1 now lists what moves and what doesn't, plus fields, branches, loops, re-initialising and tasks;
  - SPEC's `E0306` row is widened;
  - the crate tables in DEVELOPING.md and CLAUDE.md are updated;
  - the PLAN check-in is written.

**Decided (the owner may want to look):**

- **Moving a task's `owns` or `state` out is `E0306`.** They're kept between activations, so a moved-out value would be gone at the next release. SPEC didn't say this before.
- **Field-level moves.** Moving `r.v` leaves `r.n` usable, as in Rust.
- **Sitting numbers.** This row now runs 19–26. The remaining `known-bug` lines still say "sittings 20-27"; they're cleared as each check lands.

**Left:** borrows (`E0302`) are next, in sitting 20. The rest of the row is split in the table above.
