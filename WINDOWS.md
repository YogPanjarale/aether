# Windows support: the plan

Aether runs on Linux today: the compiler, the simulator, and native programs (`@profile(native)`). This is how it will also run on Windows. Nothing here is built yet. The plan is in sittings, like `PLAN.md`, and each sitting ends with `cargo test` passing on Linux, as always.

There are two halves, and they can be done in either order:

1. **Programs for Windows:** `aether build` makes a Windows `.exe` from a native program. Most of the work is in the runtime.
2. **The compiler on Windows:** `aether.exe` runs on Windows itself, with `check`, `build`, `sim`, `fmt`, the editor queries, and `flash` for the board.

Programs first: it's where the open questions are, and it can be built and tested from WSL.

## Where it stands

**W1 is done (sitting 141).** `aether build --target windows` builds a native program in WSL as a Windows `.exe`. WSL runs it directly.
- **How it's built** (from sitting 145, DISTRIBUTION.md D3):
  - LLVM emits a COFF object for `x86_64-pc-windows-gnu`.
  - lld's MinGW driver links it with the runtime built by `cargo build-windows`, and with MinGW-w64's start-up object, C runtime (`msvcrt.dll`, on every Windows) and import libraries. Those are the files Rust ships for its `windows-gnu` target, and a release carries them. No Visual Studio or Windows SDK is needed.
  - Sittings 141 to 144 used `x86_64-pc-windows-msvc` and `lld-link` with Visual Studio's libraries from `/mnt/c`.
- **Tried on Windows 11** (sitting 145, by a Claude session on the Windows PC). The programs from sitting 141 were:
  - `hello` and the native examples `hello`, `store` (files) and `tally` ran correctly.
  - A real console Ctrl-C stopped a ticking program with `stopped by SIGINT` and exit 130. Its 500 ms ticks were within 1 ms.
  - `batcher` stopped with an unhandled `TimingFault` after about 0.5 s: the 1 ms deadline problem below.
  - `echo`, `kv`, `ws-echo` and `ground` reported "can't listen ...: Failed" (no sockets until W2). They exit 0, because the examples log the error and return.
- **The MinGW builds tried on the same PC** (sitting 145, built by the 0.0.1 release compiler):
  - Every program ran as before.
  - **Imports:** only DLLs that come with Windows: `msvcrt`, `kernel32`, `ntdll`, `bcryptprimitives`, `userenv`, `ws2_32` and an `api-ms-win-core` set. There's no `VCRUNTIME140` or UCRT import.
  - **Timing:** ticks were within about 0.1 ms. Ctrl-C gives exit 130.
  - **Size:** about 1.35 MB each, against 0.36–0.47 MB with MSVC. The MinGW link doesn't use `--gc-sections` yet.
  - **The 1 ms `TimingFault` is intermittent and comes with both builds.** Over 5 runs of 3 s each, `batcher` faulted once per build. `tally` faulted twice with MSVC and not at all with MinGW, but once in a 5 s run.
- **In the runtime:**
  - **The loop's waiter:** on Windows it waits on a high-resolution waitable timer and an event, which a console handler sets for Ctrl-C, Ctrl-Break and closing the console. The program stops between steps with `[t] stopped by SIGINT` and exit 130, as on Linux. The handler is written but not yet tried: WSL doesn't pass a Ctrl-C on to a Windows program, so it needs one run in a Windows terminal.
  - **The console** prints UTF-8.
  - **Elsewhere:** the Linux calls in `cores.rs` and `net.rs` have Windows stubs that fail, so a program runs on one core and `net.tcp` reports `Failed`.
- **Checked:** the native examples without sockets (`hello`, `batcher`, `tally`, `store`) print the same on Windows as on Linux, and the tick test's releases are 20 ms apart, within about half a millisecond.
- **Compared with Linux:** the 24 native UI test programs were built for both and run on the real clock, and their outputs compared without timestamps.
  - 16 print the same.
  - 6 differ because they use sockets or several cores (W2 and W5).
  - `clear` and `hash-bound` have tasks every 1 ms with 1 ms deadlines. On Windows these raise `TimingFault` within the first activations, or later, as at 148 ms. This happened from WSL, with output thrown away, and from PowerShell writing to a file.
    - **What was tried:** waiting on the timer until 1 ms before a release and then spinning removed it in one run of three. The late starts are partly slow first activations, not only late wakeups.
    - **What follows:** Windows gives no real-time promises, and deadlines of a millisecond or two are beyond what it gives here. Ideas for later: a higher priority class for the process, a start-up warning for such tasks, and measuring the first console write.
