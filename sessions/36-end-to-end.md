# Sitting 36: end-to-end tests

Eighth sitting of the LLVM row. Done in the same session as 35 and 37.

**Goal:** programs that exercise the whole compiler run with the expected output, in debug and release builds.

## Done

**Built:**

- **Release builds in every `run-pass` test:** the runner builds and runs each test twice, plain and `--release`, and the outputs must match. That makes sitting 34's hand check automatic.
- **New `run-pass` tests** (11 in `tests/ui/run/` now). Each expected output was checked by hand before blessing.
  - `language`: integer division and remainder (truncating), `for` with `continue` and `break`, struct methods with `&self` and `&var self`, derived `==`, enums with payloads and a guarded `match`, `?`, `if let`, `let … else`, slices of arrays, quantity arithmetic (V × A = W, °C + K), `value_in`, `clamp` and `try_from`.
  - `runtime_checks`: division by zero and overflow raise `ArithmeticFault`; an index past the end, a slice past the end and an index past a slice's end raise `ContractFault`. `on fault ignore` carries on, and the task's state survives.
  - `partial_moves`: a field moved out of a struct, then put back, with the other field still in use. It found the bug fixed in sitting 37.
- **JIT test** `a_field_moved_out_leaves_the_rest_usable`: a move on one branch only, a nested field, replacing the whole value after a partial move, and a field moved out and back in a loop. Each slot must be dropped exactly once.

**Found:**

- **A use-after-free with partial moves** (fixed in 37). Moving `p.a` out dropped `p.b` at once, though the program went on to use `p.b`. Its slot was reused by the next `take`, so `p.b.n` read 3 instead of 2. `p.a` put back was never dropped, so the pool ran dry after two activations. The AIR row had flagged the reinitialisation half of this as a known gap.
- **Two things the test programs couldn't do,** both as SPEC says: M1 can't read a `@repr` enum's value outside packets, and slices have no `len()`. Not bugs; noted here for the owner.
