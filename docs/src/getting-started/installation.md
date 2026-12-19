# Installation and tooling

Aether ships as a single command-line tool, `aether`, in the spirit of `cargo`, `go` and `gleam`. It creates projects, builds them, runs the analyses, prints reports, runs tests and drives the simulator.

:::planned Partly available
Version 0.0.1 can be packed into one archive for Linux x86-64: the `aether` binary with its linker built in, and the runtimes for the simulator, Linux, Windows, web pages and the RP2040. Unpack it, put its `bin/` on `PATH`, and you can build without Rust or a C compiler. Native Linux programs come out as single static executables, and `--target windows` makes Windows programs without Visual Studio. No archive is published yet: `dist/build.sh` in the repository makes one, and `QUICKSTART.md` also shows how to build from source. The install script and `aether target` commands below are still planned.
:::

## Installing

The distribution is a single archive per host platform containing the `aether` binary, the standard library, an LLVM backend and a linker. Today that means Linux x86-64, unpacked by hand. The install script is planned:

```sh
$ curl -sSf https://aether-lang.example/install.sh | sh
$ aether --version
aether 0.1.0 (llvm 18, profiles: bare-metal realtime native wasm-browser)
```

Cross-compilation targets are installed separately, because most projects only need one or two:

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

The compiler doubles as a language server (`aether lsp`). It provides diagnostics, go-to-definition and hover information, and, unusually, **resource hints**: hover over a function to see its inferred effects and worst-case stack usage, or over a task to see its schedule.

```text
fn build_frame(r: &Reading) -> Option<Owned<Frame>>
  effects: alloc(frames)
  stack:   212 B worst case (via encode_header → crc16)
```

## Where to go next

Continue with [Hello, Satellite](hello-satellite.md) to create and run a first project.