- **Not yet:**
  - sockets (W2);
  - trying Ctrl-C in a Windows terminal;
  - the stack size from the budget;
  - the UI tests on Windows.

## What carries over unchanged

- **The compiler's front end and AIR.** Nothing in them depends on the operating system.
- **Faults.** A call that fails returns a flag, and the caller drops what it owns and returns in turn (`aether_llvm/src/lib.rs`). There are no unwind tables or personality functions to port, and this already works the same on `wasm32`.
- **The simulator's runtime** (feature `sim`) is plain Rust `std`: threads, the clock, files. Its WebSocket bridge needs checking, but nothing in it is known to be Linux-only.
- **`par` and `thread.scope`** use `std` threads.
- **The VS Code extension** runs the compiler with `execFile`, and the path is a setting.

## What has to change

### The runtime's `os` platform

What the Linux runtime uses (`runtime/aether_rt/src/{os,events,net,fs,cores,spawn}.rs`), and the Windows answer to each:

| Linux | Used for | Windows |
| --- | --- | --- |
| `epoll` | Waiting for sockets and timers in the event loop | An I/O completion port, with sockets polled through the AFD driver (as `mio` and `wepoll` do), which gives readiness the way `epoll` does. The first step is `WSAPoll`, which is simpler but scans every socket on each wait |
| `timerfd` | The next release | The wait's timeout, plus a high-resolution waitable timer (`CREATE_WAITABLE_TIMER_HIGH_RESOLUTION`, Windows 10 1803 and later) |
| `signalfd`, `pthread_sigmask` | Ctrl-C and SIGTERM between steps | `SetConsoleCtrlHandler`, which posts to the completion port |
| `eventfd` | Waking a core's loop when a channel between cores gets a message | `PostQueuedCompletionStatus` |
| sockets, `accept4`, `__errno_location` | `net.tcp`, WebSockets | Winsock 2 (`ws2_32`), with `WSAStartup` once and `WSAGetLastError`. Sockets are `SOCKET` handles, not small integers, so the runtime's socket keys become handle-sized |
| `open`, `read`, `write` | `io.fs`, log lines | `std::fs` and `std::io`. Log lines are UTF-8, so the console's code page is set to 65001 at start-up |
| `fork`, `waitpid`, `kill`, `prctl` | `ThreadPerCore`: one process per core | No `fork`: start the program again for each core, with its core's number in an environment variable, and keep the children in a job object so they end with the parent |
| `mmap(MAP_SHARED)` | Channels and reply slots between cores | `CreateFileMapping` sections, whose handles each child inherits |
| `SO_REUSEPORT` | Spreading connections across cores | Not on Windows. Core 0 listens, and each core takes connections from the same listening socket, duplicated into it with `WSADuplicateSocket` |

**The shape of the change:** the Linux files keep their code, which has been benchmarked. The calls move behind a small `sys` interface: a poller, a waker, a timer, a socket, a signal hook, and core processes. `sys/linux.rs` holds what's there today; `sys/windows.rs` is new. The event loop in `events.rs` doesn't change.

**Decided (2026-12-19):** use `mio` for Windows only. It's compiled into the prebuilt runtime, so users still need no Rust. The Linux build keeps its own `epoll` code. Distribution (DISTRIBUTION.md) comes first, and its D3 moves Windows linking to MinGW.

### Timing on Windows

- **The problem:** Windows' default timer tick is about 15.6 ms, so a periodic task every 1 ms or 10 ms would be released late, and late by a varying amount.
- **The fix:** the runtime uses high-resolution waitable timers where they exist, and `timeBeginPeriod(1)` where they don't.
- **What the reports say:**
  - Windows makes no real-time promises, so on Windows, as on Linux, the schedule report stays advisory.
  - The docs will say that a deadline on Windows is checked, not met.
  - A program whose task periods are shorter than what the timer delivers gets a warning at start-up.

### Code generation and linking

- **The target:** `x86_64-pc-windows-gnu` (from sitting 145). The plan was MSVC, for Visual Studio's debugger and PDB files, but MinGW-w64's libraries can be shipped in a release, so users need no Visual Studio (DISTRIBUTION.md). PDB can still come later, since lld writes it for MinGW too.
- **Objects:** LLVM emits COFF objects for that triple. Calls into the runtime follow the Windows x64 convention, which LLVM handles; any glue in `aether_llvm` that lays out C calls by hand for System V has to be checked.
- **Stack probes:** a frame over 4 KiB calls `__chkstk`, which comes from the C runtime.
- **The main thread's stack:** it is 1 MiB by default. The linker's `/STACK` is set from the program's stack budget (SPEC E.10).
- **Linking:** `lld-link`, from the same LLVM as `ld.lld`, against the Universal C Runtime, `kernel32`, `ws2_32` and the runtime library built with `cargo build-windows`.
  - **On Windows,** the libraries come from Visual Studio's build tools and the Windows SDK.
  - **From WSL,** the same libraries can be used through `/mnt/c`. Lining up the paths' case is the known snag, so a small directory of links to them may be needed.
  - **This PC already has what's needed:** Visual Studio 2022, Windows SDK 10.0.26100, and Rust's `stable-x86_64-pc-windows-msvc` toolchain. So no large download is needed to start.
