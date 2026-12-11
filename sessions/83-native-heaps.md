# Sitting 83: the `native` profile and declared heaps

M3's first row is "`native` profile: declared heaps, the `alloc` effect, growable `List`, `HashMap`, `Text`", 6 sittings (83–88). The design is the guide's ("Allocators and growable data", "Where values live", "Profiles"); this brief splits it and says what M3 builds of it.

## The row, split

| Sitting | Work |
| --- | --- |
| 83 | `@profile(native)`; `heap` declarations with `limit` and `exhausted`; `alloc(h)` in `uses`, checked and propagated like other effects; heaps in the memory report |
| 84 | The runtime's heaps (a limit counted over the system allocator, on the simulator's platform and in web pages); `List<T, in A>` (`new`, `push`, `pop`, `len`, indexing, `for`, drop) with `exhausted = raise` (`MemoryFault.Exhausted`) and `= error` (`Result<_, OutOfMemory>`) |
| 85 | `Text<in A>`: building text, and text formatting (`"{x}"` into a `Text`), usable in `log`, `web.dom` and `net.ws` |
| 86 | `HashMap<K, V, in A>` with a derived `Hash` |
| 87 | `@default_alloc`, `E0405` (real-time code allocating from an unbounded heap), heaps in `wasm_browser`, and a native example |
| 88 | Spare within the row, or the buffer if the row runs over |

Native programs run on the simulator's platform until the OS row (3 sittings) gives them their own; `aether sim` already runs on the host with threads.

## Sitting 83

**Goal:** a program can say `@profile(native)`, declare `heap main: Heap<limit = 64 MiB, exhausted = raise>` in its system, and write `uses alloc(main)`; the compiler checks the declarations and the effect, and `aether report memory` lists the heap.

**Done when:** UI tests cover the profile, a heap's declaration and its mistakes, `alloc(h)` declared, required on public functions (`E0401`) and propagated through calls, and the memory report.

**Decisions to make:**
- Where heap names are visible: the guide uses them in module-level signatures (`uses alloc(main)`, `List<Order, in main>`) though they're declared in a system.
- What `native` allows that `realtime` doesn't, and the reverse.

## Done

- **The `native` profile** (SPEC E.1): `@profile(native)`, and `profile = "native"` in `aether.toml`.
  - Tasks follow the `realtime` rules and the schedule is analysed the same way; the schedule report ends with "(advisory: on a general-purpose operating system, other programs and the kernel can delay any task)".
  - Async tasks are `E0190` until the executor row.
  - Native programs build and run on the simulator's platform (`aether sim`); a periodic task logs as on `realtime`.
- **Heaps** (SPEC E.2): `heap main: Heap<limit = 64 MiB, exhausted = raise>` as a system item.
  - `heap` is a keyword only there. `exhausted = raise` parses, though `raise` is a keyword elsewhere.
  - A new type, `Heap`, records the policy; `limit` is evaluated as a `Bytes` constant.
  - **Mistakes:**
    - a limit below 1 byte is `E0102`;
    - a limit without a unit is `E0201` with "write the unit";
    - a policy other than `raise` or `error`, or a missing `limit` or `exhausted`, is `E0202`;
    - a type other than `Heap` is `E0201`;
    - a duplicate name is `E0113`;
    - a heap outside `native` is `E0403`, with help suggesting a `pool`. `aether explain E0403` now covers this case.
  - **`aether report memory`** lists heaps with their limits and policies, and says heaps aren't analysed for a worst case.
- **The `alloc` effect** (SPEC E.3, 8.1): `uses alloc(h)` is accepted for the program's heaps and pools, instead of `E0190`.
  - Heap names are visible in every module's `uses` clauses.
  - A call to a function declaring `alloc(h)` counts as `alloc(h)`, and public functions must declare it (`E0401`, with the inferred clause in the order `hw`, `block`, `alloc`, `raise`).
  - **Mistakes:** an unknown name is `E0111`, with a note listing the heaps; `alloc` without a name is `E0202`.
- **Tests:** seven UI tests in a new folder, `tests/ui/native/`: the memory and schedule reports, three files of declaration mistakes, the effect, and async tasks. Three unit tests' expected messages were updated: the system-item list, the profile list, and the `uses` clause checks.

## Decided

- **Heaps are declared in the system,** as the guide has them. Their names are program-wide for `alloc(h)`, and later for `in h`, so module-level functions can name them. `alloc(h)`'s argument isn't resolved like an expression: the effects analysis looks it up among the program's heaps and pools by name.
- **`alloc` counts through declarations for now.** Nothing allocates until `List` (sitting 84); then the operations themselves produce it, as `adc.read` produces `block(50 us)`.
- **Pools stay untracked.** `alloc(p)` for a pool is accepted but not required, so no existing program changes.
- **`native` keeps the `realtime` task rules.** Profiles nest in the guide, so a real-time program is valid on `native`. The difference for now is heaps and the advisory note.

## Not done

- The runtime's heaps and anything that allocates (sitting 84).
- A system's `pool` and `channel` with the wrong type (`pool p: UInt8`) aren't reported. That's an older gap; heaps check theirs.

**Totals:** 394 tests pass (seven new). fmt and clippy are clean for the host, wasm32 and the RP2040.
