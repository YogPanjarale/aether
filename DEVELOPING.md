# Developing the Aether compiler

These are the steps that worked in sitting 1 (December 2026). The compiler is developed in WSL on Ubuntu 24.04, and the repo stays on the Windows drive at `/mnt/d/Projects/fun/langs/bank`.

## Versions

| Tool | Version | From |
| --- | --- | --- |
| Rust | 1.100.1, pinned in `rust-toolchain.toml` | rustup |
| LLVM | 23.1 | Homebrew on Linux (`brew install llvm`) |
| lld | 23.1 | Homebrew (`brew install lld`) |
| `inkwell` | 0.11, feature `llvm23-1` | crates.io |
| `llvm-sys` | 231.0 (pulled in by `inkwell`) | crates.io |
| C compiler | GCC 13.3 (`cc`), used only to drive the link | Ubuntu `build-essential` |

`inkwell` 0.11 supports LLVM 18 to 23. We use 23, the newest, which is also the version already installed through Homebrew. To change it, change the `llvmNN-N` feature in the root `Cargo.toml` and install the matching LLVM.

## Setup

```bash
# Rust: rustup picks up rust-toolchain.toml and installs 1.100.1 on first use
curl https://sh.rustup.rs -sSf | sh

# LLVM and lld (Homebrew needs no sudo)
brew install llvm lld
llvm-config --version     # 23.1.x
ld.lld --version          # Homebrew LLD 23.1.x

# Keep build output off /mnt/d, which is slow: add to ~/.zshrc (or ~/.bashrc)
export CARGO_TARGET_DIR=$HOME/.cache/aether-target
```

`llvm-sys` finds LLVM through the `llvm-config` on `PATH`. If it picks the wrong one, set `LLVM_SYS_231_PREFIX=$(brew --prefix llvm)`.

## Everyday commands

```bash
cargo build                              # everything, including the runtime library
cargo build-rp2040                       # the runtime for the Shrike-Lite board (RP2040)
cargo build-browser                      # the runtime for web pages (wasm32)
cargo build-os                           # the runtime for native programs on Linux (musl, static)
cargo build-os --release                 # its release build, which `aether build --release` prefers
cargo build-windows                      # the runtime for `aether build --target windows` (WINDOWS.md), for MinGW-w64
cargo test                               # unit tests, .ae UI tests (run-pass too)
cargo test --test ui                     # only the .ae tests
cargo test --test ui -- check/           # .ae tests whose path contains "check/"
BLESS=1 cargo test --test ui             # accept new compiler output as expected
cargo test --test course                 # the course's recorded outputs (`-- 08/` for one chapter)
cargo clippy --workspace --all-targets
cargo fmt --all
$CARGO_TARGET_DIR/debug/aether --version
$CARGO_TARGET_DIR/debug/aether build examples/obc/src/main.ae && build/main --for 10s
```

## Workspace

| Crate | What it is |
| --- | --- |
| `compiler/aether` | The `aether` command: `--version`, `--help`, `check`, `report`, `check --message-format json`, `build`, and `debug parse`, `debug parse-stmts`, `debug resolve`, `debug types`, `debug air` and `debug llvm` for tests |
| `compiler/aether_syntax` | Spans, the unit table, tokens, the lexer, the AST, the parser and an AST printer |
| `compiler/aether_resolve` | Loading a program's modules (the entry file and its imports, plus the built-in `boards.SimSat`) and name resolution |
| `compiler/aether_types` | Types: the `Ty` representation, lowering written types, item signatures, attributes and derives, the type checker |
| `compiler/aether_analysis` | The checks after typing: moves, lexical borrows, where borrows may be kept, peripheral ownership, effects, the real-time rules and fault handlers, memory budgets and the schedule (with both reports) |
| `compiler/aether_air` | AIR, the intermediate representation backends start from: lowering a checked program into one control-flow graph per function, the text dump, the validator, and the backend interface (see below) |
| `compiler/aether_llvm` | The LLVM backend: AIR to LLVM IR through `inkwell`, object files, and linking with the runtime. The crate documentation gives the layouts, the calling convention and the runtime functions compiled code calls |
| `compiler/aether_diag` | Diagnostics, rendered as text or JSON |
| `compiler/aether_tests` | The `.ae` UI test runner, run by `compiler/aether/tests/ui.rs` |
| `runtime/aether_rt` | The runtime, `no_std` with a `sim` feature (on by default) for the simulator: the scheduler on simulated time (each task on its own thread, one running at a time; deadlines raise `TimingFault`; `--timing` prints measured times), the UART links and the ground side that decodes packets, simulation scripts, channels, pools, faults, log lines, CCSDS counters and CRC, the SimSat stand-ins, and `aether_rt_main`. Built as `libaether_rt.a` |

