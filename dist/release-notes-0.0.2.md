# Aether 0.0.2 (pre-release)

The Aether compiler in one archive for Linux x86-64 (WSL works too), with LLVM and its linker built in and the runtimes for every target. You don't need Rust, a C compiler, Homebrew or Visual Studio.

Install it, or update to it, with one line:

```sh
curl -fsSL https://raw.githubusercontent.com/YogPanjarale/aether/main/dist/install.sh | sh
```

The script checks your system and the archive's SHA-256, unpacks it in `~/.aether`, and prints the line to add to `PATH`. To do it by hand:

```sh
curl -LO https://github.com/YogPanjarale/aether/releases/download/v0.0.2/aether-0.0.2-linux-x86_64.tar.xz
curl -LO https://github.com/YogPanjarale/aether/releases/download/v0.0.2/aether-0.0.2-linux-x86_64.tar.xz.sha256
sha256sum -c aether-0.0.2-linux-x86_64.tar.xz.sha256
mkdir -p ~/.local && tar -xJf aether-0.0.2-linux-x86_64.tar.xz -C ~/.local
export PATH="$HOME/.local/aether-0.0.2-linux-x86_64/bin:$PATH"   # add this line to ~/.bashrc or ~/.zshrc to keep it
aether --version
```

On Windows, install WSL with Ubuntu 24.04 (`wsl --install -d Ubuntu-24.04`) and run these steps inside it.

## New since 0.0.1

- **Units for forces:** `g` and `kg`, `N`, `kN` and `lbf`, `N*s`, `kN*s` and `lbf*s`, `m/s^2`, `Pa` and `kPa`. `thrust * time / mass` is a speed, and adding a force to an impulse is an error.
- **Clearer messages:** errors no longer name the project's milestones, and an unknown unit is reported as one.
- **Timing that wasn't checked is reported.** The simulator and `aether report schedule` say when a task ran for longer than its `@wcet`, by the simulator's cost model. `aether check` warns (`W0606`) when only some of a system's tasks have `@wcet`.
- **Conversion help that works:** a float turned into an integer with `as`, and a quantity scaled by an integer, now suggest a form the compiler accepts. `assert`, `requires` and `ensures`, which aren't built, say what to write instead.
- **A period, `min_interval` or deadline of 0** is an error (`E0102`). `every 0 s` used to run for ever at one instant.
- **Fixed:** `buf[a..b].len()` and other methods called straight on a slice crashed the compiler.
- **An install script,** and a skill that teaches coding agents Aether (`skills/aether/` in the repository).
- **The guide** now says on each page what is built and what is only designed, with two new pages: what Aether checks and what it can't, and four real accidents.

## What it builds

| Command | Makes |
| --- | --- |
| `aether sim app.ae` | Runs a real-time program on the simulated satellite board |
| `aether build app.ae` (`@profile(native)`) | A Linux program: one static executable, linked against musl, that runs on any x86-64 Linux |
| `aether build --target windows app.ae` | A Windows `.exe`, linked against MinGW-w64. It needs nothing installed on the Windows machine |
| `aether build app.ae` (`@profile(wasm_browser)`) | A `.wasm` module for a web page, with its JavaScript loader and `.d.ts` types |
| `aether build` / `aether flash` for the Shrike-Lite | An RP2040 `.uf2` image |

`check`, the reports (`report memory`, `schedule`, `assumptions` and, for web pages, `size`), `explain`, `fmt`, `new` and `query` work as described in `SPEC.md`. The [guide](https://yogpanjarale.github.io/aether/) and the course at `/course/` on the same site teach the language.

## Known limits

- **Only a Linux x86-64 host.** There's no compiler for Windows or macOS yet, but WSL works.
- **The compiler needs a recent Linux and a few system libraries:** it was built on Ubuntu 24.04, needs glibc 2.39 or later, and links `libffi`, `libzstd`, `libz`, `libstdc++` and `libxml2` with ICU 74, as Ubuntu 24.04 ships them. Ubuntu 24.04 (or WSL with it) is the system it was tried on; other distributions may lack that ICU version. `apt install libffi8 libzstd1 libxml2` installs them. The programs it builds are static and need none of these.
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
