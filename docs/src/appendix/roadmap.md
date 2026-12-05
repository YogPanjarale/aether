# Implementation roadmap and estimate

This page describes how Aether will be built and how long each stage is likely to take. The estimates are planning figures, not commitments. They assume engineers who are comfortable with compilers or systems programming, and they should be revisited after the first milestone, when real velocity is known.

## Summary

| Milestone | Scope | Effort | Calendar time |
| --- | --- | --- | --- |
| **Minimum demo** | Narrowest compiler that runs the satellite demo and its four rejections | 25–35 person-weeks | 2.5–3.5 months with 3 full-time engineers |
| **Competition prototype** | The prototype described in the proposal: core language, all four analyses, AIR, LLVM, host runtime, simulated board | 45–73 person-weeks | 5–7 months with 3 full-time engineers; 12–18 months solo |
| **Aether 0.1** | The core language and analyses, one microcontroller target, one RTOS, the browser target, basic editor support | 3.5–5.5 engineer-years beyond the prototype | 18–30 months from the start with 3–4 engineers |
| **Aether 0.2** | Networking (HTTP, WebSockets, MQTT, topics), DOM bindings and `#html`, `aether dev`, browser code splitting, operators, tagged literals, derives, macros and replaceable runtimes | 32–52 engineer-months beyond 0.1 | 12–18 months after 0.1 with 3–4 engineers, or 24–36 months from the start with 5–6 engineers working on two tracks |
| **Aether 0.3** | Schemas, services, parameter tables, interface import and export, app slots and delta updates | 25–39 engineer-months beyond 0.2 | 8–13 months after 0.2 with 3 engineers |
| **Aether 0.4** | Native performance: heaps and growable collections, threads, multi-core executors, `unsafe`, SIMD, durable I/O, macOS and Windows, debugger and profiler support | 44–69 engineer-months | 12–18 months with 4 engineers; can start after 0.1, in parallel with 0.2 and 0.3 |
| **Aether 1.0** | Stable language and library on all three target families, SMT proofs, WCET tool integration, mature tooling | Large, open-ended | 6–8 years from the start with a team of 6–12 |

A person-week is one person working full time for a week. Part-time contributors scale the calendar accordingly: four students at roughly half time are about two full-time engineers.

For context, established languages took years to reach 1.0. These dates are approximate: Go's design began in 2007 and Go 1 shipped in 2012, Rust began as a personal project in 2006 and reached 1.0 in 2015, and Gleam started around 2016 and reached 1.0 in 2024. Aether's narrower domain helps, but its analyses add work those languages did not have.

## How the compiler will be built

| Decision | Choice | Why |
| --- | --- | --- |
| Implementation language | Rust | Strong ecosystem for compilers (`inkwell` for LLVM, `ariadne` or `codespan` for diagnostics) and memory safety in the compiler itself |
| Lexer and parser | Hand-written recursive descent | Best error recovery and diagnostics; the grammar is small |
| Backend | AIR → a small backend interface → LLVM IR via `inkwell`; LLVM and `lld` bundled into release builds | LLVM supplies optimisation and every target from one backend; the interface leaves room for a faster debug backend later, as rustc does |
| Stack sizes | From LLVM's emitted frame sizes | The resource analyzer needs real numbers, not source estimates |
| Runtime, first version | Rust `no_std` behind a C ABI | Faster than writing it in Aether before Aether compiles; rewritten in Aether later |
| Schedule analysis | Classic response-time analysis for fixed priorities | Well understood, easy to explain in reports |
| Contract checking, first version | Interval and range analysis plus runtime checks | SMT-based proof is a later milestone |
| TLS | Bind existing libraries: an embedded TLS library on microcontrollers, the OS library on Linux, the browser in WebAssembly | Never write cryptography; it is the one component where a new implementation is pure risk |
| Embedded TCP/IP | Bind an existing stack (for example `smoltcp`) through the runtime | A TCP/IP stack is years of work; Aether's value is in the declarations and accounting around it |
| WebAssembly | LLVM's `wasm32` backend; the compiler generates the JavaScript glue and `.d.ts` files | Same AIR → LLVM path as every other target |
| Macros | Run in the existing compile-time interpreter | One sandbox for `const fn`, literals, derives and macros |

## Competition prototype: breakdown