## UI tests

Each `tests/ui/**/*.ae` file is one test. A `//@` line at the top sets the mode:

| Directive | Meaning |
| --- | --- |
| `//@ check-pass` | `aether check` must exit 0 |
| `//@ check-fail` | `aether check` must exit 1 (errors in the program) |
| `//@ build-fail` | `aether build --no-link` must exit 1: for errors found after code generation, such as `E0501` (stack over budget) |
| `//@ run-pass` | The program runs in LLVM's JIT (`aether sim --jit`), and its stdout, less `sim`'s summary line, is compared with `name.stdout`. The release build is built with `aether build`, which must succeed silently, and run as well, and must give the same output, so each test also compares the JIT with a linked program. `//@ run-for: 400ms` sets its `--for` (default `1s`), `//@ run-exit: 1` the exit code it must give (default 0), and `//@ script: name.sim` a simulation script next to the test (`--script`) |
| `//@ report: memory`, `//@ report: schedule` | `aether report <kind>` must exit 0. It gets the runtime too, since `report schedule` runs programs with tasks that lack `@wcet` |

Two optional modifiers:

- `//@ known-bug: <when>` marks a test whose expected output is written ahead of the compiler. A mismatch is reported as ignored; a match fails, so the line gets removed.
- `//@ debug: <stage>` runs `aether debug <stage>` instead of `check`, with `check-pass` or `check-fail`. They test one compiler stage while `check` still stops early.
  - `parse` and `parse-stmts` parse the file as items, or as a list of statements, and print the AST as S-expressions, or the errors.
  - `resolve` loads and resolves the program and lists what each name refers to, one per line: `line:column name -> meaning`.
  - `types` prints every item's signature, with written types lowered (aliases expanded) and constants evaluated: `const` values, enum discriminants, packet sizes, task timing and budgets. Under each function and task it lists the local bindings with their checked types, and under each task its `owns` names (`{unknown}` marks a binding whose type has an error).
  - `air` checks the program, lowers it to AIR and prints it (see "AIR" below). It exits 1 if the check fails, or if the AIR is malformed, which is a compiler bug.

Modules that tests import go in an `auxiliary/` directory next to them (`import auxiliary.sensors`). The runner doesn't treat files there as tests.

Expected output goes next to the test in `name.stderr` and `name.stdout`. A missing file means no output is expected. `BLESS=1` writes these files from the actual output, so check the diff before accepting it.

## The course's recorded outputs

`course/examples/**/*.out` hold the outputs the course prints: blocks of a `$ command` line, what it printed, and `(exit code N)` if that wasn't 0. `course/src/run_examples.py` records them, and `compiler/aether/tests/course.rs` checks them. It runs each recorded `aether check`, `explain`, `report`, `sim`, `new` and `fmt` command with bash in a temporary copy of the example's folder, several recordings at once, and compares the output. `BLESS=1 cargo test --test course` rewrites the blocks that differ, so review the diff.

Commands that need Node or the network, that only build a program, that run or list a built one, or that print sizes (which depend on how the runtime was built) are skipped. The test lists them by reason, and fails if it checks fewer commands than `MIN_CHECKED`.

## Tests on GitHub

`.github/workflows/test.yml` runs `cargo fmt --check`, clippy (warnings are errors) and `cargo test --workspace` on pull requests and on pushes to main that touch the compiler, the runtime, the tests or the examples. It can also be run by hand from the Actions tab. What the tests need, there or on a new machine:

- **LLVM 23 and lld:** `llvm-config`, `ld.lld` and `wasm-ld` on the `PATH`.
- **The simulator's runtime next to the compiler:** run `cargo build` before `cargo test`. Without it, eight tests in `build.rs` fail, most of them with "can't find the runtime library". The tests build the other runtimes themselves, in `target/ui-runtime`.
- **The crates already downloaded:** those builds are `--offline`, so run `cargo fetch` first on a new machine.
- **Node 22 or later.** Without it, the web tests fail.

The tests that need `gdb`, a headless Chromium or Windows (through WSL) say so and skip that part when it's missing.

## AIR

`compiler/aether_air` lowers a program that passed `aether check` into AIR, and every backend starts from AIR. The crate documentation (`src/lib.rs`) describes the model. In short:

