# Sitting 86: `HashMap` and `Hash`

M3's native row, sitting 4 of 6 (the split is in `sessions/83-native-heaps.md`). Run without stopping; the owner asked for one-line commits.

**Goal:** a native program can keep a map in a heap, keyed by numbers, text or its own structs.

**Done when:** a run test shows struct and text keys, insert (with the old value back), get, remove, `contains_key`, iteration, and a full `exhausted = error` heap giving the entry back. Check tests cover the key rules and the `alloc` effect.

## Done

- **`HashMap<K, V, in h>`** (SPEC E.6):
  - **Methods:**
    - `HashMap.new()`, also as a task's `state` initialiser;
    - `insert`, which returns the old value (`V?`); with `exhausted = error`, it returns `Result<V?, OutOfMemory<(K, V)>>`;
    - `get` (for `Copy` values);
    - `contains_key`;
    - `remove`;
    - `len`;
    - `for e in &map`, which gives `&(K, V)` in insertion order.
  - **The `alloc` effect:** `insert` produces `alloc(h)`.
- **`Hash`:**
  - `@derive(Hash)` is new.
  - Floats and quantities aren't `Hash`.
  - Keys must be `Hash` and `Eq`, checked at `insert`, `get`, `remove` and `contains_key`.
  - `Text` is now `Eq` and `Hash`, and `==` on texts compares their bytes, as for `Str`.
- **The table:** the entries are dense, in insertion order, with a `u32` index probed linearly. Removal moves the last entry into the gap and closes up the probe run.
  - **The runtime** (`runtime/aether_rt/src/map.rs`, simulator only) does the lookups. It calls a hash function and a key-equality function that the backend makes per key type (`aether_llvm/src/map.rs`), through a constant shape per map type.
  - **The hash:** FNV-1a over integer values and bytes, then SplitMix64's mixer. Enums, `Option` and `Result` hash by their variant only, which is consistent with `==`.
- **Tests:**
  - **New UI tests:** `tests/ui/native/map` (run), `map-mistakes` and `map-effects`.
  - **Changed:** one unit test's derive note.
  - **Totals:** 410 tests pass. fmt and clippy are clean for the host, wasm32 and the RP2040.

## Decided

- **The runtime owns the table logic** and the compiler supplies the per-type functions. That keeps the generated code small and the probing written once, in Rust.
- **Insertion order for iteration.** Output is the same on every run, which the recorded tests rely on.
- **Not the guide's Swiss table, and an unseeded hash.** Both are written in SPEC E.6.

## Not done

- **Not started:** `HashSet`, `entry()`, `clear()`, `get` for values that aren't `Copy`, and `new_in`.
- **No seeded hash,** so keys chosen to collide can slow a map down.
- **The AIR test for maps** was added in sitting 87 (`tests/ui/air/map`).
