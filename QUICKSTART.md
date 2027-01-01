# Quickstart

This builds the compiler and runs a first program on the simulator: a program for a simulated satellite board, `SimSat`, run on your machine with simulated time. The same compiler builds for the Shrike-Lite (RP2040) board (`examples/shrike/`), web pages and Linux; `DEMO.md` has the satellite, web page and ground-station demos. `SPEC.md` is the language the compiler accepts.

## 1. Get the compiler

**From a release (Linux x86-64).** The archive on the [releases page](https://github.com/YogPanjarale/aether/releases) holds the compiler, with its linker built in, and the runtimes for every target, so you need no Rust, C compiler or Homebrew. One line installs the newest (it works once `dist/install.sh` is on the `main` branch):

```sh
curl -fsSL https://raw.githubusercontent.com/YogPanjarale/aether/main/dist/install.sh | sh
```

It checks your system and the archive's SHA-256, and unpacks it in `~/.aether` (or `AETHER_HOME`), with one folder per version and a link, `current`, to the one in use. It never runs `sudo` or edits your shell's profile: it prints the PATH line to add, and the `apt` line if a system library is missing. Run it again to update, or with `AETHER_VERSION=0.0.1` before `sh` for a given version. To uninstall, run `rm -rf ~/.aether/versions ~/.aether/current` and remove the PATH line.

Or by hand:

```sh
curl -LO https://github.com/YogPanjarale/aether/releases/download/v0.0.1/aether-0.0.1-linux-x86_64.tar.xz
curl -LO https://github.com/YogPanjarale/aether/releases/download/v0.0.1/aether-0.0.1-linux-x86_64.tar.xz.sha256
sha256sum -c aether-0.0.1-linux-x86_64.tar.xz.sha256
mkdir -p ~/.local && tar -xJf aether-0.0.1-linux-x86_64.tar.xz -C ~/.local
export PATH="$HOME/.local/aether-0.0.1-linux-x86_64/bin:$PATH"   # add this line to ~/.bashrc or ~/.zshrc to keep it
aether --version
```

It runs on **Ubuntu 24.04**, the system it was built and tried on, and on WSL with Ubuntu 24.04. It needs glibc 2.39 or later and a few system libraries; if one is missing, `sudo apt install libffi8 libzstd1 libxml2` installs them. Other distributions may lack the ICU version it links (74).

**On Windows**, install WSL with Ubuntu 24.04 from PowerShell (`wsl --install -d Ubuntu-24.04`), then run the steps above inside it. From there `aether build --target windows app.ae` makes a `.exe` that runs on Windows with nothing installed. A compiler that runs on Windows itself is planned (`WINDOWS.md`).

The archive builds programs for Linux, Windows (`--target windows`), web pages and the Shrike-Lite board. `dist/build.sh` makes the same archive from a source checkout (DEVELOPING.md, "Linking").

**From source.** You need Rust (rustup), LLVM 23 and lld, and a C compiler to drive the linker. `DEVELOPING.md` has the exact versions and the commands. On Linux or WSL:

```sh
curl https://sh.rustup.rs -sSf | sh       # rustup installs the pinned Rust on first use
brew install llvm lld                     # Homebrew, no sudo
export CARGO_TARGET_DIR=$HOME/.cache/aether-target

cd compiler
cargo build                               # the `aether` command and the runtime library
export PATH="$CARGO_TARGET_DIR/debug:$PATH"
aether --version
```

`aether` finds the runtime library, `libaether_rt.a`, next to itself, where `cargo build` leaves it.

## 2. A first program

```sh
$ aether new hello_sat
Created project `hello_sat`: hello_sat/aether.toml and hello_sat/src/main.ae
$ cd hello_sat
```

`src/main.ae` is a heartbeat, the "Hello, world" of a board with no screen:

```aether
import boards.SimSat

@profile(realtime)
system HelloSat {
    board = SimSat.take()

    task heartbeat every 1 s deadline 100 ms priority 1
        owns led = board.pins.pa5.into_output()
        state beats: UInt32 = 0
    {
        led.toggle()
        beats += 1
        log.info("heartbeat {beats}")
    }
}
```

Run it for three simulated seconds:

```sh
$ aether sim --for 3s
[70 ns] info heartbeat: heartbeat 1
[1 s] info heartbeat: heartbeat 2
[2 s] info heartbeat: heartbeat 3
[3 s] finished · 0 deadline misses · 0 faults · 0 packets received · 0 writes refused as busy
```

Each line starts with the simulated time. An activation takes simulated time too, from a cost model of a 100 MHz processor: the first log line comes 70 ns into the first activation. `aether build` writes the program to `target/host/debug/hello_sat` if you want to run it yourself.

Inside a project, commands find `aether.toml` and use `src/main.ae`. Outside one, give them a file: `aether sim path/to/main.ae`.

## 3. What the compiler checked

The compiler checked memory, effects and timing before the program ran. Ask for the reports:

```sh
$ aether report schedule
Schedule report · system HelloSat · profile realtime

  task       prio  period  deadline  wcet    blocking  response  slack
  heartbeat  1     1 s     100 ms    ~80 ns  0         ~80 ns    ~100 ms

  utilisation 0.0 % · all deadlines met · 1 execution time estimated

  assumptions (1):
    heartbeat  no @wcet; ~80 ns measured, the longest of 10 activations in 10 s  src/main.ae:7
  (~: from the simulator's cost model, not a bound; add @wcet for a proof)
```

`heartbeat` has no `@wcet` (a declared worst-case execution time), so the report runs the program and uses what it measured, marked `~`. That is an estimate, not a proof. Write `@wcet(1 ms)` above the task and the analysis uses your figure instead. `aether report memory` shows each task's stack and static memory against the system's budget.

## 4. Make a mistake

Add a second task that wants the same LED:

```aether
    task blink every 250 ms priority 2
        owns led = board.pins.pa5.into_output()
    {
        led.toggle()
    }
```

```sh
$ aether check
error[E0702]: peripheral `board.pins.pa5` is already owned
  --> src/main.ae:17:20
   |
 8 |         owns led = board.pins.pa5.into_output()
   |                    -------------- first taken by task `heartbeat`
...
17 |         owns led = board.pins.pa5.into_output()
   |                    ^^^^^^^^^^^^^^ taken again by task `blink`
   |
help: give the pin to one task, and send that task commands through a channel
```

Every error has a code, and `aether explain E0702` says more about it. The `editors/vscode/` extension shows these errors in the editor as you save.

## 5. The satellite demo

`examples/obc/` is the program M1 is built for: an onboard computer that samples sensors, checks their health, builds CCSDS telemetry packets and sends them down a UART to a simulated ground station.

```sh
cd examples/obc
aether sim                                # 10 s: the ground prints each housekeeping packet
aether sim --script test/eclipse.sim      # the battery sags, the link drops, the ADC fails
aether sim --for 1s --trace               # when each task starts, is preempted and ends
aether sim --trace-file obc.json          # a timeline: open it in ui.perfetto.dev
aether report memory
```

`DEMO.md` walks through the whole demo, including the four mistakes the compiler rejects.

## Where next

- `SPEC.md`: exactly what M1 accepts, rejects and prints.
- `docs/`: the language guide, which describes the whole language as designed, including what M1 doesn't do yet.
- `DEVELOPING.md`: working on the compiler itself.
