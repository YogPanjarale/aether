# Sitting 144: distribution D2, static musl and lld built in

**The goal (DISTRIBUTION.md):** linking needs no outside program, and native Linux programs are static musl executables (the owner's choice, 2026-12-19).

## Done

- **musl** (`aether_llvm/src/link.rs`):
  - `cargo build-os` builds the native runtime for `x86_64-unknown-linux-musl`.
  - Native programs link statically with `ld.lld` against musl's `libc.a`, `libunwind.a` and start-up files. These come from a release's `lib/aether/musl/`, from `AETHER_MUSL_DIR`, or from Rust's musl target. `rustc` is asked with `+<toolchain the compiler was built with>`, so it works outside the repository.
  - A release's simulator runtime is built for musl too, so `aether sim` from a release needs no `cc`.
  - During development, the simulator runtime is still built for glibc and linked with `cc`.
  - `rust-toolchain.toml` lists the musl target.
- **lld built in** (`bundled-lld` feature):
  - `aether_llvm/src/lld.cpp` calls `lld::lldMain` for ELF, COFF and WebAssembly, and captures lld's messages. `build.rs` compiles it with `g++` and links lld's static libraries.
  - Every link goes through `lld()`:
    - `AETHER_LLD`, `AETHER_LLD_LINK` or `AETHER_WASM_LD` picks an outside linker;
    - otherwise, the built-in lld when the feature is on;
    - otherwise, the tool on `PATH`, as before.
  - One link runs at a time, because lld keeps global state.
  - Homebrew ships lld only as shared libraries, so the static ones are built from LLVM 23.1.7's sources in `~/.cache/aether-lld`. The steps are in DEVELOPING.md.
- **`dist/build.sh`:**
  - builds the compiler with `bundled-lld` and the simulator runtime for musl, in its own target folder;
  - copies musl's files into `lib/aether/musl/` and strips the runtimes' debug sections.
- **`dist/smoke.sh`:**
  - runs with only `/usr/bin:/bin` on `PATH`, so no Homebrew linkers and no Rust toolchain;
  - also builds the RP2040 `blink` example and checks that the native program is statically linked.
- **Test:** `aether/tests/dist.rs` now builds and runs a native program from a fake release folder. A development simulator runtime is glibc, so it can't stand in for a release's.

## Results

- **The smoke test passes with no outside linker:** `check`, `sim`, a native program built and run (static), a web page, a Windows `.exe` and an RP2040 `.uf2`.
- **Size:** the archive is 45 MB (`.tar.xz`), 199 MB unpacked.

  | Part | Size |
  | --- | --- |
  | `bin/aether` | 142 MB |
  | `sim` runtime | 14 MB |
  | `linux-x86_64` runtime | 14 MB |
  | `windows-x86_64` runtime | 13 MB |
  | `musl` | 6.4 MB |
  | `rp2040` runtime | 5.9 MB |
  | `wasm32` runtime | 5.0 MB |

  The compiler was 68 MB without lld. lld's LTO support brings in all of LLVM's code generation, for every target Homebrew's LLVM was built with.
- **Speed: musl's allocator is slower.** Release builds, best of 5 runs each, on this PC:

  | Benchmark | glibc runtime | musl runtime |
  | --- | --- | --- |
  | `bench/hashmap` | 216 ms | 254 ms (about 18% slower) |
  | `bench/sieve` | 36 ms | 34 ms |

  `bench/RESULTS.md` was measured with the glibc runtime and hasn't been rerun.
- **Tests:** full suite 597 passed (without the feature). fmt is clean; clippy is clean with and without `bundled-lld`.
- **Not committed.** The commit window ended while lld was building (the PC slept from about 2:40 to 12:20).

## Left

- **Size:** build lld without the targets we don't use, or limit LLVM's targets to x86, ARM and WebAssembly. That could bring the compiler near its old size.
- **The allocator:** give the native runtime a faster allocator than musl's. Then rerun `bench/` and update RESULTS.md.
- **The compiler's own shared libraries:** `libffi`, `libz`, `libzstd` and `libstdc++`. A fresh Linux may lack `libffi` or `libzstd`, so link them statically, or build the compiler against musl as well (D4).
- **D3:** Windows with MinGW, no Visual Studio. **D4:** a clean container, CI and an install script.