- **Functions:** each one is a control-flow graph over numbered locals (`_0` is the return value, then the parameters), as in rustc's MIR.
- **Types:** these are representations. Range types are their base integer, quantities are `f32`, and `Duration` and `Instant` are `i64` nanoseconds.
- **Checks:** integer overflow, division by zero, and index and slice bounds are explicit `assert`s. An index check is left out when the index's known interval proves it in bounds.
- **Raising:** a raise ends the activation. Calls, asserts and raises have unwind edges to cleanup blocks, which drop the live `Owned` values (each with a drop flag), so pool slots return.
- **Built-in operations:** channels, pools, collections, peripherals, `log`, `clock` and `encode` are calls to built-ins that the runtime implements.
- **Systems:** these are data. Each task has `setup` (its `owns`), `init` (its `state`) and `body` functions.

`aether debug air <file>` prints AIR. `validate::module` checks that every place fits its type, that assignments and calls match, and that the control flow is sound. `aether debug air` and the backend interface both run it.

**The demo script.** `examples/obc/demo.sh` (followed by `DEMO.md`) is run by `the_demo_script_runs_as_recorded` in `compiler/aether/tests/build.rs`, and its output compared with `examples/obc/demo.expected`. A change to diagnostics, reports or the simulator usually changes it: `BLESS=1 cargo test -p aether --test build` rewrites it, so review the diff. The script needs bash, GNU sed and diff.

The demo's AIR is recorded in `compiler/aether_air/tests/obc.air` and compared by `cargo test -p aether_air`. `BLESS=1 cargo test -p aether_air` rewrites it, so review the diff. `tests/ui/air/` has smaller programs, one per area.

**The LLVM backend** (`compiler/aether_llvm`) is the one backend. `aether build <file>` writes `build/<name>.o` and links the program `build/<name>` (`--release` optimises, `--out-dir` moves them, `--no-link` stops at the object file), and `aether debug llvm <file>` prints the unoptimised IR. A raise is a status flag every function returns, not LLVM's exception unwinding. `Vec`, `Ring`, `clamp`, `try_from`, `from_counts` and packet encoding compile inline; channels, pools, peripherals, `log`, `clock` and `fault_log` call the runtime (the list is `aether_llvm::RUNTIME`). Each system becomes tables the runtime's scheduler reads, and the program gets a `main` that calls `aether_rt_main`.

**Stack sizes** come from LLVM: the backend gives every function the attribute `"warn-stack-size"="0"`, collects LLVM's "stack frame size" warnings with a diagnostic handler (through `llvm-sys`, which inkwell doesn't wrap), and adds up the deepest call path (`aether_llvm/src/stack.rs`). `aether report memory` compiles the debug build in memory to fill its stack table; `aether build` checks `E0501` for the build it makes.

Its tests (`cargo test -p aether_llvm`) run compiled code in LLVM's JIT. The programs are in `compiler/aether_llvm/tests/programs/`, and the tests stand in for the runtime: they record each raise and each pool slot returned, count cycles into a dummy counter, and never preempt. One test compiles every program in the demo and `tests/ui` that passes `check`, and has LLVM verify the result. Whole programs, with the real runtime, are tested by `tests/ui/run/` and by `compiler/aether/tests/build.rs`, which builds the demo and runs it for 5 simulated seconds.

**Backends** implement `aether_air::backend::Backend`: a name, the targets they support (`SimSat`, `Wasm32`, `Host`), and `build(request) -> Output`, which writes object files and reports stack frame sizes. The driver goes through `backend::build`, which validates the module and checks the target first.

## Editor support

`editors/vscode/` is the VS Code extension: a TextMate grammar, a language configuration, the `.ae` file icon, and a small runtime (`src/`, no dependencies) that runs `aether check --message-format json` on open and save and shows the errors inline.

```sh
cd editors/vscode
npm install
npm test                 # grammar scope tests, then the inline-error tests (node --test)
npm run package          # writes aether.vsix
```

The guide's site highlights `aether` blocks with the same grammar (`docs/theme/highlight.js`), so a grammar change shows up in both. `cargo test` checks that the grammar's keywords and units match the lexer (`compiler/aether_syntax/tests/editor_grammar.rs`).

## Linking

`aether build` links simulator programs with `cc -fuse-ld=lld`: the program's object file, the runtime library, and what Rust's `std` needs on Linux (`-lpthread -ldl -lm -lc`). The simulator runtime uses `std`, so `cc` supplies libc and the C start-up files. `AETHER_CC` replaces `cc`.

