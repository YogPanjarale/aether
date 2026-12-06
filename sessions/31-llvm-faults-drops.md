# Sitting 31: faults and drops

Third sitting of the LLVM row (split in `sessions/29-llvm-functions.md`). After it, every part of AIR compiles except the built-in operations that need the runtime: the commit point suggested for the row.

**Goal:** runtime checks raise, `raise` ends the activation through every caller, and `Owned` values are dropped exactly once on every way out (SPEC 8.3).

**Done when:**

- **Failed checks raise:** overflow, division by zero, shifts by the width or more, and out-of-bounds indices and slices raise `ArithmeticFault` or `ContractFault`.
- **`raise e`** records the fault value and leaves every function up to the task.
- **Each `Owned` value is dropped once** on every way out: return, raise in the function, raise in a callee, partial moves, and values inside `Option`, arrays and enums.
- **The demo compiles** to valid LLVM IR, apart from its built-in operations.

## Done

**Built:**

- **Checked arithmetic:**
  - `+ - *` use LLVM's `*.with.overflow` intrinsics.
  - `/` and `%` fail on zero and on `MIN / -1`, and divide by 1 instead so the instruction itself can't trap.
  - Shifts fail when the amount is at least the width; a negative amount counts as a large one.
- **`assert`** branches to a block that calls `aether_rt_raise` with `FAULT_ARITHMETIC` or `FAULT_CONTRACT`, then follows the unwind edge.
- **`raise`** writes the fault value to a stack slot and calls `aether_rt_raise(kind, &value, size)`. The kind is the fault type's index in the AIR module; the runtime gets a table of their names in sitting 33.
- **Unwind edges:**
  - `Cleanup(bb)` goes to AIR's cleanup block.
  - `Continue` goes to a shared block that returns `true`.
  - `resume` returns `true`.
- **Drops:**
  - `drop(place) if flag` tests the flag, then calls the type's drop function (`glue.rs`, one per type).
  - That function returns the slot with `aether_rt_owned_drop` for `Owned<T>`, after dropping what the slot holds.
  - It recurses through records, array elements, the live variant of an enum, `Option` and `Result`, and the items of a `Vec` or `Ring`, oldest first.
- **A check across every program:** `codegen_stubbed` compiles built-in operations as calls to declared stand-ins. A test runs it on the demo and on every program in `tests/ui` that passes `check`, and LLVM verifies each module.

**Tests** (in `aether_llvm/tests/run.rs`):

- each kind of failed check raises the right fault;
- a user fault's value reaches the runtime byte for byte;
- a raise two calls deep leaves both functions;
- slots are dropped on return, on a raise in the function, and on a raise in a callee;
- a returned slot isn't dropped;
- a destructuring `let` drops the fields it doesn't bind;
- `Option`, arrays and enums drop only what they hold.

**Found and fixed in AIR lowering:**

- **Drop flags were numbered among the parameters.** A parameter holding an `Owned` value got its drop flag right after it, so the next parameter was `_3` instead of `_2`. The LLVM backend then gave a wrong signature. Flags are now declared after all parameters, and the validator checks that `_1 … _n` are the parameters.

**Left:**

- **Built-ins** (sitting 32), then systems and tasks (33) and linking (34).
- **The runtime's handling of a raise** (fault log, restart or ignore) comes with the runtime row. Here the tests stand in for it.
