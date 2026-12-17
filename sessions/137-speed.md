# Sitting 137: speed

The owner asked for speed and tooling next, with servers across cores later. The benchmarks' largest gaps were `sieve` (1.5× C), `hashmap` (1.3× Rust) and `kv` (1.3× C).

**Done when:** each gap is explained, and fixed where the fix is sound.

## Found

- **`sieve`:**
  - The counting loop at the end, `if sieve[k] { count += 1 }`, took 29 of the program's 53 ms. Its overflow check keeps it branchy and stops LLVM vectorising it.
  - C with the same check (`__builtin_add_overflow`) took 71 ms with gcc and 58 ms with clang, as slow as Aether. So the gap was the cost of always checking, not poor code.
- **`hashmap`:**
  - Aether's lookups were already faster than Rust's (about 40 ms against 97 ms), and its inserts twice as slow (293 ms against 147 ms).
  - Sizing the map for a million keys from the start changed nothing, so growing wasn't the cost.
  - The cause was the runtime build: `aether build --release` linked the debug build of the Linux runtime, compiled without optimisation, because `os_runtime_library` looked in `debug/` first and `cargo build-os` only made that. Every runtime call in a native program ran unoptimised: inserts, sockets, logging, the scheduler.
- **Tools:** `perf` doesn't run on this WSL2 kernel (no matching `linux-tools`), so the measurements were made by timing variants of each program.

## Done

- **Loop counters without a check (SPEC 5.2):**
  - **The shape:** a `var c = 0` of an unsigned type, followed by a `for` whose body changes `c` only by one `c += 1`, not in a nested loop or closure. Nothing between them uses `c`, and nothing in the body borrows it with `&var`. The `+= 1` needs no overflow check, since `c` never passes the number of iterations.
  - **The type:** it must be wide enough for every iteration: at least the range's type, wider for `..=`, and a `Size` or `UInt64` for collections. `Size` counts as 32 bits for the counter and 64 for the range, so the rule holds on WebAssembly too.
  - **Code:** the builder's `counter.rs`.
  - **Tests:** an AIR test with three counters that lose the check and seven shapes that keep it, and `tests/ui/native/loop-counters.ae`, where a `UInt8` counter over `0..=255` still faults.
  - **Result:** `sieve` went from 53 to 43 ms in a timing by hand, and the counting loop is vectorised.
- **The release runtime for release builds:**
  - `aether build --release` of a native program links the runtime's release build (`cargo build-os --release`), as web pages already did with the browser runtime.
  - With both builds there, the release one is used only if it's at least as new as the debug one, since an older one may be out of date with the compiler. Web builds now get the same check.
  - `DEVELOPING.md`, `DEMO.md`, `bench/README.md` and `run.py`'s notes say to build it.
- **The runner:** `run.py`'s footer no longer prints "(3 for )" when no slow language runs.
- **Checks:** full suite 578 passed; fmt and clippy are clean.

## Measured

`python3 bench/run.py --runs 9 --langs Aether,C,Rust`, after both changes:

| Benchmark | Aether before | Aether now | C | Rust |
| --- | --: | --: | --: | --: |
| sieve | 59 ms | 40 ms | 38 ms | 31 ms |
| hashmap | 326 ms | 167 ms | — | 251 ms |
| kv | 604 ms | 495 ms | 527 ms | 434 ms |
| conns | 617 ms | 452 ms | 510 ms | 325 ms |

"Before" is `bench/RESULTS.md`, a full run of 15 on 2026-12-16; "now" is this run of 9 with three languages. The rest moved by noise.

`RESULTS.md` and the charts aren't updated: `--write` saves only the languages run, and a full run of all seven takes a while, so it's left for the owner's next benchmarking session (`cargo build-os --release` first).

## Left

- **Wrapping arithmetic:** a way to write it on purpose (`+%` or `wrapping_add`), for hashes and counters that may wrap.
- **More checks left out:**
  - sums whose bounds the compiler knows;
  - induction variables other than the `for`'s own.
- **`RESULTS.md`:** a full benchmark run to update it and the charts.
