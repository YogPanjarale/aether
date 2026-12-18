# Sitting 141: Windows, W1

The owner asked for as much of the Windows version as can be done from WSL. This is W1 of `WINDOWS.md`: a native program built in WSL as a Windows `.exe`.

**Done when:** `aether build --target windows` makes an `.exe` that runs, and native examples without sockets print the same as on Linux.

## Done

- **The toolchain**, checked first, since it was the plan's biggest unknown:
  - `rustup target add x86_64-pc-windows-msvc` (a small download);
  - `lld-link` from Homebrew's LLVM;
  - this PC's Visual Studio 2022 build tools and Windows SDK 10.0.26100, through `/mnt/c`.
  - A Rust "hello" linked this way runs from WSL.
  - **One snag:** Microsoft's files are named `kernel32.Lib` and `WS2_32.Lib`, and `lld-link` on Linux matches names exactly. The compiler keeps a folder of lower-case links to them next to the runtime.
- **The compiler:**
  - `Target::Windows` (triple `x86_64-pc-windows-msvc`, O3 in release like native, no cycle counting).
  - `aether build --target windows`, which is a usage error for programs that aren't native.
  - `link_windows`, which finds the libraries under `/mnt/c` or in `AETHER_WINDOWS_LIBS`.
  - `windows_runtime_library` (`aether_rt.lib`, or `AETHER_RT_WINDOWS_LIB`).
  - `cargo build-windows`.
- **The runtime:**
  - The program's own code linked as it was; only the runtime's 20 Linux calls were missing.
  - Each `mod sys` in `os.rs`, `cores.rs` and `net.rs` now has a `#[cfg(windows)]` set of stubs that fail, and the code around them already copes:
    - the loop sleeps between releases (its fallback when the waiter can't be made);
    - `net.tcp` calls return `Failed`;
    - the core count is held at 1.
  - Linux builds are unchanged.
- **Checked:**
  - `hello`, `batcher`, `tally` and `store` (which writes files) print the same on Windows as on Linux.
  - `kv`, `echo`, `ws-echo` and `ground` say they can't listen.
  - Periodic releases land within about half a millisecond of 20 ms apart.
- **Tests:** `compiler/aether/tests/windows.rs` builds a periodic program for Windows and runs it through WSL's interop. It counts the releases, and skips, saying why, without `lld-link` or WSL. It also checks that a real-time program is refused.
- **Results:** full suite 592 passed; fmt and clippy are clean, including clippy on the runtime's Windows build.

## Left

- **W2, sockets:** Winsock behind `net.rs`'s `sys`, and a waiter on a completion port with high-resolution timers. Until then the loop sleeps.
- **Ctrl-C** should end the program between steps, with exit 130, through `SetConsoleCtrlHandler`. Today Windows ends it at once.
- **Smaller items:**
  - `/STACK` from the stack budget;
  - the UI tests' native cases on Windows;
  - the console's UTF-8 code page.
