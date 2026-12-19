# Aether: notes for Claude

Aether is a systems programming language for satellites, robots and flight controllers, then WebAssembly and native servers. Memory, timing, concurrency, hardware access and physical units are checked by the compiler. **Status:** the design is written (`docs/`); the compiler is being built now, following `PLAN.md`.

## Start here

1. Read `PLAN.md` (milestones and sittings), and `SPEC.md` for anything the compiler does.
2. Read the brief for the current sitting in `sessions/` (the highest number without a "Done" section is the current one).
3. Do the work in the brief, then append a "Done" section to it: what was built, what was decided, what's left.

## Working rules

- **Never commit or push.** The owner reviews and commits. Leave changes in the working tree and list them at the end.
- Every sitting ends with `cargo test` passing. If something can't be finished, say so plainly and write it in the brief.
- Ask before big downloads (over about 1 GB), before installing system packages with `sudo`, and before changing anything outside this folder.
- Don't invent results, benchmarks or team members in docs. Don't claim guaranteed safety or hard real-time guarantees.
- Keep the plan honest: if a sitting takes longer than planned, update the running count in `PLAN.md` rather than hiding it.

## Environment

- Development happens in **WSL (Ubuntu)**. The repo lives on the Windows drive at `/mnt/d/Projects/fun/langs/bank`.
- Builds on `/mnt/d` are slow, so put build output on the Linux file system: `export CARGO_TARGET_DIR=$HOME/.cache/aether-target` (add it to `~/.zshrc`; the shell is zsh).
- Rust is pinned in `rust-toolchain.toml`. LLVM 23 and lld come from Homebrew. Setup and versions are in `DEVELOPING.md`.
- Line endings are LF (`.gitattributes`). Don't let tools write CRLF.
- The guide in `docs/` is built with Node (`cd docs && npm install && npm run build`). It's separate from the compiler, except that its "Try it in the browser" page compiles the web examples with `aether` when it can find it (`docs/README.md`).

## Layout

| Path | Contents |
| --- | --- |
| `PLAN.md` | Milestones M1 (satellite demo), M2 (browser), M3 (native), sitting by sitting |
| `SPEC.md` | The M1 language: what the compiler accepts, rejects and prints. Wins over the guide for M1 |
| `DISTRIBUTION.md` | The plan for one self-contained download per platform, so users need no Rust toolchain (D1–D3 done: `dist/build.sh`) |
| `WINDOWS.md` | The plan for Windows: building programs for it, and the compiler running on it (not started) |
| `QUICKSTART.md`, `DEMO.md` | Building the compiler and a first program; the 5-minute M1 demo (`examples/obc/demo.sh`) and the M2 demo (`examples/web/demo.sh`) |
| `examples/obc/` | The M1 demo program |
| `sessions/` | One brief per sitting, plus what was done |
| `docs/` | The language guide (the design reference for the compiler) |
| `design-system/`, `proposal/` | Brand files and the competition proposal; leave alone unless asked |
| `compiler/` | The Rust workspace: `aether` (the command), `aether_syntax` (spans, tokens, lexer, parser), `aether_resolve` (module loading, name resolution, and the standard modules written in Aether, in `std/`: `web.dom`, `net.ws`, `net.tcp`, `net.ws_server` and `io.fs`), `aether_types` (types, signatures, the type checker), `aether_analysis` (moves, borrows, peripheral ownership, effects, real-time rules, memory budgets and the schedule, and both reports), `aether_air` (AIR: lowering, async state machines, dump, validator, the backend interface), `aether_llvm` (the LLVM backend: layouts, calls, faults and drops, built-ins, system tables, linking, the JavaScript boundary and generated loader; tests run in LLVM's JIT), `aether_diag`, `aether_tests` |
| `runtime/aether_rt/` | The runtime: `no_std` core (scheduler, channels, pools, faults, log lines, CCSDS, the UART link and ground side) the simulator platform behind the `sim` feature (threads, scripts, the command line, the WebSocket bridge), the RP2040 platform behind `rp2040` (start-up, clocks, preemptive scheduler, pins, ADC, USB serial; `cargo build-rp2040`), the browser platform behind `browser` (WebAssembly on the page's event loop; `cargo build-browser`), and the Linux platform behind `os` (native programs on the real clock, an `epoll` event loop shared with the browser's; `cargo build-os`). `aether build` and `aether sim` link it as `libaether_rt.a` |
| `course/` | The Aether course: ten chapters and three appendices (`src/chapters/`), with every program and its recorded output (`examples/`). `src/build.py` prints the PDFs; the guide's build makes the web pages (`docs/course.js`) |
| `examples/web/` | Programs for web pages (`@profile(wasm_browser)`, M2): `aether build` makes a `.wasm` module, its `.js` loader and `.d.ts` types |
| `examples/native/` | Programs for `@profile(native)` (M3): `aether build` makes a Linux program, `aether sim` runs them on the simulator |
| `examples/shrike/` | Programs for the Shrike-Lite board (RP2040), including the demo (`obc/`): `aether flash` puts them on it, `aether monitor` shows their output |
| `hardware/shrike-backup/` | The board's original MicroPython files. Ignored by git; never commit them |
| `editors/vscode/` | The VS Code extension: TextMate grammar, file icon, inline errors from `aether check`. The guide highlights with the same grammar |
| `tests/ui/` | `.ae` test programs with expected output (see `DEVELOPING.md`) |

## Architecture (decided, see `PLAN.md`)

Rust compiler. Source → AST → typed AST → AIR → backend interface → LLVM through `inkwell` → object files → `lld`. No C backend. Runtime in Rust `no_std`: a portable core plus a platform layer (simulator, browser, OS).
