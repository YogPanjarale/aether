# Sitting 121: borrowed trait objects

The 0.0.x row, sitting 7 of about 9.

**Goal:**
- `dyn Trait` behind references, calling each type's implementation through a vtable, on the simulator, the board and the browser;
- also the small fix left from sitting 114: `{c:?}` on a quantity printed no unit.

**Done when:**
- `&dyn Shape` and `&var dyn Shape` run, reaching overrides and defaults;
- methods a vtable can't hold are errors;
- the board's stack measure counts `dyn` calls;
- `cargo test` passes.

## Done

- **Syntax:** `dyn Name` is a type (`TypeKind::Dyn`). The resolver resolves the name as a trait, as `impl` does (`E0111` otherwise).
- **Types:**
  - **`Ty::Dyn(trait)`:** only behind a reference. Elsewhere it's `E0201`, with a help to borrow it. It's 16 bytes behind a reference in the memory analysis, and supports no built-in trait.
  - **Coercion:** `&T` where `&dyn Trait` is wanted holds if `T` implements the trait, or is a parameter bounded by it. `&var T` becomes `&dyn` or `&var dyn`. Otherwise it's `E0201`, with a help to write the `impl` or add the bound.
  - **Calls:** method lookup on `dyn Trait` finds the trait's methods, and `dyn Trait` counts as implementing its trait. `traits::dispatchable` decides which methods a vtable holds: `&self` or `&var self`, not async, and nothing generic or `Self` in the rest of the signature. Calling another through `dyn` is `E0204`, with a note and a help.
- **AIR:**
  - **Types and values:** `Ty::Dyn(trait name)`. `Rvalue::DynRef { mutable, place, vtable }` makes the fat reference, and `Callee::Dyn(slot)` calls through it.
  - **Vtables:** `Module::vtables` holds each type's methods in the trait's order, each the type's own or the trait's default for that type, both as instances.
  - **Coercion:** `assign`'s `unsize` and argument `coerce` turn `&T` into `DynRef` where `&dyn` is wanted.
  - **Calls:** a call of a trait method whose `Self` is `dyn` becomes `Callee::Dyn` with the method's slot.
  - **Also:** the dump, validator and async frames handle the new forms.
- **LLVM:**
  - **References:** `&dyn` is `{ ptr, ptr }`. Each vtable is a private constant array of function addresses.
  - **Calls:** `call_dyn` loads the method from the vtable and calls it with the data pointer as `self`. Its LLVM type comes from any vtable of the trait, since every implementation's is the same; with no vtable at all, the call is unreachable.
  - **Debug info:** describes `&dyn` as `{ data, vtable }`.
  - **Stack (`stack.rs`):** vtable methods are counted among the values indirect calls can reach.
- **The quantity fix:** a top-level `{c:?}` on a quantity uses the quantity format, and AIR's struct fields now carry their unit (`Field::unit`), so `{x:?}` prints `Reading { temp: 21.5 °C, after: 1.5 s }`. `run/log_values` has the case, and `run/uplink`'s expected output now shows `3.3 V`.
- **Tests:**
  - **Run:** `run/trait-objects` covers defaults, overrides, `&var dyn` changing the value, a binding, and a generic struct's `impl`.
  - **Errors:**
    - `types/trait-objects`: methods a vtable can't hold, `{s:?}`, a type without the `impl`, and `&` where `&var dyn` is wanted;
    - `types/dyn-unsized`;
    - `resolve/dyn`.
  - **Board and browser:** `boards/generics` calls a `&var dyn Tick` (built for the board with its stack measured), and `browser/generics` calls a `&dyn Count`, with `build.rs` checking "dyn 7" from Node.
- **Docs:**
  - **SPEC:** new F.12, F.5's "not yet", 9.4's quantity printing, and the `E0204` row.
  - **The guide:** `basics/traits-and-generics.md` has an example, with the TODO box now about owned trait objects; `performance/allocators.md` and `appendix/coming-from.md` updated.
  - **`README.md`:** features and TODO;
  - **PLAN:** the check-in.

## Decided

- **Borrowed first.** `&dyn` needs no allocation, so it works on every profile, and it's what the owned forms will be built from.
- **Defaults go in the vtable as instances,** so a default that calls an overridden method reaches the override, as through a bound.
- **Not dispatchable means not callable through `dyn`, not an error on the type.** A trait with a generic method can still be a `dyn`; that one method just can't be called through it.

## Not done

- **Owned trait objects:** neither the guide's `Box<dyn Trait, in heap>` nor `Slot<dyn Sensor, 64>`.
- **Collections:** arrays and structs can't hold borrows yet (`E0190`, a rule from M1), so `[&dyn Shape; 2]` isn't possible, and a collection of different types still needs an enum.
- **`dyn A + B`** and super-traits.
