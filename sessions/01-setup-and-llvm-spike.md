# Sitting 1: setup and LLVM spike

**Goal:** a Rust workspace that builds in WSL, a test runner for `.ae` files, and proof that we can emit and link a native binary through LLVM.

**Done when:**

- `aether --version` prints the version.
- `cargo test` runs the `.ae` test runner, and at least one test passes.
- The LLVM spike builds a "hello" object with `inkwell`, links it with `lld`, runs it, and a test checks its output.
- `DEVELOPING.md` lists the exact setup steps that worked, with versions.

## 1. Toolchain (ask before installing)

Check what's already there first: `rustc --version`, `cargo --version`, `llvm-config --version`, `ld.lld --version`, `cc --version`.

Expected installs inside WSL Ubuntu:

- Rust through rustup (`curl https://sh.rustup.rs -sSf | sh`), plus `build-essential`.
- LLVM from apt.llvm.org (`llvm.sh <version>`), plus `llvm-<v>-dev`, `libpolly-<v>-dev`, `lld-<v>`, `libzstd-dev`, `zlib1g-dev`.

**Pinning the version:** check crates.io for the latest `inkwell` and the highest `llvmNN-N` feature it offers. Pick the newest LLVM major that both `inkwell` supports and apt.llvm.org packages for this Ubuntu release. Record it in:

- `rust-toolchain.toml`, pinning the Rust version you used;
- the `inkwell` feature in `Cargo.toml`;
- `DEVELOPING.md`;
- `LLVM_SYS_<NN>_PREFIX`, if `llvm-sys` can't find LLVM on its own.

## 2. Workspace

Put a `Cargo.toml` at the repo root that defines the workspace:

| Crate | Purpose for now |
| --- | --- |
| `compiler/aether` | The `aether` binary. `--version`, plus `aether check <file.ae>`, which for now only reads the file and reports "not implemented" in the diagnostic format below |
| `compiler/aether_diag` | A diagnostic type (code, message, file, line and column, labels) and plain-text rendering. Small, but the format test files will depend on it |
| `compiler/aether_tests` | The `.ae` test runner (see 3) |
| `spikes/llvm_hello` | The LLVM spike (see 4) |

Add `/target/` to `.gitignore`. Use edition 2024 if the pinned toolchain supports it.

## 3. Test runner for `.ae` files

This follows the style of rustc's UI tests:

- Tests live in `tests/ui/**/*.ae`.
- A header comment sets the mode: `//@ check-pass`, `//@ check-fail` or `//@ run-pass`.
- Expected output sits next to each test as `name.stderr` or `name.stdout`.
- The runner runs the built `aether` binary, normalises paths, and diffs against the expected files.
- `BLESS=1 cargo test` rewrites the expected files.
- It runs as a normal `cargo test` integration test, either with `harness = false` or by generating one test per file.
- Seed it with two tests: one passing `check` and one that fails with the "not implemented" diagnostic.

## 4. LLVM spike

In `spikes/llvm_hello`:

1. Build a module with `inkwell` that declares `puts` and defines `main`, which calls `puts("hello from aether")` and returns 0.
2. Verify the module, and write an object file for the host triple through `TargetMachine`.
3. Link it with `ld.lld`. If that's awkward without the C runtime, link with `cc -fuse-ld=lld`, and note which one was used.
4. Run the result. An integration test checks the output.

Also dump the textual IR to the test's output directory. That makes checking the AIR to LLVM lowering easier later.

## 5. Check-in to record

- LLVM version and `inkwell` version chosen, and why.
- Did anything fight us (llvm-sys discovery, linking, WSL file speed)?
- Time taken against the plan's one sitting.

Write these in a "Done" section at the end of this file. Then list the changed files for the owner to review. **Don't commit.**

## Done

**Built:**

- **Workspace** (`Cargo.toml`, edition 2024, Rust 1.100.1 pinned in `rust-toolchain.toml`):
  - `compiler/aether`: the `aether` command. It has `--version`, `--help` and a stub `check`, which accepts a file of only comments and otherwise stops at the first code with `E0001`. Exit codes: 0 ok, 1 errors, 2 misuse.
  - `compiler/aether_diag`: diagnostics with codes, locations, labels and notes, rendered in a rustc-like format.
  - `compiler/aether_tests`: the `.ae` UI test runner. It supports the `//@ check-pass | check-fail | run-pass` directives, `.stderr` and `.stdout` expectations, `BLESS=1`, path filters, and a line diff when output differs. It runs from `compiler/aether/tests/ui.rs` (with `harness = false`).
  - `spikes/llvm_hello`: builds `main() { puts("hello from aether") }` with inkwell, verifies it, writes `.ll` and `.o`, links with `cc -fuse-ld=lld`, then runs it.
- **Tests:** 3 seed UI tests (2 pass, and `run/hello.ae` is ignored until the backend exists), 5 unit tests, and 1 spike test. `cargo test`, `cargo clippy --all-targets` and `cargo fmt --check` are all clean. I also checked that a wrong expectation fails with a readable diff, and that the binary's `.comment` section reports Homebrew LLD as the linker.
- **Docs:** `DEVELOPING.md` (setup, versions, commands, UI test format) and `rustfmt.toml` (max width 110).

**Decided:**

- **LLVM 23.1 with `inkwell` 0.11 (`llvm23-1`).** It's the newest LLVM that `inkwell` supports, and it was already installed through Homebrew, so no apt.llvm.org packages and no `sudo` were needed. lld 23.1 came from `brew install lld`.
- **Only the x86 and WebAssembly LLVM targets are enabled for now.** ARM gets added when a real board does.
- **The spike links through `cc`,** because it needs libc for `puts`. The real backend will call `ld.lld` directly once the runtime replaces libc.

**What fought us:**

- The WSL `stable` Rust toolchain was corrupted: the `rustc` binary was missing, and `rustup` hit rename conflicts when repairing it. Uninstalling it was blocked, so I installed 1.100.1 alongside it and pinned that version. The broken `stable` is still there and can be removed with `rustup toolchain uninstall stable`.
- Nothing else: `llvm-sys` found LLVM through `llvm-config` with no extra setup. A clean build takes about 13 s, with output on the Linux file system.

**Time:** one sitting, as planned.

**Left for the owner:**

- Add `export CARGO_TARGET_DIR=$HOME/.cache/aether-target` to `~/.zshrc`. I didn't edit files outside the repo.
- Optionally, remove the broken `stable` toolchain.