| Component | Person-weeks | Notes |
| --- | --- | --- |
| Lexer, parser, AST, diagnostics infrastructure | 4–6 | Source spans and error recovery from day one |
| Name resolution and modules | 2–3 | |
| Type checker: structs, enums, simple generics, units, range types | 6–10 | Units and range types add real work beyond a basic checker |
| Ownership and borrow checker: moves, flow-sensitive borrows, `from` | 5–8 | The largest technical risk; see below |
| Effect inference and checking | 2–4 | Small fixed effect set |
| Resource analyzer: call graphs, stack, pools, budgets | 3–5 | Needs a feedback path from LLVM frame sizes |
| Concurrency analyzer: systems, endpoints, priorities, response time | 3–5 | Periodic tasks and channels only |
| AIR design and lowering from the typed AST | 4–6 | |
| LLVM code generation | 5–8 | Host target only for the prototype |
| Host runtime: scheduler, channels, pools, supervision | 3–5 | Simulated time |
| Hardware DSL (`device`, `board`) and the `SimSat` board | 2–4 | |
| Packets with CCSDS encoding | 1–2 | |
| CLI and reports (`build`, `check`, `report`, `sim`) | 2–3 | |
| Demo program, test suite, polish | 3–4 | |
| **Total** | **45–73** | About 11–17 person-months |

Add 15–25 % contingency to whichever end of the range you plan against. The low end assumes experienced compiler engineers and few redesigns; the high end assumes a team learning as it goes.

### A three-person, six-month plan

| Month | Frontend | Analysis | Backend and runtime |
| --- | --- | --- | --- |
| 1 | Lexer, parser, AST, diagnostics | Type system specification, AIR design | Runtime design, host scheduler, channels |
| 2 | Name resolution, modules | Type checker: core types, units, ranges | Pools, supervision, `SimSat` board |
| 3 | Generics, system and task syntax | Ownership and borrow checker | AIR lowering |
| 4 | `device`, `board` and `packet` syntax | Borrow checker, effect analysis | LLVM code generation |
| 5 | CLI, report formatting | Resource and concurrency analyzers | Code generation, runtime integration |
| 6 | Demo program, documentation | Diagnostic quality | Simulation scripts, buffer for slippage |

The critical path runs parser → type checker → AIR → code generation. Everything in the analysis column can lag a little without delaying a demo, which is why the borrow checker can start in month 3.

### Minimum demo: what to cut

If the competition date is closer than six months, cut scope rather than quality:

- **Generics**: only the built-in collections are generic; user code is monomorphic.
- **Borrowing**: lexical borrows only, with no flow sensitivity. Some valid programs will be rejected, which is acceptable for a demo.
- **Contracts**: runtime checks only; report everything as *checked*.
- **Async**: replace the async downlink task with a low-priority periodic task.
- **Protocols**: plain channels only; keep `packet` for CCSDS encoding.
- **LLVM risk**: get `inkwell` building and linking a test object in the very first session, so toolchain problems surface before any compiler code depends on them.

These cuts bring the effort to roughly 25–35 person-weeks while still demonstrating all four compile-time rejections and both reports.

### Optional stretch: the satellite in a browser

If the core prototype is on schedule at the end of month 4, one addition shows off networking, WebAssembly and pay-for-what-you-use in a single demo: the simulated satellite publishes housekeeping over MQTT, and a browser page decodes it with the same `packet` definition, compiled to WebAssembly.

| Work | Person-weeks | Shortcut |
| --- | --- | --- |
| Host MQTT client and `topic"..."` literals | 2–3 | Wrap an existing Rust MQTT library in the runtime; QoS 0 and 1 only |
| Minimal `wasm-browser` target | 3–5 | LLVM `wasm32` output, hand-written JavaScript glue, executor on the browser event loop, a handful of DOM calls |
| Dashboard page | 1–2 | Plain DOM calls; no `#html` macro |
| **Total** | **6–10** | |

Leave macros, HTTP and the generated DOM bindings out of the prototype entirely. They are valuable, but none of them is needed to tell the story, and each is a project of its own.

## From prototype to Aether 0.1

| Work | Engineer-months |
| --- | --- |
| Full traits, generics and effect polymorphism | 4–6 |
| Complete borrow checker with good diagnostics | 4–6 |
| Async functions, the executor, `select` and timeouts | 3–5 |
| Protocols and flow checking | 2–4 |
| Contracts: range analysis, invariants, reports | 3–5 |
| Modes, supervision and the fault log | 2–3 |
| ARM Cortex-M target: startup code, linker scripts, interrupts | 3–5 |
| One RTOS binding (FreeRTOS or Zephyr) | 2–4 |
| `wasm-browser` profile: runtime, event-loop executor, JavaScript glue | 3–5 |
| Standard library: collections, formatting, units, `link`, `ccsds`, `net` | 6–10 |
| Language server, formatter, `aether test` and the simulator scripting language | 5–8 |
| Specification, documentation, test suite and fuzzing | 4–6 |
| **Total** | **41–67** (about 3.4–5.6 engineer-years) |

