# Sitting 27: patterns, loops, drops, built-ins, systems

Second sitting of the AIR row (split in `sessions/26-air-design.md`).

**Goal:** everything M1 type-checks lowers to AIR, including what raising and `Owned` values need at runtime.

**Done when:**

- **Patterns** lower: literals, ranges, constants, variants, structs, tuples, or-patterns and guards. So do `match`, `if let`, `let … else`, `while let` and destructuring `let`.
- **Loops** lower: `for` over ranges, arrays, `&array`, `&Vec`, `&Ring`, slices and `drain()`; `while … bound N`, with its value; `loop` with `break value`.
- **`?`, `raise` and `or_raise`** lower.
- **Drops:** values holding an `Owned<T>` are dropped on every path out of their scope, including a raise, so pool slots return (SPEC 8.3).
- **Built-in operations and systems** lower, and the whole demo prints.

## Done

**Built:**

- **`build/pat.rs`:**
  - **Patterns** are lowered in two steps: tests that jump to a `fail` block on a mismatch, then bindings.
  - **References:** patterns other than names look through references, and then bind references (SPEC 9.2).
  - **Or-patterns** bind on each alternative's path, into the same locals.
  - **Guards:** a guarded arm makes its bindings for the guard, but moves out of the scrutinee only once the guard passes. If the guard fails, the bindings' drop flags are cleared before the next arm, so nothing is dropped twice.
  - **`let … else`** lowers its `else` block before the bindings exist.
  - **`for` loops:**
    - over a range, they count, and an inclusive range stops at its end before stepping past it, so they can't overflow;
    - over arrays and slices, they index;
    - over `Vec` and `Ring`, they use `vec_at` and `ring_at`;
    - over `drain()`, they `try_recv` until `None`.
  - **`while … bound N`** counts its iterations and gives `true` or `false` (SPEC 6.3).
- **Drops and unwinding** (`build/mod.rs`):
  - **Drop flags:** each local whose type holds an `Owned<T>` gets one. It is cleared on entry and at the local's declaration, set when the local is initialised, and cleared when it moves.
  - **Partial moves** (a pattern binding part of a value) drop the parts that didn't move, then clear the flag.
  - **Leaving a scope** normally, or by `break`, `continue` or `return`, drops its values in reverse order.
  - **Unwinding:** every terminator that can raise has an unwind edge: calls to user functions (any can raise, if only `ArithmeticFault`), `assert` and `raise`. With values to drop, the edge goes to a cleanup block that drops them and ends in `resume`. Cleanup blocks are shared by the set of values they drop.
- **Built-in operations** (`build/call.rs`):
  - channels (`send`, `try_send`, `take`, `try_recv`) and pools (`pool_take`);
  - `Vec` and `Ring`;
  - peripherals taken from the board, `Adc.read`, `Uart.write` and the pin operations;
  - `log`, with the format split into text and placeholders, and a reference to each value;
  - `clock.now()` and `fault_log.count()`;
  - packet `encode`, `Volt.from_counts`, `T.try_from` and `T.clamp`.
  `value_in` and `round`/`floor`/`ceil` lower to arithmetic.
- **`?`** returns the `Err` or `None` after dropping what's live. **`or_raise`** raises in the `Err` branch.
- **Systems** (`build/system.rs`):
  - **Data:** each system lists its channels (element, capacity, overflow), pools (element, slots) and tasks (release, deadline, priority and rank, `@wcet`, fault policy).
  - **Each task has three functions:**
    - `setup` takes its `owns` peripherals, once;
    - `init` gives its `state`, at start and on restart;
    - `body` runs one activation with `_1: &var` the `owns` tuple and `_2: &var` the `state` tuple.
  - **Ranks:** written priorities rank `1000 + p`, and assigned ones rank `1 … n`, deadline-monotonically (SPEC 7.1).
- **Jump threading:** jumps through empty blocks are threaded, unreachable blocks are removed, and cleanup blocks are numbered last.

**Decided (the owner may want to look):**

- **The parts of a scrutinee that a pattern doesn't bind** are dropped when the arm is entered, not at the end of the `match`. Pool slots come back a little earlier than in Rust; nothing else can tell the difference in M1.
- **`Rvalue::Variant`** gives the variant's index, not its discriminant. Discriminants (`Mode.Nominal = 1`) are in the data type, for the backend's layout.
- **Built-ins never raise,** so built-in calls have no unwind edge. If one ever needs to (a future `block` with a timeout), it gets one.

**Left:** the validator, the backend interface and the review of the demo (sitting 28).
