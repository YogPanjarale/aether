# Roadmap

This page says what the compiler does today, how it got there, and what comes next. `PLAN.md` in the repository is the plan it follows, and `sessions/` has a short brief for every sitting: what was built, what was decided and what was left.

## How it was built

Aether began as a competition proposal. The first version of this page planned it as a team effort: three full-time engineers for a prototype, with estimates in person-weeks and engineer-years. It didn't go that way. One person built the compiler, working with Claude Code, in **sittings**: focused blocks of three to four hours, each ending with the tests passing. The first 145 sittings took the compiler from an empty repository to the 0.0.1 release.

| Milestone | Demo at the end | Sittings |
| --- | --- | --- |
| **M1: satellite demo** | The satellite program runs in the simulator and on an RP2040 board; four broken programs are rejected; memory and schedule reports | 1–57 (planned about 58) |
| **M2: browser** | Live satellite telemetry, decoded and shown on a page compiled from Aether to WebAssembly | 58–82 (planned 25) |
| **M3: native** | A ground-station server in Aether: simulated satellite, ground station, browser dashboard | 83–103 (planned about 31) |
| **After M3** | A JIT for development; generics, traits, closures, iterators, scoped threads and trait objects; editor support and a formatter; benchmarks, task groups and executors on every core; Windows programs; a release archive | 104–145 |

## What exists

- **Targets:** the SimSat simulator (`aether sim`), the Shrike-Lite board with an RP2040 (`aether flash`), web pages as WebAssembly with a generated JavaScript loader, Linux programs linked statically against musl, and Windows `.exe` files built from Linux or WSL.
- **Checks:** physical units, range types, moves and lexical borrows, peripheral ownership, effects, real-time rules, memory budgets and a response-time schedule analysis. [What Aether checks, and what it can't](../correctness/limits.md) goes through what each one does and doesn't catch.
- **Tools:** `aether fmt`, `aether query`, `aether report`, and a VS Code extension with inline errors, hover, completion, an outline and snippets.
- **One download:** a release archive for Linux x86-64 holds the compiler, with LLVM and lld inside, and every runtime, so you need no Rust toolchain or C compiler. Version 0.0.1 was built and published by the repository's release workflow.

`SPEC.md` is the exact description of what the compiler accepts, rejects and prints. This guide describes the whole design, which is more than that; callouts marked **Planned** are the parts that aren't built.

## What's next

In rough order. Nothing here has a date.

- **Distribution (D4, `DISTRIBUTION.md`):** an install script, the archive tested on a clean machine, and a smaller compiler (it carries all of LLVM's targets).
- **Windows (W2 onwards, `WINDOWS.md`):** sockets through `mio`, then files, cores, debugging, and the compiler running on Windows itself. Windows sometimes misses 1 ms deadlines, and it gives no real-time promises.
- **Native speed:** a faster allocator than musl's for native programs, then the benchmarks measured again.
- **The rest of the design** ("Deferred until after M3" in `PLAN.md`): flow-sensitive borrows, a Cranelift backend for fast debug builds, a REPL, MQTT and HTTP, macOS, and more of the Redis-like store.

## Later, and open-ended

Further out are the parts of the design that are projects of their own: contracts proven with an SMT solver, integration with worst-case execution time tools, schemas and services, app slots with memory protection, macros, more boards and chip families, and the work towards tool qualification that certified projects would need. They're marked **Planned** where they appear in this guide. How long they take depends on who works on them; any estimate now would be a guess.

## What makes a language usable

Features are not what makes a language usable for real projects; trust is. These are still ahead, beyond the lists above:

- **A stability promise.** Editions (`edition = "2027"`) would let the language change without breaking existing code.
- **Interoperability.** Calling C, and being called from C, is how a new language joins existing systems.
- **Real programs.** A compiler that has only compiled its own tests and examples is not yet well tested.
- **Reproducible benchmarks.** The benchmarks in `bench/` come with their runner, so anyone can measure again.
- **A security process.** Somewhere to report vulnerabilities, and a policy for fixing them.
