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
cargo build                              # everything
cargo test                               # unit tests, .ae UI tests, LLVM spike
cargo test --test ui                     # only the .ae tests
cargo test --test ui -- check/           # .ae tests whose path contains "check/"
BLESS=1 cargo test --test ui             # accept new compiler output as expected
cargo clippy --workspace --all-targets
cargo fmt --all
$CARGO_TARGET_DIR/debug/aether --version
```

## Workspace

| Crate | What it is |
| --- | --- |
| `compiler/aether` | The `aether` command: `--version`, `--help`, `check`, `report`, `check --message-format json`, and `debug parse`, `debug parse-stmts`, `debug resolve` and `debug types` for tests |
| `compiler/aether_syntax` | Spans, the unit table, tokens, the lexer, the AST, the parser and an AST printer |
| `compiler/aether_resolve` | Loading a program's modules (the entry file and its imports, plus the built-in `boards.SimSat`) and name resolution |
| `compiler/aether_types` | Types: the `Ty` representation, lowering written types, item signatures, attributes and derives, the type checker |
| `compiler/aether_analysis` | The checks after typing: moves, lexical borrows, where borrows may be kept, peripheral ownership, effects, the real-time rules and fault handlers, memory budgets and the schedule (with both reports) |
| `compiler/aether_diag` | Diagnostics, rendered as text or JSON |
| `compiler/aether_tests` | The `.ae` UI test runner, run by `compiler/aether/tests/ui.rs` |
| `spikes/llvm_hello` | Proof that inkwell → object → lld → binary works. Deleted once the real backend exists |

## UI tests

Each `tests/ui/**/*.ae` file is one test. A `//@` line at the top sets the mode:

| Directive | Meaning |
| --- | --- |
| `//@ check-pass` | `aether check` must exit 0 |
| `//@ check-fail` | `aether check` must exit 1 (errors in the program) |
| `//@ run-pass` | Build and run. Ignored until the backend exists |
| `//@ report: memory`, `//@ report: schedule` | `aether report <kind>` must exit 0 |

Two optional modifiers:

- `//@ known-bug: <when>` marks a test whose expected output is written ahead of the compiler. A mismatch is reported as ignored; a match fails, so the line gets removed.
- `//@ debug: <stage>` runs `aether debug <stage>` instead of `check`, with `check-pass` or `check-fail`. They test one compiler stage while `check` still stops early.
  - `parse` and `parse-stmts` parse the file as items, or as a list of statements, and print the AST as S-expressions, or the errors.
  - `resolve` loads and resolves the program and lists what each name refers to, one per line: `line:column name -> meaning`.
  - `types` prints every item's signature, with written types lowered (aliases expanded) and constants evaluated: `const` values, enum discriminants, packet sizes, task timing and budgets. Under each function and task it lists the local bindings with their checked types, and under each task its `owns` names (`{unknown}` marks a binding whose type has an error).

Modules that tests import go in an `auxiliary/` directory next to them (`import auxiliary.sensors`). The runner doesn't treat files there as tests.

Expected output goes next to the test in `name.stderr` and `name.stdout`. A missing file means no output is expected. `BLESS=1` writes these files from the actual output, so check the diff before accepting it.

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

The spike links with `cc -fuse-ld=lld`. The hello program uses `puts` from the C library, and `cc` knows where libc and the C start-up files live. For the simulator and embedded targets, the Aether runtime replaces libc, and the backend will call `ld.lld` directly.