**Static musl (from sitting 144).** Native programs, and every program built by a release (DISTRIBUTION.md), link statically against musl with `ld.lld`: `crt1.o`, `crti.o` and `crtbegin.o`, the objects, the runtime, `libunwind.a` and `libc.a`, then `crtend.o` and `crtn.o`. musl's files come from a release's `lib/aether/musl/`, from `AETHER_MUSL_DIR`, or from Rust's musl target (`rustup target add x86_64-unknown-linux-musl`, which `rust-toolchain.toml` lists). The program runs on any x86-64 Linux, with no C compiler or glibc files needed to build it. `AETHER_LLD` replaces `ld.lld`.

**lld built in (`bundled-lld`, from sitting 144).** With the `aether` crate's `bundled-lld` feature, `aether` links in its own process with LLVM's lld (`compiler/aether_llvm/src/lld.cpp`), for ELF, COFF and WebAssembly, so no `ld.lld`, `lld-link` or `wasm-ld` is needed. `AETHER_LLD`, `AETHER_LLD_LINK` and `AETHER_WASM_LD` still pick an outside linker. Homebrew's lld has only shared libraries, so the static ones are built from LLVM's sources once (about 170 MB to download; the build takes a few minutes):

```bash
mkdir -p ~/.cache/aether-lld && cd ~/.cache/aether-lld
curl -LO https://github.com/llvm/llvm-project/releases/download/llvmorg-23.1.7/llvm-project-23.1.7.src.tar.xz
tar -xJf llvm-project-23.1.7.src.tar.xz llvm-project-23.1.7.src/{lld,cmake,libunwind/include,llvm/utils/lit}
printf 'list(APPEND CMAKE_MODULE_PATH %s)\nfind_package(zstd)\n' "$(brew --prefix llvm)/lib/cmake/llvm" > zstd.cmake
cmake -S llvm-project-23.1.7.src/lld -B build -DCMAKE_BUILD_TYPE=Release \
  -DCMAKE_C_COMPILER=gcc -DCMAKE_CXX_COMPILER=g++ \
  -DLLVM_DIR="$(brew --prefix llvm)/lib/cmake/llvm" -DCMAKE_PREFIX_PATH="$(brew --prefix zstd)" \
  -DCMAKE_PROJECT_INCLUDE=$PWD/zstd.cmake -DBUILD_SHARED_LIBS=OFF -DLLVM_INCLUDE_TESTS=OFF
make -C build -j"$(nproc)" lldCommon lldELF lldCOFF lldMinGW lldWasm
cd - && LLVM_CONFIG="$(brew --prefix llvm)/bin/llvm-config" cargo build --release -p aether --features bundled-lld
```

**Windows programs (MinGW-w64, from sitting 145).** `aether build --target windows` links with lld's MinGW driver (`ld.lld -m i386pep`) against MinGW-w64 instead of Visual Studio's libraries. In development the files come from two places:
- **`crt2.o`** comes from Rust's `x86_64-pc-windows-gnu` target, which `rust-toolchain.toml` lists.
- **The libraries** come from Rust's `rust-mingw` package. rustup installs that only on Windows hosts, so unpack it once:

  ```bash
  mkdir -p ~/.cache/aether-mingw && cd ~/.cache/aether-mingw
  curl -LO https://static.rust-lang.org/dist/rust-mingw-1.100.1-x86_64-pc-windows-gnu.tar.xz   # 5 MB
  tar -xJf rust-mingw-1.100.1-x86_64-pc-windows-gnu.tar.xz
  ```

`AETHER_MINGW_DIR` names one folder holding all of them instead. A release keeps them in `lib/aether/windows-x86_64/mingw/`, with `GCC-WARNING.txt`, the licence note for `libgcc`.

`g++` matches the system `libstdc++` the compiler already uses. `AETHER_LLD_DIR` and `AETHER_LLD_SRC` point the build at another build folder or source tree (`compiler/aether_llvm/build.rs`). `dist/build.sh` builds the release this way. On GitHub, `.github/workflows/release.yml` runs it on a pushed `vX.Y.Z` tag, taking LLVM 23 and lld's static libraries from apt.llvm.org instead (`AETHER_LLD_DIR=AETHER_LLD_SRC=/usr/lib/llvm-23`), and publishes the archive with `dist/release-notes-X.Y.Z.md` as the release's text. Run it by hand from the Actions tab to build without publishing. For embedded targets, the runtime will be `no_std` without the `sim` feature, and the backend will call `ld.lld` directly.

