# Sitting 122: boxes and owned trait objects

The 0.0.x row, sitting 8 of about 9.

**Goal:**
- `Box<T, in h>`, one value in a heap;
- `Box<dyn Trait, in h>`, so a list can hold different types that implement a trait;
- both on the simulator, on Linux and in web pages, wherever heaps are allowed.

**Done when:**
- a `List<Box<dyn Shape, in main>, in main>` holding different types runs, reaching overrides and defaults;
- dropping boxes frees their memory, a `dyn` box's included;
- a full heap raises or gives the value back by its policy;
- `cargo test` passes.

## Done

- **Types:**
  - **`Ty::Box(T, heap)`:** `Box` is in the prelude, takes `in h` as `List` does (`E0202` without one, unless the file has `@default_alloc`), and its first argument can be `dyn Trait`.
  - **Bare `dyn Trait`:** still `E0201`, with the message and help now naming the box.
  - **`Box.new(x)`:** takes the heap from the expected type, `E0201` when nothing gives it, and `E0204` for other functions. For a `dyn` box the value's type is inferred, and the coercion that follows checks it implements the trait. With `exhausted = error` the type is `Result<Box<T, in h>, OutOfMemory<T>>`.
  - **Coercion:** `Box<T, in h>` becomes `Box<dyn Trait, in h>`, sharing a new `coerce_dyn` helper with `&dyn`.
  - **Using a box:** field access, method calls, indexing and `*` see through boxes, as through `Owned<T>`.
  - **Traits:** a box is `Debug` if its value is. Printing a `dyn` value, borrowed or boxed, gets a note on why it isn't `Debug`.
  - **Also:** `E1201` for a box crossing to JavaScript.
- **Analyses:**
  - **Effects:** `Box.new` has `alloc(h)`, so `E0401` and `E0405` apply as for `push`.
  - **Moves:** "cannot move `*d` out of `Box<Square, in main>`", for boxes and `Owned`.
  - **Storage:** a box can't hold a borrow (`E0190`).
  - **Memory report:** a box is 8 bytes, a `dyn` box 16.
- **AIR:**
  - **Types and values:** `Ty::Box(T, HeapId)`, dereferenced like `Owned`. `Rvalue::DynBox { value, vtable }` makes a `dyn` box from a box.
  - **`Box.new`:** `Builtin::BoxNew(h)` writes the box through a `&var` and returns whether the heap had room, which `MemoryFault.Exhausted` is asserted on, as for `HashMap.insert`. `Builtin::BoxTryNew(h)` gives a `Result` with the value back.
  - **Conversion:** `unsize` turns a moved `Box<T>` into `DynBox` where `Box<dyn>` is wanted, and argument coercion does too. Arguments to `push` and `insert` on lists, vectors, rings and maps are now coerced to the element type, so `list.push(Box.new(Square { .. }))` works. A coerced temporary moves into the call through `use_place`, which clears its drop flag (without that, the first version freed every pushed box twice).
  - **Vtables:** `Vtable::ty`, the type each is for.
  - **Also:** the dump, validator and async frames handle the new forms.
- **LLVM (`boxed.rs`):**
  - **Layout:** a box is a pointer, a `dyn` box `{ ptr data, ptr vtable }` like `&dyn`.
  - **Allocating:** `Box.new` asks the heap for the value's size with `aether_rt_heap_grow(heap, null, 0, size, align)`, which already handled zero sizes and limits, so the runtime didn't change.
  - **Vtable header:** every vtable now starts with three entries: the type's drop glue (or a function that does nothing), its size and its alignment. Calls through `dyn` skip them.
  - **Dropping:** a box drops its value with its drop glue and frees it. A `dyn` box calls the vtable's drop and frees the vtable's size.
  - **Also:** debug information and `{b:?}` see through boxes.
- **Tests:**
  - **Run:** `native/box`.
    - **Values:** fields, methods and `*` on a `Box<Reading>`.
    - **A list of four `dyn` shapes:** an override, a default, a shape owning a `List` (so a `dyn` drop frees a buffer inside), one from a function returning `Box<dyn Shape>`, and `all[i].grow(..)` through `&var self`.
    - **Moves:** a box moved into a call.
    - **Full heaps:** an `exhausted = error` heap giving values back, and an `exhausted = raise` one faulting with `restart`.
    - **Leaks:** `main` is 256 B, so a leak would fault by the second activation. All three show the same lines.
  - **Errors:**
    - `native/box-types`: no heap, an unknown heap, a bare `dyn`;
    - `native/box-mistakes`: `Box.new` without a heap, `Box.with_capacity`, a type without the `impl`, printing a `dyn` box;
    - `native/box-moves`: moving out of a box, use after move, a box of a borrow;
    - `native/box-effects`: `E0401`.
  - **AIR:** `air/box`.
  - **Browser:** `browser/generics` keeps two boxed `dyn Count` values in a list, and `build.rs` checks "boxed 13" from Node.
  - **Changed output:** `types/dyn-unsized` and `types/trait-objects` were re-blessed for the new help and note.
- **Docs:**
  - **SPEC:** new F.13; F.12's "not yet"; the `E0306` row.
  - **The guide:** `basics/traits-and-generics.md` has a boxed example, and its TODO box is now only about `Slot`. `performance/allocators.md`'s example uses the built `Box.new(x)` instead of the guide's `Box.new_in(main, x)` and `iter_var()`. `appendix/coming-from.md` updated.
  - **Also:** the `README.md` features and TODO, and the PLAN check-in.

## Decided

- **The heap comes from the context.** `Box.new(x)` takes its heap from where the box goes, as `List.new()` does, rather than the guide's `Box.new_in(main, x)`. One way to name a heap keeps the two consistent, and the box's type already says which heap it uses.
- **The vtable carries drop, size and alignment.** Dropping a `dyn` box can't know its type, so each vtable starts with them, as in Rust. `&dyn` calls just skip three entries.
- **Pushes and inserts coerce their element.** Lists of `dyn` boxes are the point of the feature, so `push(Box.new(..))` has to work without a typed binding first.

## Not done

- **`Slot<dyn Sensor, 64>`:** a trait object in fixed-size storage, for boards, which have no heap. It stays on the TODO list in `README.md`.
- **Moving a non-`Copy` value out of a box:** `*b` is `E0306` for now.
- **Boxed slices and strings:** neither `Box<[T], in h>` nor `Box<Str, in h>`.
- **Next:** generic traits (`trait Convert<T>`), the last item of the 0.0.x row.
