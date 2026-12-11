# Sitting 88: `E0405`, and heaps in web pages

M3's native row, sitting 6 of 6 (its spare). It finishes what sitting 87 moved here.

**Goal:**
- A task that promises a deadline can't allocate from a heap.
- A web page can use heaps, `List`, `Text` and `HashMap` as a native program does.

**Done when:**
- UI tests cover `E0405`, directly and through a call, with the cases it allows.
- A web program with a heap runs in Node with the same output as in the simulator.

**Decided before starting (the owner):** `E0405` applies to tasks with a written `deadline`. The guide's rule covers every real-time task. But every native task is a real-time task until async tasks exist, so the guide's rule would forbid allocation altogether.

## Done

- **`E0405`** (SPEC E.8): "real-time task `t` allocates from `main`, which has no time bound".
  - It's reported at the operation, or at the call in the task body that leads to it, with a note on where the allocation is.
  - Notes give the reason. The help suggests a task without a written deadline, a `Vec` or a `pool`.
  - The effects analysis now records the call that leads to a body's first allocation, as it already did for `hw` and `block`.
  - `aether explain E0405` is new.
- **Heaps in `wasm_browser`** (SPEC E.9): `heap` declarations are refused only in `realtime` now.
  - **The allocator:** the browser runtime has its own (`runtime/aether_rt/src/browser/alloc.rs`). It hands out power-of-two blocks from memory grown with `memory.grow`, with a free list per size.
  - **Shared runtime code:** the runtime's heaps, maps and text writes are built for the browser as well as the simulator, on the `alloc` crate.
  - **The test:** `heaps_work_in_a_web_page` builds `compiler/aether/tests/heap.ae` (a list of 1000, 20 text keys in a map, a full `exhausted = error` heap) and runs it in Node. The output matches the simulator's, twice over, so blocks given back are reused.
- **Fixed: 64-bit sizes in the runtime's `Text` and `HashMap`.** The compiler's `Size` is 64-bit on every target, but the runtime's structs used `usize`, which is 32-bit on wasm32. Lists were unaffected, since compiled code handles their fields directly.
  - The bug only showed in a web page: a map's length came out as garbage, and every text write raised `MemoryFault.Exhausted`.
  - The structs now use `u64` fields.
- **The text write in progress is boxed.** `Option<Capture>` holds a `Vec`, and a `Vec`'s `None` isn't all zeros on wasm32. That had moved the runtime's whole state into the page's data: 5.2 KiB more before gzip, for a page with no heaps.
  - Boxed, the M2 demo's page grows by 0.1 KiB (19.8 → 19.9 KiB after gzip), for the capture check and the `MemoryFault.Exhausted` name. `examples/web/demo.expected` is re-recorded; no doc quotes the sizes.
- **Tests changed:**
  - **Deadlines removed:** tasks that allocate in the native UI tests, the two AIR tests and `examples/native/tally` no longer have a written `deadline`, so `E0405` doesn't stop them. Their run outputs are unchanged. The AIR dumps show the deadline as the period.
  - **Updated note:** `heap-realtime.stderr` has the heap note that now mentions `wasm_browser`.
  - **Totals:** 418 tests pass. fmt and clippy are clean for the host, wasm32 and the RP2040.
- **`PLAN.md`:** a JIT for development (`aether sim --jit`, then a REPL) is listed under "Deferred until after M3". Programs stay compiled ahead of time.

## Decided

- **A simple allocator for pages.** Power-of-two blocks waste up to half a block, but the allocator is short, has no dependencies, and adds nothing to pages that don't use heaps. A tighter one (such as TLSF, which the guide names for real-time use) can replace it behind the same `GlobalAlloc`.
- **`limit` counts what the program asked for,** as in the simulator, not the blocks the allocator rounded it up to.

## Not done

- **The guide's ways to allocate in real-time code:** `List.with_capacity_in`, `push_within_capacity`, `Slab` and `Heap.tlsf`. The help doesn't mention them.
- **Heaps in a browser:** checked in Node only, not in a real browser yet. Using text from a heap in `web.dom` and `net.ws` also still needs borrowed strings (SPEC E.5).
- **The guide's `E0405` example and wording** (`docs/src/performance/allocators.md`) still describe the general rule for all real-time tasks. SPEC E.8 records the M3 rule.

**The native row is done** in its planned 6 sittings (83–88). Next is the OS platform layer (3 sittings), from sitting 89.
