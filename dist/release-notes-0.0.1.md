# Aether 0.0.1 (pre-release)

The first downloadable build of the Aether compiler: one archive for Linux x86-64 (WSL works too). It holds the compiler, with LLVM and its linker built in, and the runtimes for every target. You don't need Rust, a C compiler, Homebrew or Visual Studio.

```sh
tar -xJf aether-0.0.1-linux-x86_64.tar.xz
export PATH="$PWD/aether-0.0.1-linux-x86_64/bin:$PATH"
aether --version
```

`sha256sum -c aether-0.0.1-linux-x86_64.tar.xz.sha256` checks the download.

## What it builds

| Command | Makes |
| --- | --- |
| `aether sim app.ae` | Runs a real-time program on the simulated satellite board |
| `aether build app.ae` (`@profile(native)`) | A Linux program: one static executable, linked against musl, that runs on any x86-64 Linux |
| `aether build --target windows app.ae` | A Windows `.exe`, linked against MinGW-w64. It needs nothing installed on the Windows machine |
| `aether build app.ae` (`@profile(wasm_browser)`) | A `.wasm` module for a web page, with its JavaScript loader and `.d.ts` types |
| `aether build` / `aether flash` for the Shrike-Lite | An RP2040 `.uf2` image |

`check`, the reports (`report memory`, `schedule`, `effects`, ...), `explain`, `fmt`, `new` and `query` work as described in `SPEC.md`. The [guide](https://yogpanjarale.github.io/aether/) and the course at `/course/` on the same site teach the language.

## Known limits

- **Only a Linux x86-64 host.** There's no compiler for Windows or macOS yet, but WSL works.
- **The compiler needs a few system libraries:** `libffi`, `libzstd`, `libz` and `libstdc++`. Most Linux systems have them. On a minimal one, install them, for example `apt install libffi8 libzstd1`.
- **Windows programs have no sockets yet:** `net.tcp` and `net.ws` calls fail with `Failed`. Tasks with deadlines of 1 ms or so can miss them on Windows. Files, timers, the console and Ctrl-C work. Tried on Windows 11.
- **Native Linux programs use musl's allocator.** It's slower than glibc's: about 18% on the `hashmap` benchmark.
- **The archive is 47 MB** (about 200 MB unpacked). The compiler carries all of LLVM's targets; that will shrink.
- **The schedule and stack analyses check what you declare.** They're not guarantees of safety, or of hard real-time behaviour on real hardware.

## Contents

| Path | What |
| --- | --- |
| `bin/aether` | The compiler, with LLVM 23 and lld inside |
| `lib/aether/sim/` | The simulator's runtime |
| `lib/aether/linux-x86_64/` | The runtime for native Linux programs |
| `lib/aether/musl/` | musl's C library and start-up files, from Rust's musl target |
| `lib/aether/windows-x86_64/` | The runtime for Windows programs, plus MinGW-w64's libraries (`mingw/`, with `GCC-WARNING.txt`) |
| `lib/aether/wasm32/` | The runtime for web pages |
| `lib/aether/rp2040/` | The runtime for the RP2040 |
| `LICENSE`, `README.md` | Aether is MIT-licensed. LLVM, lld, musl and MinGW-w64, included in the archive, keep their own licences |