## From 0.1 to 0.2: networking, web and extensibility

| Work | Engineer-months |
| --- | --- |
| `network` declarations, socket accounting, embedded stack integration | 2–4 |
| TLS bindings for three environments | 1–2 |
| HTTP/1.1 client and server, URLs, `#route` | 3–5 |
| WebSockets | 1–2 |
| JSON and CBOR derives | 1–2 |
| In-system topics and their analysis | 2–3 |
| MQTT 3.1.1 and 5.0 client, typed topics, bridges | 3–4 |
| `aether dev` for the simulator and the browser | 2–4 |
| Browser code splitting (`@load(lazy)`) and `.d.ts` generation | 2–3 |
| `web.dom` from WebIDL, `#html` | 3–4 |
| Operator traits, tagged literals, compile-time reflection, `@derivable` | 3–4 |
| Macros: token API, `quote`, hygiene, `aether expand`, diagnostics through expansions, editor support | 4–6 |
| Replaceable runtime services (`@runtime`) | 2–3 |
| Size report and `--why` | 1–2 |
| Interoperability testing against real brokers, servers and browsers; fuzzing every parser | 2–4 |
| **Total** | **32–52** (about 2.7–4.3 engineer-years) |

The networking and web work is largely independent of the analyses, which is why it can run as a second track with its own engineers. The macro system is the exception: it touches the parser, diagnostics and the language server, so it should be built by the people who own those.

## From 0.2 to 0.3: schemas, contracts and app slots

| Work | Engineer-months |
| --- | --- |
| `schema` declarations, `Proto` wire codec, bounded decoding, `MAX_WIRE_SIZE` | 3–4 |
| `schema.lock` and the compatibility checker, including units, scales and capacities | 2–3 |
| `.proto` import and export, TypeScript export | 2–3 |
| `service`: handlers, clients, deadlines, streaming; Connect over HTTP/1.1 | 3–4 |
| Service transports over MQTT 5 and over a `link` | 1–2 |
| Build-time configuration and parameter tables (staging, commit, persistence, ranges in the schedule analysis) | 2–4 |
| Interface formats: JSON Schema, OpenAPI, AsyncAPI, XTCE, COSMOS, DBC import and export | 3–5 |
| `aether interface check` and drift detection | 1–2 |
| Delta updates to hardware and A/B partitions | 2–3 |
| App slots: contracts, separate analysis, CPU reservations, MPU isolation, signed deployment, rollback | 6–9 |
| **Total** | **25–39** (about 2.1–3.3 engineer-years) |

Two pieces are worth pulling earlier. **SVD import** (1–2 engineer-months) already appears in the hardware chapter and speeds up every board bring-up, so it belongs in 0.1. **Parameter tables** may be needed by the first real mission well before 0.3; they depend only on schemas and the schedule analysis, not on services.

For the competition prototype, the cheapest addition from this section is the compatibility check: a `schema` with field numbers, a lock file, and the `E1404` unit-change error take about 2–3 person-weeks on top of the prototype and make a memorable demo. Everything else here waits.

## From 0.3 to 0.4: native performance

Writing databases, brokers and game engines in Aether needs a set of features that embedded code does not. They are numbered 0.4, but they depend only on 0.1 and can be built in parallel with 0.2 and 0.3 by a separate track.

| Work | Engineer-months |
| --- | --- |
| Heaps, arenas, slabs, growable collections, `Box`, `Arc`, `dyn Trait` | 5–8 |
| Threads, `Send` and `Share`, scoped threads, parallel iterators, atomics, the `sync` library | 6–9 |
| Multi-core executors (work-stealing, thread-per-core), `TaskGroup`, `io_uring`, IOCP and `kqueue` backends | 6–10 |
| `unsafe`, raw pointers, `@safety`, the unsafe report and policy | 3–4 |
| SIMD, `@multiversion`, layout attributes, intrinsics, inline assembly | 4–6 |
| Async files, `Pending` and `Durable`, direct I/O, buffer pools | 3–5 |
| macOS and Windows targets | 4–6 |
| Debug information, debugger pretty-printers, profiler integration, `aether bench` | 4–6 |
| C header import for calling existing libraries | 3–5 |
| `gpu` (WebGPU) bindings for native and browser | 6–10 |
| **Total** | **44–69** (about 3.7–5.8 engineer-years) |

