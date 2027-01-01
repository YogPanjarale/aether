# Distribution: one download, no Rust needed

**The goal:** a user downloads one archive, puts `aether` on their PATH, and can check, build, simulate and run programs. They need no Rust, Cargo, Homebrew, C compiler or Visual Studio. The compiler stays written in Rust; only people working on Aether itself need the Rust toolchain. The model is Zig's: one self-contained archive per platform.

**Status:** D1 (sitting 143), D2 (sitting 144) and D3 (sitting 145) are done. The owner decided on 2026-12-19 to do this before Windows W2, to link Linux native programs statically with musl, and to use `mio` for Windows sockets (compiled into the prebuilt runtime, so users still need no Rust). D4 has started: `.github/workflows/release.yml` builds the archive on GitHub and publishes it when a `v*` tag is pushed. It published v0.0.1 that way. The install script is written (`dist/install.sh`, sitting 153). Still to do in D4: the archive tested in a clean container, and the extension offering a download.

## Today

**What already works:**
- **Built programs are standalone.** The runtime and Rust's standard library are compiled into them, and Linux programs are static (musl), so they need nothing installed on Linux, on Windows 10 and 11, or in a browser.
- **LLVM is already inside the compiler.** `ldd` on the `aether` binary shows no LLVM libraries.

- **The compiler is a download** (v0.0.1, Linux x86-64). It finds its runtimes next to itself (D1), and links Linux, Windows, WebAssembly and RP2040 programs with the `lld` inside it (D2, D3). Users need no Rust, `cc`, `ld.lld`, `wasm-ld`, `lld-link` or Visual Studio.
- **One line installs it** (D4): `dist/install.sh`, once it's on `main`.

**What users still need:**
- **A recent Linux:** x86-64 with glibc 2.39 or later, which in practice means Ubuntu 24.04, alone or in WSL. There's no compiler for Windows (`WINDOWS.md`), macOS or ARM.
- **A few shared libraries** the compiler links: `libffi`, `libzstd`, `libz`, `libstdc++` and `libxml2`, with ICU 74. `sudo apt install libffi8 libzstd1 libxml2` adds the ones Ubuntu 24.04 may lack. Other distributions may not have that ICU version. Linking them statically would remove this need.

**What still needs the developer's tools:** building the compiler itself from source (Rust, LLVM 23, lld's libraries and MinGW-w64's: `DEVELOPING.md`).

## The design

1. **One archive per host:** `aether-<version>-linux-x86_64.tar.xz`, later `-windows-x86_64.zip` and `-macos-arm64.tar.xz`.

   ```text
   aether/
     bin/aether                      the compiler, with LLVM and lld linked in
     lib/aether/
       sim/libaether_rt.a            the simulator's runtime
       linux-x86_64/libaether_rt.a   native programs (debug and release builds)
       windows-x86_64/libaether_rt.a native programs for Windows (MinGW-w64)
       windows-x86_64/mingw/         the MinGW-w64 import libraries and C runtime objects
       wasm32/libaether_rt.a         web pages
       rp2040/libaether_rt.a, rp2040.ld
     share/aether/std/               the standard modules (today they're compiled in; keep it that way if possible)
   ```

2. **The compiler finds its runtimes next to itself first:** `<bin>/../lib/aether/<target>/`. After that it tries the `AETHER_RT_*` variables, then Cargo's build folder, which keeps today's development workflow working.

3. **Linking without outside tools:** `lld` is linked into `aether` as a library, so it can link ELF (Linux, RP2040), COFF (Windows) and WebAssembly itself. No `cc`, `ld.lld`, `lld-link` or `wasm-ld` needs to be installed.
   - **On Linux:** link against the system's C library with a fixed set of start files and arguments, in place of `cc`. The start files (`crt1.o` and the rest) come from the system's glibc development package, which isn't always installed. **Open question:** bundle musl, and link native programs statically (fully standalone, and no glibc version problems), or keep glibc and ask for `libc6-dev`. Zig bundles both. Recommendation: musl static by default.

4. **Windows without Visual Studio:**
   - Build the Windows runtime for Rust's `x86_64-pc-windows-gnullvm` target instead of `-msvc`.
   - Ship the MinGW-w64 import libraries and C runtime objects, a few megabytes and freely redistributable, in `lib/aether/windows-x86_64/mingw/`, as Zig does.
   - Programs then link with the bundled `lld` on any host, Linux included, with nothing from Microsoft installed.
   - **Cost:** W1 used `-msvc` with this PC's Visual Studio. Switching costs little now and more later. PDB debug information (W6) is still possible with `lld`.

5. **Making the archives:**
   - A script (`dist/build.sh`) builds the compiler in release mode, every runtime, and the archive, then runs the archive in a clean container with no Rust installed: `aether new`, `check`, `build`, `sim`, and a Windows build.
   - **CI:** a job run by hand, or on a version tag, not on every push.

6. **Installing:** `dist/install.sh` (`curl … | sh`) checks the system and the download, unpacks each version in `~/.aether/versions/`, and points the link `~/.aether/current` at the one in use. It prints the PATH line and leaves the shell's profile alone. Unpacking by hand works too. Later, a PowerShell twin once the compiler runs on Windows, and the VS Code extension offers to download the compiler when it can't find one.

## Sittings

| # | Sitting | Done when |
| --- | --- | --- |
| D1 | **Runtimes next to the compiler.** The `lib/aether/<target>/` lookup, and `dist/build.sh` making the archive layout. | A compiler unpacked from the archive builds every kind of program, with Cargo's build folder deleted. |
| D2 | **The built-in linker.** `lld` linked into `aether`, for ELF, COFF and WebAssembly, replacing `cc`, `ld.lld`, `lld-link` and `wasm-ld`. The musl-or-glibc decision for Linux. | Linking needs no outside program. |
| D3 | **Windows with MinGW.** The runtime on `x86_64-pc-windows-gnullvm`, with the bundled MinGW libraries. | `aether build --target windows` works in a container with no Rust, Visual Studio or Homebrew. |
| D4 | **The clean-machine test and CI.** The release workflow (done). The install script (done, sitting 153). The archive tested in a fresh container. The extension offers a download. | A new user goes from download to a running program in a few commands. |

About four sittings. Windows W2 (sockets) can come before or after. D3 changes how Windows programs are linked, not the runtime's socket code, so the two don't block each other.

## Open questions

1. **Linux native programs:** static with bundled musl (recommended: fully standalone), or dynamic against the system's glibc.
2. **Linking `lld` into the compiler:** use LLVM's `lld` libraries through a small C++ shim, or carry the `lld` executable in `bin/` next to `aether`. The second is simpler and nearly as good, so it's a reasonable first step.
3. **macOS:** a later host and target, needing `ld64.lld` and Apple's SDK stubs, which have their own licensing questions.
