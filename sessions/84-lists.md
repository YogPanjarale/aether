# Sitting 84: the runtime's heaps and `List`

M3's native row, sitting 2 of 6 (the split is in `sessions/83-native-heaps.md`).

**Goal:** a native program can keep data in a `List<T, in main>`. The runtime enforces each heap's limit. `exhausted = raise` raises `MemoryFault.Exhausted`, and `exhausted = error` returns the value back.

**Done when:** a run test shows lists being filled, read, iterated and freed, including:
- after a fault;
- after a `restart` of the task's state;
- for both policies.

Check tests cover the type's mistakes, and the `alloc(h)` effect that `push` produces.

## Done

- **`List<T, in h>`** (SPEC E.4):
  - **Syntax:** `in h` is a new kind of type argument, `GenericArg::In`, which prints back as written.
  - **Checks:**
    - `List<T>` without a heap is `E0202`, with help;
    - an unknown heap is `E0111`;
    - `in h` on another type is `E0202`.
  - **Methods:**
    - `List.new()`, typed from the context, also as a task's `state` initialiser;
    - `push`;
    - `pop`, which moves the last element out;
    - `len`;
    - `get`, for `Copy` elements;
    - `for x in &list`.
  - **Values:** a list moves and is never `Copy`.
- **Growing and the two policies:**
  - **Capacity:** `push` doubles it from 4. When the heap can't grow, the list is unchanged.
  - **`raise`:** `x` is dropped and the push raises `MemoryFault.Exhausted`. In AIR that's `list_push`, then an `assert` with the new `RuntimeFault::Memory`.
  - **`error`:** `push` returns `Result<(), OutOfMemory<T>>` with the value back (`list_try_push`). `OutOfMemory<T>` and the `OutOfMemory(x)` pattern work like `Full<T>`, and are represented as `T`.
- **The `alloc` effect:** `push` produces `alloc(h)`, so public functions that push, or call one that does, need `uses alloc(h)` (`E0401`).
- **Freeing:** a list is dropped like a pool slot, by its drop flag. Its drop glue drops the elements, then frees the buffer. The run test shows buffers coming back:
  - at the end of an activation;
  - when a fault unwinds one;
  - when `on fault restart` resets a task's `state`;
  - after `pop`.
- **Backend** (`aether_llvm/src/list.rs`): a list is `{ ptr, len, cap }`, and each heap is a global `{ limit, used }`. Two new runtime functions, `aether_rt_heap_grow` and `aether_rt_heap_free`.
- **Runtime** (`runtime/aether_rt/src/heap.rs`, simulator only):
  - **Accounting:** grows and frees through the host allocator, counting the bytes atomically against the limit.
  - **Faults:** the new runtime fault `FAULT_MEMORY` (`0xFFFF_FF04`) prints as `MemoryFault.Exhausted`. Its name is only in the simulator build, so the browser runtime's size is unchanged, and the M2 demo's recorded sizes still match.
- **Found on the way:** logging a reference (`for x in &v { log.info("{x}") }`) passed the checker but failed in the backend ("isn't printable"). It affected `Vec` too, and now prints the value.
- **Tests:**
  - **UI:** five new in `tests/ui/native/`:
    - `list` (run);
    - `list-mistakes`;
    - `list-uses`;
    - `list-effects`;
    - `list-move`.
  - **AIR:** `tests/ui/air/list`.
  - **Totals:** 400 tests pass. fmt and clippy are clean for the host, wasm32 and the RP2040.

## Decided

- **`MemoryFault.Exhausted` is a runtime fault**, like `ContractFault`: not declared in `raise` clauses, and handled by `on fault`. The guide has `raise(MemoryFault)` in a signature; that stays allowed in prose until `supervise` exists. The checker doesn't know `MemoryFault` as a fault type yet, so writing it in a `uses` clause is an error.
- **`push` drops `x` on failure with `raise`.** The value would be lost by the fault anyway; dropping it frees what it owns.
- **The heap's limit counts buffer bytes.** It doesn't include the allocator's own overhead, so the process uses a little more than the limits add up to.
- **Heaps only exist in the simulator build of the runtime.** Native programs run there until the OS row. Heaps in web pages are sitting 87, as split.

## Not done

- **Indexing with `list[i]`:** it needs a projection through the buffer pointer in AIR. It moves to sitting 85, with `Text`, which needs the same.
- **Not started:** `with_capacity_in`, `&var` iteration, `{list:?}`, and `raise(MemoryFault)` in `uses` clauses.
- **E0401's message** says which effects are missing, but not where the `push` is. That's the same as for other inferred effects.
