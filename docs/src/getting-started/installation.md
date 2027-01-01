# Installation and tooling

Aether ships as a single command-line tool, `aether`, in the spirit of `cargo`, `go` and `gleam`. It creates projects, builds them, runs the analyses, prints reports, runs tests and drives the simulator.

:::planned Partly available
Version 0.0.1 is released for Linux x86-64: one archive with the `aether` binary, its linker built in, and the runtimes for the simulator, Linux, Windows, web pages and the RP2040. You can build without Rust or a C compiler. Native Linux programs come out as single static executables, and `--target windows` makes Windows programs without Visual Studio. Still planned: `aether target`, the language server, and the commands `test`, `serve`, `schema`, `interface`, `expand`, `bench` and `doc`. `aether report` covers `memory`, `schedule`, `assumptions` and, for web pages, `size`.
:::

## Installing

One line installs the newest release in `~/.aether` and prints the line to add to `PATH` (it works once `dist/install.sh` is on the repository's `main` branch):

```sh
curl -fsSL https://raw.githubusercontent.com/YogPanjarale/aether/main/dist/install.sh | sh
```

It checks the archive's SHA-256, never runs `sudo` and never edits your shell's profile. Or download the archive from the [releases page](https://github.com/YogPanjarale/aether/releases), check it, unpack it and put its `bin/` on `PATH` by hand:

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

To build the compiler from source instead, follow `QUICKSTART.md` in the repository.

### Planned

Archives for more host platforms, with cross-compilation targets added separately because most projects only need one or two:

```sh
$ aether target add thumbv7em    # ARM Cortex-M4/M7
$ aether target add riscv32imac
$ aether target list
  host        (installed)  simulation and tests
  thumbv7em   (installed)  ARM Cortex-M4/M7, bare-metal and realtime
  riscv32imac              RISC-V 32-bit microcontrollers
```

## The `aether` command

| Command | What it does |
| --- | --- |
| `aether new <name>` | Create a project with a manifest, a `src/` directory and a sample system |
| `aether build` | Compile, run every analysis and produce an executable for the configured target |
| `aether check` | Run the analyses without generating code; this is the fast inner loop |
| `aether report <kind>` | Print memory, schedule, effects, contracts, hardware, size or topic reports |
| `aether sim` | Run the program on the host against a simulated board |
| `aether test` | Run `test` blocks, on the host or in the simulator |
| `aether serve` | Serve a WebAssembly build locally and rebuild on save |
| `aether schema lock` / `check` | Record schemas and check changes for wire compatibility ([Schemas](../contracts/schemas.md)) |
| `aether interface export` / `check` | Export to `.proto`, XTCE, DBC, OpenAPI and more, and detect drift ([Interface formats](../contracts/interchange.md)) |
| `aether expand <file:line>` | Show the code a [macro](../extending/macros.md) expands to |
| `aether bench` | Run `bench` blocks and compare with a saved baseline |
| `aether fmt` | Format source code; there is one canonical style |
| `aether explain <code>` | Explain a diagnostic, such as `aether explain E0301` |
| `aether doc` | Generate API documentation from `///` comments |

`aether check` is designed to stay fast enough to run on every save. Code generation is the slow part of compilation, so `check` stops after the analyses.

## Editor support

Today the VS Code extension in `editors/vscode/` shows errors, hover information, completion and an outline, using `aether check` and `aether query`. The plan is for the compiler to double as a language server (`aether lsp`). It will provide diagnostics, go-to-definition and hover information, and, unusually, **resource hints**: hover over a function to see its inferred effects and worst-case stack usage, or over a task to see its schedule.

```text
fn build_frame(r: &Reading) -> Option<Owned<Frame>>
  effects: alloc(frames)
  stack:   212 B worst case (via encode_header → crc16)
```

## Where to go next

Continue with [Hello, Satellite](hello-satellite.md) to create and run a first project.
