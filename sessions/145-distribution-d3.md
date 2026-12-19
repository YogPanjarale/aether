# Sitting 145: distribution D3, Windows through MinGW-w64, and a release

**The goal (DISTRIBUTION.md):** Windows programs build with no Visual Studio, and there's a first release archive. On 2026-12-19 the owner asked for a release by 3pm.

## Done

- **Windows on MinGW-w64:**
  - The runtime and generated code target `x86_64-pc-windows-gnu`.
  - `link_windows` runs lld's MinGW driver (`ld.lld -m i386pep`) with `crt2.o`, the objects, the runtime, and MinGW-w64's libraries (`MINGW_FILES`, `WINDOWS_LIBS` in `aether_llvm/src/link.rs`). The C runtime is `msvcrt.dll`, which every Windows has.
  - The libraries come from a release's `lib/aether/windows-x86_64/mingw/`, from `AETHER_MINGW_DIR`, or from Rust's `windows-gnu` target plus its `rust-mingw` package. The package is a 5 MB download, unpacked in `~/.cache/aether-mingw`.
  - The Visual Studio code is gone: library folders under `/mnt/c`, lower-case links and `lld-link`.
  - `bundled-lld` gains lld's MinGW driver (`lldMinGW`).
- **The release script** builds the Windows runtime every time and ships the MinGW files with `GCC-WARNING.txt`, the licence note for `libgcc`.
- **Tried on real Windows:** a Claude session on the owner's Windows 11 PC (build 26300; no Visual Studio, only the VC++ redistributable) ran the `.exe` files from sitting 141. WINDOWS.md has the results:
  - a console Ctrl-C gives `stopped by SIGINT` and exit 130;
  - ticks are within 1 ms;
  - files work;
  - `batcher` hits the known 1 ms `TimingFault`;
  - the socket examples fail cleanly.

## Left

- **Run the MinGW-linked `.exe` files on that Windows PC** (sent to the Windows session).
- **D4:** a clean-container test, CI, and an install script.
- **The compiler's own shared libraries** (`libffi`, `libzstd`).
- **W2:** sockets with `mio`.
