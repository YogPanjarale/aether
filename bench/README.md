# Benchmarks: Aether, C and Rust

Four small programs, each written the same way in Aether, C and Rust. They do the same work and print the same answer, and `run.py` checks that the answers agree before it reports any times.

```sh
cargo build-os                 # the runtime native Aether programs link with
python3 bench/run.py           # build, check and time; add --write to save RESULTS.md
```

| Benchmark | What it does | What it exercises |
| --- | --- | --- |
| `sieve` | Counts the primes below 100,000 with the sieve of Eratosthenes, 200 times | Array indexing and loops |
| `mandelbrot` | Counts the points of a 1000 × 1000 grid that stay in the Mandelbrot set for 50 iterations | `Float64` arithmetic and a call per point |
| `collatz` | Finds the start below 3,000,000 with the longest Collatz chain | 64-bit integer division and multiplication |
| `hashmap` | Inserts 1,000,000 keys into a hash map, then looks each one up | The map and its allocator (Aether's `HashMap` in a declared heap, Rust's `std` map; no C version) |

## What the numbers include

- **Builds:** Aether with `aether build --release` (LLVM's `default<O3>` pipeline for native programs), C with `gcc -O2`, Rust with `rustc -O`.
- **Times:** wall time of the whole process, start-up included, as the median of several runs after a warm-up, with the languages taking turns. Aether's runtime starts its scheduler before the task runs; C and Rust start nothing. Starting an Aether program and stopping it takes about 2 ms, as a Rust one does.
- **Where they're built:** in `$BENCH_OUT`, by default the system's temporary directory. Under WSL, a program run from the Windows drive (`/mnt/...`) loaded about 20 ms more slowly, which a first version of these numbers included.
- **Safety checks:** Aether checks integer overflow and array bounds at run time, always. Rust checks bounds but not overflow in a release build; C checks neither. Each Aether loop step also tests a flag, read once per function, that says whether the runtime needs a tick for deadlines (SPEC E.10).
- **Results:** `RESULTS.md` has the last saved run, with the machine and compiler versions. Small differences between runs are noise; the numbers are a rough guide to where Aether stands, not a ranking.
- **Not covered:** programs with real-time tasks. Their loops call into the runtime at each step, to preempt and check deadlines. These benchmarks run one async task with no deadline.
