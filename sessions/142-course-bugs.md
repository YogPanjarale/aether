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
- **`{c:?}` on a Char printed `A`** (SPEC 9.4 says `{:?}` follows Rust). It now prints `'A'`; `{c}` still prints `A`.
- **`{s:?}` on a slice printed `()`.** The debug printer had no case for a slice behind a reference. It now prints the elements, `[3, 5]`, and `[]` when empty. No recorded output changed.
  - **Test:** `tests/ui/run/debug-chars-slices.ae`.
- **E0703 was never reported** (SPEC 3.8). The device layout checks are now in `aether_types/src/lower.rs`, `device_layout`:
  - offsets unique and aligned to the register's size;
  - fields inside their register;
  - fields that don't overlap;
  - no field with more access than its register.
  - **Limits:** offsets and bits written as literals are checked; those written with constants aren't yet. For access, only unambiguous excess is flagged: a writable field in a `read` register, or a readable field in a `write_only` one. The meaning of plain `write` against the others isn't spelled out in SPEC, so it isn't judged.
  - The OBC demo and the four Shrike programs still pass.
  - **Test:** `tests/ui/types/device-layout.ae`, with five errors and a well-formed register.
- **Results:**
  - First commit: 593 of 594. The failure was `the_batcher_runs_and_stops_on_sigint`, which runs on the real clock: under the suite's load one activation raised `TimingFault`. It passes on its own (3 runs of 3) and is unrelated to these changes.
  - With every fix: 596 passed, and fmt and clippy are clean.

## Left

- **The course's minor notes:** `collect_bounded`'s error prints as `Err(30)`, and `report size` calls a single-file module `main.wasm`.
- **E0703 on offsets and bits written with constants.**
- **The course** (`courses/aether-book`) still lists these six as known issues. Its examples and pages need rebuilding with this compiler, through its `src/run_examples.py` and `src/build.py`.
