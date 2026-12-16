# Aether

Aether is a systems programming language for machines that can't afford surprises, such as satellites, robots and flight controllers. It targets real-time embedded hardware first, then WebAssembly in the browser and native servers. Memory, timing, concurrency, hardware access and physical units are part of the type system, so the compiler checks the limits you declare. It either shows a program stays within them or points to exactly where it doesn't.

**Status: version 0.0.1.** The three milestones in `PLAN.md` are done.

- **Embedded:** programs run on a simulated satellite board (`aether sim`, with simulated timing, a ground link and scripted sensor inputs) and on the Shrike-Lite (RP2040) board (`aether flash`).
- **Browser:** programs build for web pages, as WebAssembly with a JavaScript loader.
- **Linux:** programs build as native executables.
- **Language features:** generics, constant parameters, traits with default methods, generic traits (`trait Convert<T>`), bounds, `Default`, associated types, trait objects (`&dyn Trait`, `Box<dyn Trait, in heap>` on native programs and web pages, and `Slot<dyn Trait, N>` with no heap, for boards), closures and function types, iterator chains (`map`, `filter`, `sum`, ...), and scoped threads (`thread.scope` and `spawn`, on native programs).

`SPEC.md` says exactly what the compiler accepts, rejects and prints. The guide (`docs/`) describes the whole language as designed, which is more than that.

## TODO

The 0.0.x list (closures, iterator chains, scoped threads, default methods, `Default`, trait objects, generic traits and slots) is done. The rest of what the guide designs and the compiler doesn't build yet is listed under "Deferred until after M3" in `PLAN.md`.

## Try it

`QUICKSTART.md` builds the compiler and runs a first program. Then the satellite demo:

```sh
cd examples/obc
aether sim                              # 10 simulated seconds; the ground station prints each telemetry packet
aether sim --script test/eclipse.sim    # a sagging battery, a lost link and a failing ADC
aether report schedule                  # response-time analysis of the five tasks
bash demo.sh                            # the 5-minute demo in DEMO.md, including seven rejected mistakes
```

## Performance

Four small benchmarks, each written the same way in Aether, C, Rust, Go, Java, JavaScript and Python (`bench/`). The runner checks that every language prints the same answer before it times them.

![Run time of each benchmark in seven languages, relative to the fastest, on a logarithmic axis](bench/time.svg)

![Peak memory of each benchmark in seven languages, on a logarithmic axis](bench/memory.svg)

| Benchmark | Aether | C | Rust | Go | Java | JavaScript | Python |
| --- | --: | --: | --: | --: | --: | --: | --: |
| `sieve`: primes below 100,000, 200 times | 56 ms | 36 ms | 29 ms | 54 ms | 126 ms | 173 ms | 3.1 s |
| `mandelbrot`: a 1000 × 1000 grid, 50 iterations | 58 ms | 55 ms | 57 ms | 58 ms | 119 ms | 125 ms | 3.2 s |
| `collatz`: the longest chain below 3,000,000 | 867 ms | 897 ms | 642 ms | 858 ms | 1.2 s | 11.1 s | 42.3 s |
| `hashmap`: 1,000,000 inserts and lookups | 407 ms | — | 226 ms | 429 ms | 761 ms | 388 ms | 1.8 s |

Peak memory of the whole process:

| Benchmark | Aether | C | Rust | Go | Java | JavaScript | Python |
| --- | --: | --: | --: | --: | --: | --: | --: |
| `sieve` | 2.7 MiB | 1.7 MiB | 2.1 MiB | 1.7 MiB | 40.8 MiB | 50.6 MiB | 10.8 MiB |
| `mandelbrot` | 2.6 MiB | 1.6 MiB | 2.1 MiB | 1.7 MiB | 39.8 MiB | 52.1 MiB | 9.9 MiB |
| `collatz` | 2.5 MiB | 1.6 MiB | 2.0 MiB | 1.7 MiB | 41.1 MiB | 50.6 MiB | 9.9 MiB |
| `hashmap` | 34.2 MiB | — | 53.1 MiB | 78.5 MiB | 191.3 MiB | 121.2 MiB | 112.7 MiB |

- **Setup:** the median of 15 runs (3 for JavaScript and Python), wall time including start-up, on an AMD Ryzen 7 8845HS under WSL2. Aether used `--release`, C `gcc -O2`, Rust `rustc -O`, Go `go build`; JavaScript ran in Node 22 and Python in CPython 3.15. `bench/RESULTS.md` has the versions, and `python3 bench/run.py` measures again.
- **Safety checks:** Aether checks integer overflow and array bounds on every operation; C checks neither, and Rust's release builds check bounds only.
- **Memory:** the peak resident set from GNU `time`, the median over the same runs, including each language's runtime. Aether's runtime adds about 1 MiB to a small program. Its `HashMap` keeps 16-byte entries and an index of 8-byte slots at most half full.
- **Start-up:** Java's and Node's times include starting their virtual machines, about 40 to 80 ms.
- **JavaScript's `collatz`:** its numbers are 64-bit floats, and the chain's values pass 2^31, so it can't use integer arithmetic there.
- **`HashMap`:** Aether's is about 1.8 times as slow as Rust's, level with Go's and Node's. Each insert or lookup is a call into the runtime, which hashes and compares the key through more calls.
- **Noise:** under WSL2, runs of the same program vary by 10 to 30%, so read these as a rough guide.
- **What these show:** they're single-threaded loops in a native program, not real-time tasks, whose loops also check their deadlines. Each program is the plain way to write it in its language, not the fastest.

## What's in this repository

| Path | Contents |
| --- | --- |
| `proposal/` | The competition proposal (`Aether-Proposal.pdf`) and pitch deck (`Aether-Pitch.pptx`) |
| `docs/` | The language guide: 62 pages in the style of the Rust Book, built into a static site |
| `docs/art/` | Ori the mascot (`mascots.js` draws every image), earlier explorations in `archive/` and `concepts/` |
| `design-system/` | The guide's design system: colour, type, spacing and radius tokens, brand book, component previews, logo and mascot files |
| `compiler/`, `tests/ui/` | The compiler (Rust, with LLVM) and its `.ae` tests: see `DEVELOPING.md` |
| `runtime/` | The runtime compiled programs link with, including the simulator |
| `SPEC.md`, `examples/obc/` | The M1 language specification and the demo program it targets |
| `QUICKSTART.md`, `DEMO.md` | Building the compiler and a first program; the demos and their scripts |
| `PLAN.md` | The implementation plan: three milestones (satellite demo, browser, native), then a JIT and language features, in 114 working sessions; `sessions/` has one brief per session |
| `REVIEW.md` | What to check before the first commit, and the open decisions |

## Building the guide

```sh
cd docs
npm install
npm run build        # writes docs/book/
```

Open `docs/book/index.html` in a browser. The site is static and works from `file://`.
