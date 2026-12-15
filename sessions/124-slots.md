# Sitting 124: slots

The 0.0.x row, sitting 10 of about 9: `Slot<dyn Sensor, 64>`, the last item on the README's TODO list.

**Goal:** trait objects for boards, which have no heap. A slot keeps a value of any type that implements a trait, in place, in a fixed number of bytes.

**Done when:**
- different types run from one array of slots;
- a slot in a task's `state` keeps its value from one activation to the next;
- a slot drops its value;
- a value too big for its slot is an error;
- it builds for the RP2040;
- `cargo test` passes.

## Done

- **Types:**
  - **`Ty::Slot(dyn, N)`:** the type `Slot<dyn Trait, N>`. A first argument that isn't `dyn` is `E0201`, with a help.
  - **Dereferencing:** a slot dereferences to its `dyn`, so calls and `&*s` work as for a `Box<dyn Trait>`.
  - **`Slot.new(x)`:** it takes its trait and size from the expected type, and checks `x` with the `&dyn` rules (`coerce_dyn`). The other errors:
    - `E0201` when the type isn't known;
    - `E0204` for other functions;
    - `E0190` for a value of a type parameter, whose size isn't known until it's instantiated.
  - **Measuring:** each `Slot.new` is recorded in `Types::slots` for the size check.
  - **`state`:** `Slot.new(...)` can start a task's `state`, like `Ring.new()`.
  - **Other rules:** a `Slot` isn't `Copy` or `Debug`, and `E1201` keeps it from JavaScript.
- **Analysis:**
  - **`E0506`:** new `slots.rs` checks each `Slot.new(x)` against the slot's size: bigger than `N` bytes, or aligned above 8, is an error. Its help gives a size that fits, and `aether explain E0506` describes it.
  - **Layout:** a slot is `8 + N` (rounded up to 8), at an alignment of 8.
  - **Moves and effects:** slots move, and the value can't be moved out (E0306, as for a box).
- **AIR:** `Ty::Slot(dyn, N)` and `Rvalue::DynSlot { value, vtable, size }`, which the dump prints as `slot move _7 as dyn [Sensor for Thermistor]`. The validator checks it.
- **LLVM:** a slot is `{ ptr, [k x i64] }`, with the vtable first and the value after it, aligned to 8.
  - **Construction:** `DynSlot` stores the vtable and writes the value.
  - **Dereferencing:** it loads the vtable and points at the value.
  - **Drops:** the glue calls the vtable's drop on the value (`slot_drop`), using the header every vtable has had since sitting 122.
  - **Debug info:** slots get DWARF records.
- **Tests:**
  - **`run/slots`:** these features run, and pass in both the JIT and the linked simulator:
    - a `Thermistor` and a `Counter` in one array of slots;
    - the trait's default method, and `&var` calls;
    - a slot passed by `&var`, and `&*slot` as a `&dyn`;
    - a `state` slot kept across activations;
    - a value owning a pool slot, which a one-slot pool gets back at every activation, so the drop runs.
  - **Errors:** `types/slot-types` (`E0201`, `E0202`), `types/slot-mistakes` (`E0201` twice, `E0204`, `E0190`), `memory/slot-size` (`E0506`), `moves/slots` (`E0301`, `E0306`).
  - **Board:** `tests/ui/boards/generics.ae` keeps two types in an array of `Slot<dyn Tick, 8>` and builds for the RP2040.
- **Docs:**
  - **SPEC:** new F.15, with F.13's "not yet" pointing to it, and the `E0506` row.
  - **The guide:** the TODO box in `basics/traits-and-generics.md` became a section on slots. `allocators.md` and `coming-from.md` were updated to match.
  - **`README.md`:** slots added to the features, and the TODO list replaced with a pointer to the deferred list in `PLAN.md`.
  - **PLAN:** the check-in. The 0.0.x row is closed.

## Decided

- **The size is checked after type checking, in the analysis.** Layouts live in `aether_analysis`, so `Slot.new` records its call and argument, and the analysis measures them. A too-big value is a compile error, never a fault.
- **Alignment 8, and the value right after the vtable.** No type in Aether today needs more, and it makes `8 + N` easy to predict.
- **No type parameters in `Slot.new` yet.** Its size would have to be checked per instance; an error says to make the slot where the type is known.

## Not done

- Moving a value out of a slot.
- Slots of generic traits (as for `&dyn`).
- Checking `Slot.new(t)` for a `T` per instance.
- **The 0.0.x row:** it took 10 sittings against the ~9 planned. The second planned `thread.scope` sitting wasn't needed, and `Slot` took an extra one.