- **`main`:** command-line arguments arrive as UTF-16, so the runtime reads them with `std::env::args_os` rather than taking C's `argv`.
- **Exit codes:**
  - Keep the Linux ones (0, 1 for a fault, 2 for a bad command line).
  - Ctrl-C exits with 130, as on Linux, rather than Windows' `0xC000013A`, so scripts behave the same.
- **Debug information:** DWARF to start (LLDB reads it on Windows), and CodeView/PDB in a later sitting.

### The compiler on Windows

- **LLVM 23 for `inkwell`:** this needs LLVM's libraries and `llvm-config`. Which Windows build of LLVM 23 provides both is still to be checked. If none does, building LLVM is a large download and build, which needs the owner's go-ahead first.
- **Paths:** `\` separators already show as `/` in diagnostics and queries. The test runner's expected outputs use `/`.
- **The board:** `aether flash` copies the `.uf2` file to the `RPI-RP2` drive, found by its volume label. `aether monitor` opens the board's COM port.
  - `compiler/aether/src/serial.rs` already reaches the Windows side from WSL through PowerShell. On Windows it opens the port directly.
- **The simulator** is built for `x86_64-pc-windows-gnu` too. `aether sim` links it the same way as a native program.
- **Scripts:** `examples/*/demo.sh` stay for WSL and Linux. The demo gets a PowerShell twin, `demo.ps1`.

## Testing

- **From WSL:** WSL runs Windows `.exe` files directly, so the UI tests' native `run-pass` cases can build for Windows and run the result from Linux. A test runner flag adds the Windows target to the targets each case runs on.
- **On Windows:** `cargo test` for the compiler, once it builds there.
- **CI:** at most a Windows job started by hand (`workflow_dispatch`), not on every push, to keep the load on GitHub Actions low.
- **Benchmarks:** the `kv` and `conns` servers on Windows against C and Rust there, after the runtime has its completion port. They won't be compared with the Linux numbers.

## Sittings

| # | Sitting | Done when |
| --- | --- | --- |
| W1 | **Hello, Windows.** `aether build --target windows`. The `sys` interface, with Linux behind it unchanged. A Windows `sys` with timers, log lines, Ctrl-C and exit, but no sockets. `cargo build-windows`, and linking with `lld-link` from WSL | The native examples without networking run as `.exe` from WSL, and their output matches Linux's |
| W2 | **Sockets.** The event loop on a completion port with AFD polling (or `mio`), Winsock, and high-resolution timers | `net.tcp`, `net.ws` and `net.ws_server` examples run; the UI tests' native cases pass on Windows from WSL |
| W3 | **Files and the rest.** `io.fs`, the console's code page, the stack size from the budget, and Windows paths in programs | All native UI tests pass on both systems |
| W4 | **The compiler on Windows.** Build `aether.exe` against LLVM 23; `check`, `build`, `sim` and `fmt` work; flash and monitor the board | `cargo test` passes on Windows for the compiler crates, and the demo runs from PowerShell |
| W5 | **Cores.** `ThreadPerCore` as processes, shared memory sections, and a duplicated listening socket | The cores examples and the `conns` benchmark run on several cores |
| W6 | **Debugging and docs.** PDB debug information, the guide's Windows pages, and `QUICKSTART` for Windows | A program can be stepped through in Visual Studio |

About six sittings. W4 can move earlier if running the compiler on Windows matters more than building for it. If LLVM's Windows libraries turn out to need building from source, W4 grows by a sitting or two.

## Open questions

1. ~~**`mio` or our own AFD polling**~~: decided, `mio`.
2. **Where the Windows libraries come from when building from WSL:** the PC's own Visual Studio and SDK through `/mnt/c` (no download), or `xwin` (a download of several hundred megabytes, and Microsoft's license accepted).
3. **Which prebuilt LLVM 23 has the libraries `inkwell` needs on Windows,** for W4.
4. **Whether `@profile(native)` picks the operating system from the build** (`aether build --target windows`) or from the program. The plan says from the build, so one program runs on both.
