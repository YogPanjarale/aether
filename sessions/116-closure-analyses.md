# Sitting 116: the analyses for closures

The 0.0.x row, sitting 2 of about 10, and the second of three on closures.

**Goal:** closures are as safe as the rest of the language. Captures are borrows to the moves and borrow pass. Effects, the real-time rules and the stack measure see what closures and function values do. Closures build for the board.

**Done when:**
- moving or changing a variable while a closure that uses it is live is an error, with a label at the closure;
- a task that blocks, raises or loops through a closure gets the same errors as without one;
- the stack a closure uses is counted in its task's;
- `cargo test` passes.

## Done

- **Moves and borrows (`moves.rs`, `moves/borrows.rs`):**
  - **Walking a closure:** a closure's body is walked like a function's, with its own moves, loops and borrows. The uses of places declared outside it are recorded as for a `par` body: the place, whether it changes it (`Assign`, `Exclusive` or `Move`), and where. Nested closures pass their uses on to the closure around them.
  - **The closure's borrows:** writing the closure then borrows each captured variable whole (the environment holds a borrow of it), exclusively if it's changed. The borrow is checked against live ones (`conflict`, split out of `access`) and stays live like any other: for the call as an argument, until the end of the block when bound with `let`.
  - **The secondary label** for these is "this closure borrows `n`; the borrow lasts until the end of the block".
  - **Moves inside a body:** moving a captured variable is `E0306` ("cannot move `b` out of a closure"), with a note that the closure may be called more than once. A use of a captured variable that's already moved is `E0301`.
  - **Returning a borrow:** a closure returning one (`|| &xs[0]`) is `E0190`, like a function. What it borrows could otherwise be moved while the result lives on.
- **Effects (`effects.rs`):**
  - **Where they count:** a closure's body counts where the closure is written, and a function named as a value where it's named (through `callee`, so recursion through a value is `E0503`).
  - **What carries over:** `hw`, faults, allocations and loops without a bound, as they are. Bounded blocking becomes unbounded, with the origin "a closure that blocks (up to 50 us each call)" and a note on why.
  - A call through a value adds nothing more.
  - The callee of a direct call isn't walked as a value, so a call isn't counted twice.
- **Storage (`storage.rs`):** a channel, pool, task `state` or `owns` whose type holds a function value is `E0190`, since effects are counted in the task body that makes the value. Struct and enum fields are looked into.
- **Stack (`aether_llvm/src/stack.rs`):**
  - **Which functions:** AIR's `Rvalue::Closure`s say which functions are used as values, and whether each captures (`stack::scoped`). Other functions whose address is taken (task and `par` bodies) are called only by the runtime.
  - **Where a value can go:** a call through a value of an LLVM function type may reach:
    - functions of that type used as values without capturing;
    - capturing closures of that type written by a function on the current call path (found from the instructions using the closure's address), unless already running on the path.
  - The depth is worked out per function and set of live closures, and memoised. A cycle is reported with its path. Only functions kept as values can make one, and the front end rejects recursion through them.
- **Tests:**
  - **Moves:** `tests/ui/moves/closures.ae` has seven errors, and a function whose borrows end correctly.
  - **Effects:** `tests/ui/effects/closures.ae` covers `E0402`, `E0901`, `E0504` and `E0401` through closures and a function value.
  - **Storage:** `tests/ui/types/closure-storage.ae` has a channel of a struct with a `fn` field.
  - **Run:** the nested closures in `tests/ui/run/closures.ae` are in their own block now, as the borrow rules need.
  - **Board:** `tests/ui/boards/generics.ae` passes a closure to `times`, and builds for the RP2040 with its stack measured.
- **Docs:**
  - **SPEC F.9:** borrows, effects, storage and stack.
  - **The guide (`basics/functions.md`):** the TODO box now covers only iterator adapters and `modify`, and there's an `each(&readings, |r| ...)` example, which runs.
  - **`README.md`:** closures are under what works, and iterator adapters stay on the TODO list.
  - **PLAN:** the check-in.

## Decided

- **A closure borrows each variable whole,** not field by field. Its environment holds a borrow of the whole variable, so that's what the borrow checker must see.
- **Effects are counted where a closure is written.** A capturing closure can't outlive the call that writes it, so this is sound for capturing closures. For function values it's sound as long as they can't reach another task's body, hence the storage rule.
- **Blocking in a closure has no bound.** Nothing says how many times it's called. A program that needs bounded blocking blocks outside the closure.
- **The stack measure uses the borrow rules:**
  - A capturing closure runs only while its writer does, so only calls below the writer can reach it.
  - It can't be re-entered: it can't capture the variable it's bound to, and a closure's type can't name itself.
  - So closures of one type passed to the same function at two depths (`each(3, |i| each(i, |j| ...))`) don't make a cycle.
- **Matching function types in LLVM** is by the LLVM function type. It may let a call reach more closures than it really can (different Aether types with the same LLVM type), which only makes the bound larger.

## Not done

- **Hardware:** closures are built for the RP2040 and their stacks measured, but not run on the board in this sitting; there's no board attached here.
- **Not in the language yet:**
  - generic functions as values;
  - `fn` values in constants (`E0131`);
  - function values in channels, pools, `state` and `owns` (`E0190`).
- **Blocking with a bound** inside a closure can't be counted with its bound.
