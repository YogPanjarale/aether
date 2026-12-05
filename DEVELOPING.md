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
| `compiler/aether` | The `aether` command: `--version`, `--help`, `check`, `report`, and `debug parse` and `debug parse-stmts` for tests |
| `compiler/aether_syntax` | Spans, the unit table, tokens, the lexer, the AST, the parser and an AST printer |
| `compiler/aether_diag` | Diagnostics and their text rendering |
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
- `//@ debug: parse` or `//@ debug: parse-stmts` runs `aether debug parse` or `aether debug parse-stmts` instead of `check`, with `check-pass` or `check-fail`. They parse the file as items, or as a list of statements, and print the AST as S-expressions, or the errors. They test the parser while `check` still stops after parsing.

Expected output goes next to the test in `name.stderr` and `name.stdout`. A missing file means no output is expected. `BLESS=1` writes these files from the actual output, so check the diff before accepting it.

## Linking

The spike links with `cc -fuse-ld=lld`. The hello program uses `puts` from the C library, and `cc` knows where libc and the C start-up files live. For the simulator and embedded targets, the Aether runtime replaces libc, and the backend will call `ld.lld` directly.
