# Sitting 143: distribution D1, runtimes next to the compiler

**The goal (DISTRIBUTION.md):** a release archive whose unpacked `aether` builds every kind of program with no Rust or Cargo build folder around it.

**The owner's decisions, 2026-12-19:**
- distribution comes before Windows W2;
- Linux native programs link statically with bundled musl (D2);
- Windows sockets use `mio` (W2). It's compiled into the prebuilt runtime, so users still need no Rust.

## Done

- **The compiler looks in the release layout first** (`aether_llvm/src/link.rs`): `<bin>/../lib/aether/<target>/`. Targets are `sim`, `linux-x86_64`, `windows-x86_64`, `wasm32` and `rp2040`, named by `bundle_name`. After that it tries the `AETHER_RT_*` variables and Cargo's build folder, as before, so development doesn't change.
- **`dist/build.sh`:**
  - builds the compiler and every runtime in release mode, and copies them into `dist/out/aether-<version>-linux-x86_64/`;
  - strips the compiler, runs the smoke test and writes a `.tar.xz`;
  - includes the Windows runtime only when Rust's Windows target is installed.
  - `dist/out/` is ignored by git.
- **`dist/smoke.sh`:** copies an unpacked release to a temporary folder, unsets the `AETHER_RT_*` variables, and checks a simulated program, a native Linux program (built and run), a web page and a Windows `.exe`.
- **Test:** `aether/tests/dist.rs`. A copy of `aether` in a fake release folder finds the simulator runtime there, and fails without it.

## Results

- `dist/build.sh` passes its smoke test in under 2 minutes.
- **The archive is 33 MB** (`.tar.xz`), **143 MB unpacked:**

  | Part | Size |
  | --- | --- |
  | `bin/aether` | 68 MB |
  | `sim` runtime | 24 MB |
  | `linux-x86_64` runtime | 23 MB |
  | `windows-x86_64` runtime | 13 MB |
  | `rp2040` runtime | 8.8 MB |
  | `wasm32` runtime | 7.6 MB |

  The runtimes aren't stripped yet.
- **Tests:** full suite 597 passed; fmt and clippy are clean.

## Left (D2 onwards)

- **Linking still uses outside tools:** `cc` with `lld` for native Linux programs, Homebrew's `lld-link` and Visual Studio's libraries for Windows, `ld.lld` for the RP2040 and `wasm-ld` for the web. The smoke test passes here because this machine has them. **D2:** bundle `lld`, with Linux on musl. **D3:** Windows through MinGW.
- **Testing on a clean machine** (a container with no Rust, Homebrew or Visual Studio) is D4.
- **Size:** strip the runtimes' debug sections; consider leaving the simulator runtime's debug copy out.
