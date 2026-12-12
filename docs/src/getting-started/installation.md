# Installation and tooling

Aether ships as a single command-line tool, `aether`, in the spirit of `cargo`, `go` and `gleam`. It creates projects, builds them, runs the analyses, prints reports, runs tests and drives the simulator.

:::planned Not yet available
There is no packaged release yet: version 0.0.1 is built from source, as `QUICKSTART.md` in the repository describes. The commands below describe the planned toolchain so that the rest of the guide can use them.
:::

## Installing

The planned distribution is a single archive per host platform containing the `aether` binary, the standard library and an LLVM backend:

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
