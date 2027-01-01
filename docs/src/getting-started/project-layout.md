# Project layout

An Aether project is a directory with a manifest, `aether.toml`, and source files under `src/`.

:::planned Partly available
The compiler reads `[package]`, `[target]`, `[dependencies]` on local projects (`{ path = "..." }`) and, for web pages, `[budget] download`. It warns about other keys and sections and ignores them. Your own boards, `aether test`, versioned dependencies, `rtos` and `--flight` aren't built. `arch` is `host`, `rp2040` or `wasm32`.
:::

```text
obc/
├── aether.toml
├── src/
│   ├── main.ae            # the `system` declaration
│   ├── sensors.ae         # module `sensors`
│   ├── telemetry.ae       # module `telemetry`
│   └── drivers/
│       ├── adc.ae         # module `drivers.adc`
│       └── thermistor.ae  # module `drivers.thermistor`
├── boards/
│   └── obc_rev_b.ae       # your own board definition
├── test/
│   └── telemetry_test.ae  # integration tests
└── target/                # build output (generated)
```

Every file is a module, and directories nest modules: `src/drivers/adc.ae` is the module `drivers.adc`. There are no header files and no separate module declarations. See [Modules and visibility](../basics/modules.md).

## The manifest

```toml aether.toml
[package]
name = "obc"
version = "0.1.0"
edition = "2027"

[target]
profile = "realtime"          # bare-metal | realtime | native | wasm-browser
arch = "thumbv7em"            # or "host" for simulation
rtos = "freertos"             # realtime profile only
board = "boards/obc_rev_b.ae"

[budget]
flash = "512 KiB"
ram = "128 KiB"

[dependencies]
ccsds = "0.3"
can = { version = "0.2", features = ["fd"] }

[report]
fail_on_assumptions = false   # set true for flight builds
```

### `[target]`

`profile` selects which language features and runtime services are available, and `arch = "wasm32"` targets [WebAssembly](../networking/webassembly.md). See [Targets and profiles](../targets/profiles.md). `arch = "host"` builds for your development machine and is what `aether sim` and `aether test` use by default.

### `[budget]`

Whole-image limits. WebAssembly builds use `memory` and `download` instead of `flash` and `ram`. The linker map is checked against them after code generation, in addition to the per-system budgets the analyzer checks before it. A build that exceeds a budget fails.

### `[interfaces]` and `[config.*]`

`[interfaces]` lists `.proto`, DBC, SVD and XTCE files to import, and `[config.<name>]` holds build-time configuration values checked against a schema. See [Interface formats](../contracts/interchange.md) and [Configuration and parameter tables](../contracts/parameters.md).

### `[report]`

`fail_on_assumptions = true` turns every unverified assumption, such as a missing `@wcet`, into an error. Leave it off while prototyping and turn it on for builds that matter.

## Build profiles

```sh
$ aether build              # debug: runtime contract checks on, no optimisation
$ aether build --release    # release: optimised, contracts per policy
$ aether build --flight     # release + fail_on_assumptions + reproducible build
```

`--flight` is a convenience for the strictest configuration. It also writes `target/<arch>/flight/evidence/`, the machine-readable reports described in [Compiler reports](../targets/reports.md).
