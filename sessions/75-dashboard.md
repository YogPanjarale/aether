# Sitting 75: the dashboard

**Goal:** `examples/web/dashboard`: the demo's telemetry shown on a page, decoded with the satellite's own `packet` definition.

**Done when:** with the demo running under `aether sim --bridge 8090`, the dashboard shows the values the simulator's ground side printed, in a test.

## Done

- **Projects can depend on projects:** `[dependencies] obc = { path = "../../obc" }` in `aether.toml`.
  - `import obc.telemetry` loads `../../obc/src/telemetry.ae`. Imports inside that file are found in `obc/src/`, and its modules are named `obc.telemetry` and `obc.types`.
  - The file system finds the nearest manifest above the entry file, so `aether check src/main.ae` works too.
  - A dependency written another way is a manifest error. The manifest no longer warns that `[dependencies]` is ignored.
- **Example:** `examples/web/dashboard`, a task that:
  - connects to the bridge;
  - decodes each message with `Housekeeping.decode`;
  - shows the mode, temperature, battery, samples and faults;
  - counts packets and rejected messages;
  - reconnects each second.

  The satellite's modules type-check unchanged under the browser profile.
- **Tests:**
  - `the_dashboard_decodes_the_simulators_packets` runs the demo with `--bridge 8090` and the page in Node. It checks that what the page shows matches one of the ground side's lines.
  - The link test uses port 8090 too, so both take a lock.
  - A unit test for reading `[dependencies]`.
- **Docs:** SPEC 3.10 (`decode`), 4's `Copy` list, 11 and 11.2 (`--bridge`), 11.3 (`[dependencies]`) and D.8. Also PLAN's check-in, CLAUDE.md and the example's README.

**Totals:** 373 compiler tests and 10 runtime tests pass. Clippy is clean on host, wasm and rp2040. fmt is clean.

**Not tried:** a real browser; Node's `WebSocket` is the same standard API.

**Left for later:**
- telecommands from the page;
- log and fault lines over the bridge;
- a URL set by the page (needs text formatting);
- the guide's `?` on `decode` inside a function returning another error type.

**Next:** sitting 76, the download-size report.
