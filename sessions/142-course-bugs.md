# Sitting 142: bugs the course found

While writing the 10-chapter course (`courses/aether-book`), the course agent found six places where the compiler doesn't do what SPEC.md says. The owner asked for them to be fixed.

## Done

- **`let x: Int8 = -128` faulted at run time.**
  - **Why:** the checker accepts the literal, but lowering read it as `0 - 128`, and 128 alone overflows an `Int8`.
  - **Fix:** a negated integer literal is now one constant (`aether_air/src/build/expr.rs`), as patterns already did.
  - **Test:** `tests/ui/run/int-min-literals.ae`, which covers `Int8`, `Int32` and `Int64` minimums.
  - **Side effect:** 11 recorded outputs moved by a few tens of simulated nanoseconds, since a negative literal no longer costs a checked subtraction. Their text is unchanged, which was checked line by line with the timestamps removed.
- **Packet fields with no integer wire type passed `check`** (SPEC 3.10). `on: Bool` crashed the build with "internal error: a packet without sizes"; `temp: Celsius` also passed.
  - **Fix:** both are now `E0203`, "needs an integer wire type", with help to write `as`.
- **A quantity field's scale wasn't checked** (SPEC 3.10).
  - A quantity field with `as` but no `per` is now `E0203`.
  - A `per` in another dimension (`Volt as UInt16 per 1 mA`) is now `E0203`, "the scale of `current` is in `mA`, but the field is a Volt".
  - **Test:** `tests/ui/types/packet-wire-types.ae` covers all four errors, next to fields that are fine.
- **Results:** full suite 593 of 594. The failure was `the_batcher_runs_and_stops_on_sigint`, which runs on the real clock: under the suite's load one activation raised `TimingFault`. It passes on its own (3 runs of 3) and is unrelated to these changes.
