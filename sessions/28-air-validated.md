# Sitting 28: the validator, the backend interface, the demo's AIR

Third and last sitting of the AIR row (split in `sessions/26-air-design.md`).

**Goal:** the row's milestone, "AIR dump of the demo is correct" (`PLAN.md`), and the backend interface the LLVM row builds on.

**Done when:**

- **A validator** finds malformed AIR: places that don't fit their types, mismatched assignments and calls, and broken control flow.
- **The backend interface** exists, and the driver can only reach a backend through a step that validates first.
- **The demo's AIR** is reviewed against the source, function by function, and recorded as a test.
- **Every program that passes `check`** in the tests and the guide lowers to valid AIR.

## Done

**Built:**

- **`validate.rs`** checks, for every function:
  - every place fits its local's type, and indices are `usize`;
  - assignments, aggregates and variant payloads have matching types, and `Variant` and `Len` are only taken of the right types;
  - calls to user functions have the right number and types of arguments and result;
  - `if` and `assert` conditions are `bool`, switches are on integers, and only faults are raised;
  - jump targets exist; normal edges never go to cleanup blocks, and unwind edges always do; cleanup blocks end in `resume`.
  `aether debug air` reports any problem as an internal error and exits 1.
- **`backend.rs`:**
  - **The trait:** `Backend` has a name, the targets it supports (`SimSat`, `Wasm32`, `Host`), and `build(request) -> Output`.
  - **The request** carries the module, the target, the optimisation level and the output directory. The output lists object files and each function's stack frame size, for the memory report.
  - **`backend::build`** validates the module and checks the target before calling the backend.
- **Coercion:** a `&[T; N]` passed or assigned where `&[T]` is wanted becomes an explicit `&(*r)[0..N]`, in assignments and in arguments to user functions, `Uart.write` and `encode`.
- **Tests:**
  - `aether_air/tests/lower.rs`:
    - the demo's AIR against the recorded `aether_air/tests/obc.air`;
    - checks left out when an index is proven in bounds, and never generated for floats;
    - a raise's cleanup block drops the `Owned` binding;
    - task ranks;
    - the validator's messages;
    - a test backend that gets valid modules and only its own targets.
  - **UI tests `tests/ui/air/`:**
    - `arith`: integer, float and duration arithmetic, casts, indexing, slices and conversions;
    - `flow`: patterns, `match`, loops and `?`;
    - `drops`: `Owned` values, guards, raising, methods, peripherals and `log`;
    - `more`: `Vec`, `Ring`, packets, the ADC and UART, and matching through references.
  - UI totals: 60 passed, 1 ignored (`run-pass`, which waits for the backend).
- **Checked:**
  - **The demo's AIR was reviewed function by function** against the source:
    - every check, call and argument order;
    - every drop: each frame is dropped at the end of its `downlink` iteration, and the `Err(Full(frame))` from a rejected `send` is dropped too;
    - every unwind path: `Encode` raised after `frame_pool.take` drops the frame, so its slot returns.
  - All 16 programs in the tests and the guide that pass `check` lower to valid AIR.
- **Docs:**
  - DEVELOPING.md: a section on AIR, the crate table, and `//@ debug: air`;
  - CLAUDE.md's crate list;
  - SPEC 11 (`aether build` from sitting 29);
  - the runner's documentation;
  - the PLAN check-in.

**Found in review and fixed:**

- **Constant patterns** (`ZERO => …`) matched every value: the constant's type isn't recorded at the pattern, so no comparison was made. They now take the matched value's type.
- **`board.pins.pa5.into_output()`** in an `owns` was lowered as a variant constructor, because a board path isn't a value. The validator caught it.
- **`let … else`:** the `else` path dropped a binding whose drop flag was never set, because the bindings were declared before the `else` block was lowered. Now the `else` block is lowered first, and every drop flag is also cleared on entry, so no path can read an unset flag.
- **An array reference passed as a slice** (`&var [u8; 32]` to `encode`) had no explicit conversion.
- **Redundant slice checks:** `0 <= hi` and `len <= len` were checked; they no longer are.

**Left for the LLVM row (sittings 29–37):**

- **Unwinding:** how a backend implements unwind edges (landing pads, or a status flag on every call) is the first decision there.
- **Equality on data types:** `==` on structs and enums is `eq` on aggregate operands in AIR, and the backend must compare field by field (SPEC 5.6).
- **Reinitialising one field** of a value whose drop flag was cleared by a partial move doesn't set the flag again, so that field would leak its slot. No M1 program in the tests does this; if one does, the fix is a flag per field.
- **The validator** doesn't check argument types for built-in operations beyond the two coercions above.

**Pace:** the AIR row (planned 28–30) is done as 26–28, so M1 stays two sittings ahead. The LLVM row starts at sitting 29.
