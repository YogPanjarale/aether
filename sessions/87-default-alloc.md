# Sitting 87: `@default_alloc`, and what's left of the native row

M3's native row, sitting 5 of 6. Run without stopping; the owner asked for one-line commits.

**Planned:** `@default_alloc`, `E0405` (real-time code allocating from an unbounded heap), heaps in `wasm_browser`, and a native example.

## Done

- **`@default_alloc(h)`** (SPEC E.7):
  - Written before a file's first item. In that file, `List<T>`, `Text` and `HashMap<K, V>` without `in ...` use heap `h`.
  - **Mistakes:** an unknown heap is `E0111`; a malformed argument is `E0202`; misplaced or repeated is `E0115`.
  - The parser has no file attributes, so it's parsed as an attribute of the first item. The attribute checks treat it as the file's.
  - The `E0202` help for a collection without a heap now mentions it.
- **`clear()` on `List` and `HashMap`:** drops what they hold and keeps the memory (`tests/ui/native/clear`).
- **A native example,** `examples/native/tally`: it counts events by name in a `HashMap<Text, UInt32>` held in task state and writes a report into a `Text` every 100 ms, all from one heap named by `@default_alloc`. A new build test, `the_native_example_runs`, runs it in the simulator.
- **Tests:**
  - **New UI tests:** `tests/ui/native/default-alloc` (run) and `default-alloc-mistakes`.
  - **Updated:** two `.stderr` files (the new help) and the unit test's attribute list.
  - **Also added:** an AIR test for maps (`tests/ui/air/map`, left over from sitting 86), and a runtime test comparing the map with Rust's `HashMap` over 20,000 inserts and removes under a hash that collides on purpose. The test also checks the heap is back to 0 bytes after the map is freed.
  - **Totals:** 416 tests pass. fmt and clippy are clean.

## Decided

- **`E0405` waits.** The guide's rule forbids real-time tasks from allocating from a general-purpose `Heap`. On `native`, every task is a real-time task until async tasks arrive (the executor row), so the rule as written would stop native programs allocating at all.
  - The options for sitting 88: make it a rule only for tasks with a `deadline`, or wait for async tasks.
  - This is a design question for the owner.

## Not done

- **`E0405`**: see above.
- **Heaps in `wasm_browser`:** the runtime's heap functions are only in the simulator build.
- These move to sitting 88, the row's spare.