**Web pages (wasm32, M2).** A program whose systems have `@profile(wasm_browser)` is compiled for `wasm32-unknown-unknown` and linked by `wasm-ld` (from the same LLVM install as `ld.lld`; `AETHER_WASM_LD` overrides) with the browser runtime: `aether_rt` with the `browser` feature, built by `cargo build-browser` into `$CARGO_TARGET_DIR/wasm32-unknown-unknown/debug/` (`AETHER_RT_WASM_LIB` overrides). The Rust target comes with the pinned toolchain. `aether build` also writes the loader `<name>.js` (`compiler/aether_llvm/src/link.rs`, `loader`). The tests run WebAssembly with **Node** (22 or later), which the guide's build already needs; without `node` on the `PATH` the web test fails and says so. Some tests also open the example pages in a **headless Chromium** over the DevTools protocol (`compiler/aether/tests/browser.mjs`). They use `AETHER_HEADLESS` if it's set, otherwise Playwright's headless shell in `~/.cache/ms-playwright/`, otherwise `chromium` or `google-chrome` on the `PATH`. Without one, they print a warning and skip the browser part. `npx playwright install chromium-headless-shell` fetches one (about 100 MB).

**Native programs on Linux (M3).** A program whose systems have `@profile(native)` is compiled for the host and linked like a simulator program, but with the operating-system runtime: `aether_rt` with the `os` feature, without `sim`. `cargo build-os` builds it for `x86_64-unknown-linux-musl` (glibc before sitting 144), named explicitly so that it lands in `$CARGO_TARGET_DIR/x86_64-unknown-linux-musl/debug/` and doesn't replace the simulator's library in `$CARGO_TARGET_DIR/debug/`; `AETHER_RT_OS_LIB` overrides. `aether build --release` links the runtime's release build (`cargo build-os --release`, in `.../release/`) when there is one at least as new as the debug build, and the debug build otherwise, as web pages do with the browser runtime. Runtime calls take about half the time in the release build: `bench/hashmap` ran in 162 ms with it and 323 ms without. It runs the tasks on one thread on the real clock (`runtime/aether_rt/src/os.rs`), through the event loop it shares with the browser runtime (`runtime/aether_rt/src/events.rs`). `aether sim` and `aether build --sim` still run native programs on the simulator, and the UI tests use `--sim`, so their output is the same on every run.

**The Shrike-Lite (RP2040).** A program that imports `boards.ShrikeLite` is compiled for `thumbv6m-none-eabi` (Cortex-M0+). It's linked with `ld.lld` directly, using the runtime's linker script (`runtime/aether_rt/rp2040.ld`) and the RP2040 runtime library. That library is `aether_rt` built with the `rp2040` feature, without `sim`. `cargo build-rp2040`, an alias in `.cargo/config.toml`, builds it into `$CARGO_TARGET_DIR/thumbv6m-none-eabi/debug/`, where the compiler looks; `AETHER_RT_RP2040_LIB` overrides. The Rust target comes with the pinned toolchain (`rust-toolchain.toml`). `aether build` writes `<name>.elf` and `<name>.uf2`. `aether flash` copies the `.uf2` file to the board in USB boot mode. A board running an Aether program is restarted into boot mode over its USB serial port; otherwise hold BOOTSEL while plugging it in. In WSL it finds the `RPI-RP2` drive through PowerShell. `aether monitor` reads the board's serial port: in WSL, a PowerShell script opens the `COM` port and passes lines on (`compiler/aether/src/serial.rs`); on Linux it reads `/dev/serial/by-id/usb-Aether_…`. It runs the program's host build with `--ground`, the simulator's ground side reading stdin. `--from <file>` replays a capture, which is how the tests check it without a board. The board's scheduler (`runtime/aether_rt/src/rp2040/sched.rs`) preempts through PendSV and an injected exception frame; its comments explain the mechanism. The board's original MicroPython files are backed up in `hardware/shrike-backup/`, which git ignores; restoring MicroPython means flashing Vicharak's MicroPython `.uf2`.

To check the image without a board: `llvm-readelf -S <name>.elf` should show `.boot2` at `0x10000000` and `.vector_table` at `0x10000100`. The test `shrike_lite_programs_build_for_the_rp2040` checks the same in the `.uf2` file.

**Finding the runtime:** `AETHER_RT_LIB` names `libaether_rt.a` if set. Otherwise the compiler looks next to its own binary, where `cargo build` leaves it (`$CARGO_TARGET_DIR/debug/`). A missing library is an error that says how to build it.

**In tests:** the UI runner and `build.rs` build the runtime with a nested `cargo build -p aether_rt` into `$CARGO_TARGET_DIR/ui-runtime`, a separate target directory, because `cargo test` keeps the main one locked. Then they pass it to the compiler as `AETHER_RT_LIB`.