### Building the databases

The databases are applications written in Aether, not parts of the language, but they are the best possible test of it. Each guide has its own breakdown:

| Project | Needs | Rough effort once the language is ready |
| --- | --- | --- |
| [Redis-like store](../databases/kv-store.md) | Heaps, collections, thread-per-core, sockets, durable files | 16–25 person-weeks for a useful subset |
| [Document database](../databases/document-db.md) | All of 0.4, schemas, WebSockets, the browser target | 47–75 person-weeks for a first version |
| [Graph database](../databases/graph-db.md) | All of 0.4, schemas, macros | 49–81 person-weeks for a first version |

If the Redis-like store is the first goal, build the subset of 0.4 it needs first: heaps and collections, the thread-per-core executor with `io_uring` sockets, and durable files. That subset is about 20–30 engineer-months on top of 0.1, and the store then doubles as the compiler's main performance benchmark.

## What separates a real language from a toy

Features are not what makes a language usable for databases and games; trust is. These are the things to plan for, beyond the milestone tables:

- **A specification and a stability promise.** Editions (`edition = "2027"`) let the language change without breaking existing code.
- **Tooling people already use.** Debuggers, profilers, editors, CI and package registries must work on day one, not eventually.
- **Interoperability.** Calling C, and being called from C, is how a new language joins existing systems.
- **Real programs.** A compiler that has only compiled its own tests is not yet tested. The databases above, and a game, are as important as any feature.
- **Published, reproducible benchmarks.** Performance claims need a harness anyone can run.
- **A security process.** Somewhere to report vulnerabilities, and a policy for fixing them.

## Risks

| Risk | Why it matters | Mitigation |
| --- | --- | --- |
| Borrow checker complexity | Flow-sensitive borrow checking is hard to get right and harder to explain | Start lexical, keep the `from` model narrow, test heavily against known-good and known-bad programs |
| Effect inference with generics | Effects through generic and higher-order code can get subtle | Keep the effect set small; require explicit effects on `pub` items |
| Stack analysis accuracy | Results must match the optimised code | Read frame sizes back from LLVM; cross-check against measured stack usage in simulation |
| Timing analysis credibility | Reviewers must trust the schedule report | Use standard response-time analysis; label every input that is an assumption |
| Diagnostic quality | A strict compiler with unclear errors is unusable | Treat diagnostics as a feature with its own tests from month 1 |
| General-purpose scope | Competing with Rust, C++ and Zig for databases and games is a much larger undertaking than an embedded language | Keep the embedded and browser milestones first; run native performance as a separate track; let the Redis-like store set priorities |
| App slot isolation | Memory protection units differ between chip families, and analysing base and apps separately must stay sound | Support one MPU family first; begin with signed, trusted apps; test reservations with deliberately misbehaving apps |
| Too many interface formats | Each importer and exporter is small, but there are many, and each has dialects | Ship protobuf, XTCE and DBC first; add the rest on demand; test each against files from real projects |
| Macro power creep | Every macro feature makes code harder to review and tools harder to write | Keep the `#` marker, token-tree input and full re-checking non-negotiable; ship `aether expand` with the first macro |
| Protocol interoperability | Real brokers, servers and browsers disagree with specifications in small ways | Test against several MQTT brokers and the major browsers in CI from the first networking release |
| Networking and web pulling focus from the core | They are visible and fun to build | Keep them in 0.2 and on a separate track; the analyses are what make Aether different |
| Scope growth | The design has many good ideas | Hold the line on the milestone tables above; move anything else to *Planned* |

## What is deliberately later

SMT-based proof of contracts, WCET tool integration, trait objects, borrowing structs, CCSDS transfer frames and COP-1, hardware-in-the-loop testing, additional targets (RISC-V, radiation-tolerant processors), the `wasm-wasi` profile, fleet-wide app deployment, HTTP/2, MQTT-SN, an embedded MQTT broker, DDS and ROS 2 bridges, WebAssembly threads and the Component Model, macros in type positions, profiles as packages, and work toward tool qualification for certified projects. Each is marked *Planned* where it appears in this guide.
