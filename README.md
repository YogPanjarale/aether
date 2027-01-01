# Aether

Aether is a systems programming language for machines that can't afford surprises, such as satellites, robots and flight controllers. It targets real-time embedded hardware first, then WebAssembly in the browser and native servers. Memory, timing, concurrency, hardware access and physical units are part of the type system, so the compiler checks the limits you declare. It either shows a program stays within them or points to exactly where it doesn't.

**Status: version 0.0.1.** The three milestones in `PLAN.md` are done.

- **Embedded:** programs run on a simulated satellite board (`aether sim`, with simulated timing, a ground link and scripted sensor inputs) and on the Shrike-Lite (RP2040) board (`aether flash`).
- **Browser:** programs build for web pages, as WebAssembly with a JavaScript loader.
- **Linux:** programs build as native executables: static, linked against musl, so they run on any x86-64 Linux.
- **Windows:** `aether build --target windows` makes a `.exe` from Linux or WSL, linked against MinGW-w64, that needs nothing installed on the Windows machine (`WINDOWS.md`).
- **One download:** a release archive holds the compiler, with LLVM and lld inside, and every runtime, so you don't need Rust or a C compiler (`DISTRIBUTION.md`).
- **Tools:** `aether fmt`, `aether query` and a VS Code extension with inline errors, an outline and snippets (`editors/vscode/`).
- **Learning:** the guide and a ten-chapter course, on the [website](https://yogpanjarale.github.io/aether/).
- **Language features:** generics, constant parameters, traits with default methods, generic traits (`trait Convert<T>`), bounds, `Default`, associated types, trait objects (`&dyn Trait`, `Box<dyn Trait, in heap>` on native programs and web pages, and `Slot<dyn Trait, N>` with no heap, for boards), closures and function types, iterator chains (`map`, `filter`, `sum`, ...), and scoped threads (`thread.scope` and `spawn`, on native programs).

`SPEC.md` says exactly what the compiler accepts, rejects and prints. The guide (`docs/`) describes the whole language as designed, which is more than that.

## TODO

The 0.0.x list (closures, iterator chains, scoped threads, default methods, `Default`, trait objects, generic traits and slots) is done, and so is the first release: v0.0.1 was built and published by the release workflow (`.github/workflows/release.yml`). Next:

- **Distribution (D4):** a test of the archive on a clean machine, the VS Code extension offering to download the compiler, and a smaller compiler (it carries all of LLVM's targets).
- **Windows (W2):** sockets (`net.tcp`, `net.ws`) through `mio`, smaller `.exe` files, the 1 ms deadlines Windows sometimes misses, and then the compiler running on Windows itself.
- **Native speed:** a faster allocator than musl's for native programs, then the benchmarks below run again.
- **The rest of the design:** what the guide describes and the compiler doesn't build yet is listed under "Deferred until after M3" in `PLAN.md`: among it flow-sensitive borrows, a Cranelift backend for fast debug builds, a REPL, MQTT and HTTP, and macOS.

## Try it

Download the compiler from the [releases page](https://github.com/YogPanjarale/aether/releases): one archive for Linux x86-64, tried on Ubuntu 24.04 and on WSL with it, that needs no Rust toolchain. On Windows, use WSL. The install script does it in one line (it works once `dist/install.sh` is on the `main` branch):

```sh
curl -fsSL https://raw.githubusercontent.com/YogPanjarale/aether/main/dist/install.sh | sh
```

It checks the download, unpacks it in `~/.aether`, and prints the line to add to PATH. Or do the same by hand:

```sh
curl -LO https://github.com/YogPanjarale/aether/releases/download/v0.0.1/aether-0.0.1-linux-x86_64.tar.xz
curl -LO https://github.com/YogPanjarale/aether/releases/download/v0.0.1/aether-0.0.1-linux-x86_64.tar.xz.sha256
sha256sum -c aether-0.0.1-linux-x86_64.tar.xz.sha256
mkdir -p ~/.local && tar -xJf aether-0.0.1-linux-x86_64.tar.xz -C ~/.local
export PATH="$HOME/.local/aether-0.0.1-linux-x86_64/bin:$PATH"   # add this line to ~/.bashrc or ~/.zshrc to keep it
aether --version
```

`QUICKSTART.md` has the details, building from source, and a first program. Then the satellite demo, from a clone of this repository:

```sh
cd examples/obc
aether sim                              # 10 simulated seconds; the ground station prints each telemetry packet
aether sim --script test/eclipse.sim    # a sagging battery, a lost link and a failing ADC
aether report schedule                  # response-time analysis of the five tasks
bash demo.sh                            # the 5-minute demo in DEMO.md, including seven rejected mistakes
```

## Writing Aether with a coding agent

Coding agents tend to write Rust when asked for Aether. `skills/aether/` is a skill that teaches them the differences: a short guide (`SKILL.md`), a reference, and example programs, including one rejected program for each common mistake. To install it for [Claude Code](https://code.claude.com/docs/en/skills), copy the folder from a clone of this repository into your project:

```sh
mkdir -p your-project/.claude/skills
cp -r aether/skills/aether your-project/.claude/skills/
```

Or copy it into `~/.claude/skills/` to have it in every project. The agent also needs `aether` on `PATH`, so that it can check what it writes. `python3 skills/verify.py` checks the skill's programs, samples and quoted errors against the compiler. The skill covers the current source, which has a few units (`kg`, `N`, `Pa`) that release v0.0.1 doesn't.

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

Measured between 16 and 17 December 2026 and last written to `bench/RESULTS.md` in commit `cb5aa19`, before native programs switched to musl (see below). `python3 bench/run.py` measures them again.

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
- **Safety checks:** Aether checks integer overflow and array bounds on every operation, except where the compiler shows a check can't fail (an index it proves in bounds, or a loop counter: SPEC 5.2 and 5.5); C checks neither, and Rust's release builds check bounds only.
- **Memory:** the peak resident set from GNU `time`, the median over the same runs, including each language's runtime. Aether's runtime adds about 1 MiB to a small program. Its `HashMap` keeps 16-byte entries and an index of 8-byte slots at most half full.
- **Start-up:** Java's and Node's times include starting their virtual machines, about 40 to 80 ms.
- **JavaScript's `collatz`:** its numbers are 64-bit floats, and the chain's values pass 2^31, so it can't use integer arithmetic there.
- **`HashMap`:** Aether's is about 1.3 times as slow as Rust's, and faster than Go's and Node's.
- **Servers:** `echo-latency`, `echo-bulk` and `kv` run each language's program as a server for one connection, driven by one Rust client that checks every reply; their time is the client's. Under WSL2 a TCP round trip costs about 145 µs in every language, so `echo-latency` mostly measures that, and `echo-bulk` mostly the kernel's copying. `kv` shows the server's own work best.
- **Many connections (`conns`):** Aether's server runs on every core with a `ThreadPerCore` executor (SPEC E.20): a process per core, each starting a task per connection. C's runs a thread per core with `epoll`, Go, Rust and Java a goroutine or thread per connection, and Node and Python one thread. Under WSL2 each socket read and write costs tens of microseconds, so the servers on one thread are over ten times as slow. Aether's 16 processes take 21.8 MiB together, against 1.9 MiB for C's threads.
- **`appendlog`:** most of its time is the disk's, in the 200 `fsync` calls, so every language is close; under WSL2 the disk is a virtual one.
- **Noise:** under WSL2, runs of the same program vary by 10 to 30%, so read these as a rough guide.
- **Before musl:** these were measured when native programs still linked glibc. They now link musl, whose allocator is slower: `hashmap` took about 18% longer in one check. The table will be measured again.
- **What these show:** native programs without deadlines. All but `conns` run Aether on one thread. Real-time tasks also check their deadlines at each loop iteration, which makes hot loops much slower. Each program is the plain way to write it in its language, not the fastest.

## What's in this repository

| Path | Contents |
| --- | --- |
| `proposal/` | The competition proposal (`Aether-Proposal.pdf`) and pitch deck (`Aether-Pitch.pptx`) |
| `docs/` | The language guide: 64 pages in the style of the Rust Book, built into a static site |
| `docs/art/` | Ori the mascot (`mascots.js` draws every image), earlier explorations in `archive/` and `concepts/` |
| `design-system/` | The guide's design system: colour, type, spacing and radius tokens, brand book, component previews, logo and mascot files |
| `course/` | The Aether course: ten chapters and three appendices, with every example program and its output |
| `compiler/`, `tests/ui/` | The compiler (Rust, with LLVM) and its `.ae` tests: see `DEVELOPING.md` |
| `runtime/` | The runtime compiled programs link with, including the simulator |
| `SPEC.md`, `examples/obc/` | The M1 language specification and the demo program it targets |
| `examples/web/`, `examples/native/`, `examples/shrike/` | Programs for web pages, native Linux and Windows, and the Shrike-Lite board |
| `editors/vscode/` | The VS Code extension |
| `skills/` | The skill for coding agents, and the script that checks it |
| `bench/` | The benchmarks above, in seven languages, and their runner |
| `dist/`, `DISTRIBUTION.md` | The release build (`dist/build.sh`, `dist/smoke.sh`), the install script (`dist/install.sh`), release notes, and the plan for one download per platform |
| `WINDOWS.md` | Windows: building programs for it, what was tried on Windows 11, and what's next |
| `QUICKSTART.md`, `DEMO.md` | Building the compiler and a first program; the demos and their scripts |
| `PLAN.md` | The implementation plan: three milestones (satellite demo, browser, native), then a JIT, language features, tooling, distribution and Windows, in more than 150 sittings so far; `sessions/` has one brief per sitting |
| `REVIEW.md` | An early review checklist and the decisions that were open then |

## Building the guide

```sh
cd docs
npm install
npm run build        # writes docs/book/
```

Open `docs/book/index.html` in a browser. The site is static and works from `file://`.

## Licence

Aether is released under the [MIT licence](LICENSE).
