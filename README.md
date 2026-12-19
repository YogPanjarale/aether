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

`QUICKSTART.md` installs the compiler, from a release archive or from source, and runs a first program. A release needs no Rust toolchain (DISTRIBUTION.md). Then the satellite demo:

```sh
cd examples/obc
aether sim                              # 10 simulated seconds; the ground station prints each telemetry packet
aether sim --script test/eclipse.sim    # a sagging battery, a lost link and a failing ADC
aether report schedule                  # response-time analysis of the five tasks
bash demo.sh                            # the 5-minute demo in DEMO.md, including seven rejected mistakes
```

## Performance

Small benchmarks, each written the same way in Aether, C, Rust, Go, Java, JavaScript and Python (`bench/`). The runner checks that every language prints the same answer before it times them.

![Run time of each benchmark in seven languages, as bar charts](bench/time.svg)

![Peak memory of each benchmark in seven languages, as bar charts](bench/memory.svg)

| Benchmark | Aether | C | Rust | Go | Java | JavaScript | Python |
| --- | --: | --: | --: | --: | --: | --: | --: |
| `sieve`: primes below 100,000, 200 times | 59 ms | 40 ms | 32 ms | 59 ms | 140 ms | 183 ms | 3.4 s |
| `mandelbrot`: a 1000 × 1000 grid, 50 iterations | 59 ms | 55 ms | 58 ms | 59 ms | 120 ms | 130 ms | 3.4 s |
| `collatz`: the longest chain below 3,000,000 | 907 ms | 914 ms | 659 ms | 895 ms | 1.3 s | 11.5 s | 43.6 s |
| `hashmap`: 1,000,000 inserts and lookups | 326 ms | — | 245 ms | 444 ms | 797 ms | 413 ms | 1.9 s |
| `appendlog`: 20,000 appends, `fsync` every 100 | 581 ms | 556 ms | 558 ms | 593 ms | 679 ms | 664 ms | 615 ms |
| `echo-latency`: 20,000 TCP round trips of 64 bytes | 3,304 ms | 3,111 ms | 3,061 ms | 3,936 ms | 3,352 ms | 3,587 ms | 3,199 ms |
| `echo-bulk`: 80 MiB echoed over TCP | 442 ms | 544 ms | 501 ms | 511 ms | 414 ms | 919 ms | 499 ms |
| `kv`: a key-value server, 2,000,000 requests | 604 ms | 470 ms | 442 ms | 1.2 s | 1.1 s | 1.1 s | 2.0 s |
| `conns`: 100 connections at once, 100,000 round trips | 617 ms | 676 ms | 459 ms | 409 ms | 591 ms | 8.1 s | 11.5 s |

Peak memory of the whole process (for the servers, the server's):

| Benchmark | Aether | C | Rust | Go | Java | JavaScript | Python |
| --- | --: | --: | --: | --: | --: | --: | --: |
| `sieve` | 2.7 MiB | 1.7 MiB | 2.1 MiB | 1.7 MiB | 40.8 MiB | 50.7 MiB | 10.8 MiB |
| `mandelbrot` | 2.6 MiB | 1.6 MiB | 2.0 MiB | 1.7 MiB | 39.8 MiB | 52.0 MiB | 9.9 MiB |
| `collatz` | 2.6 MiB | 1.6 MiB | 2.1 MiB | 1.7 MiB | 41.0 MiB | 50.5 MiB | 9.9 MiB |
| `hashmap` | 34.2 MiB | — | 53.1 MiB | 78.3 MiB | 189.7 MiB | 121.2 MiB | 112.8 MiB |
| `appendlog` | 2.6 MiB | 1.6 MiB | 2.0 MiB | 1.8 MiB | 42.4 MiB | 52.8 MiB | 9.9 MiB |
| `echo-latency` | 2.2 MiB | 1.2 MiB | 2.1 MiB | 4.0 MiB | 51.5 MiB | 56.0 MiB | 11.9 MiB |
| `echo-bulk` | 2.2 MiB | 1.2 MiB | 2.1 MiB | 4.0 MiB | 57.0 MiB | 124.1 MiB | 11.2 MiB |
| `kv` | 34.3 MiB | 49.4 MiB | 53.2 MiB | 81.0 MiB | 199.4 MiB | 139.7 MiB | 114.3 MiB |
| `conns` | 21.8 MiB | 1.9 MiB | 3.9 MiB | 5.6 MiB | 67.4 MiB | 56.3 MiB | 21.0 MiB |

- **Setup:** the median of 15 runs (3 for JavaScript and Python), wall time including start-up, on an AMD Ryzen 7 8845HS under WSL2. Aether used `--release`, C `gcc -O2`, Rust `rustc -O`, Go `go build`; JavaScript ran in Node 22 and Python in CPython 3.15. `bench/RESULTS.md` has the versions, and `python3 bench/run.py` measures again.
- **Safety checks:** Aether checks integer overflow and array bounds on every operation; C checks neither, and Rust's release builds check bounds only.
- **Memory:** the peak resident set from GNU `time`, the median over the same runs, including each language's runtime. Aether's runtime adds about 1 MiB to a small program. Its `HashMap` keeps 16-byte entries and an index of 8-byte slots at most half full.
- **Start-up:** Java's and Node's times include starting their virtual machines, about 40 to 80 ms.
- **JavaScript's `collatz`:** its numbers are 64-bit floats, and the chain's values pass 2^31, so it can't use integer arithmetic there.
- **`HashMap`:** Aether's is about 1.3 times as slow as Rust's, and faster than Go's and Node's.
- **Servers:** `echo-latency`, `echo-bulk` and `kv` run each language's program as a server for one connection, driven by one Rust client that checks every reply; their time is the client's. Under WSL2 a TCP round trip costs about 145 µs in every language, so `echo-latency` mostly measures that, and `echo-bulk` mostly the kernel's copying. `kv` shows the server's own work best.
- **Many connections (`conns`):** Aether's server runs on every core with a `ThreadPerCore` executor (SPEC E.20): a process per core, each starting a task per connection. C's runs a thread per core with `epoll`, Go, Rust and Java a goroutine or thread per connection, and Node and Python one thread. Under WSL2 each socket read and write costs tens of microseconds, so the servers on one thread are over ten times as slow. Aether's 16 processes take 21.8 MiB together, against 1.9 MiB for C's threads.
- **`appendlog`:** most of its time is the disk's, in the 200 `fsync` calls, so every language is close; under WSL2 the disk is a virtual one. Each insert or lookup is a call into the runtime, which hashes and compares the key through more calls.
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

## Licence

Aether is released under the [MIT licence](LICENSE).
