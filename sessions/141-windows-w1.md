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
  - **A Windows waiter** in `os.rs`, added after the first commit:
    - It waits on a high-resolution waitable timer (an ordinary one before Windows 10 1803), and on an event set by a console handler. Ctrl-C and Ctrl-Break count as SIGINT; closing the console, logging off and shutting down count as SIGTERM. The program stops between steps, with exit 130 or 143.
    - The console is set to print UTF-8.
    - Releases measured 20 ms apart within about half a millisecond with it.
    - **Not tried:** WSL doesn't pass a SIGINT on as a console Ctrl-C, so the handler needs one run in a Windows terminal (`tick.exe`, then Ctrl-C: expect `stopped by SIGINT` and exit 130).
  - Linux builds are unchanged.
- **Checked:**
  - `hello`, `batcher`, `tally` and `store` (which writes files) print the same on Windows as on Linux.
  - `kv`, `echo`, `ws-echo` and `ground` say they can't listen.
  - Periodic releases land within about half a millisecond of 20 ms apart.
- **Tests:** `compiler/aether/tests/windows.rs` builds a periodic program for Windows and runs it through WSL's interop. It counts the releases, and skips, saying why, without `lld-link` or WSL. It also checks that a real-time program is refused.
- **Results:** full suite 592 passed; fmt and clippy are clean, including clippy on the runtime's Windows build.

- **Native UI tests on both systems** (built for each, run on the real clock, outputs compared without timestamps):
  - 16 of 24 print the same.
  - 6 differ because of sockets or cores.
  - `clear` and `hash-bound` (1 ms periods and deadlines) raise `TimingFault` on Windows. A timer-then-spin wait cleared it in one run of three and was reverted. The details are in `WINDOWS.md`.

## Left

- **W2, sockets:** Winsock behind `net.rs`'s `sys`, with readiness through AFD polling on a completion port, which the waiter joins.
  - **The trap:** `WSAPoll` reports a socket as writable on every poll, where `epoll` reports it once per change. Copying `epoll`'s edge-triggered behaviour naively would make the loop spin.
  - Socket handles are 64-bit on Windows, and the runtime's socket keys are 32-bit `fd`s.
- **Ctrl-C:** try it in a Windows terminal.
- **Smaller items:**
  - `/STACK` from the stack budget;
  - the UI tests' native cases on Windows;
  - the console's UTF-8 code page.
