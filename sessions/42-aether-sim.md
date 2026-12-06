# Sitting 42: `aether sim`

Last sitting of the runtime row. Its done-when: "The demo runs for 10 simulated seconds and emits telemetry frames".

## Done

- **`aether sim [--for <duration>] [--script <file>] [--release] <file.ae>`:**
  - Checks and builds the program into a temporary directory, through the same code as `build` (now `compile` in `main.rs`, `E0501` included).
  - Runs it for 10 s by default, with `--summary`, and passes its output and exit code through.
- **The summary line** (`--summary` in the simulator): `[10 s] finished · 0 deadline misses · 0 faults · 10 packets received · 0 writes refused as busy`, or `stopped early`. Script results follow it.
- **The demo's script,** `examples/obc/test/eclipse.sim`, fits an eclipse into 10 s:
  - the battery sags below its 3.3 V limit (`PowerFault.LowBattery`);
  - the link drops for a second, losing one packet (`downlink` logs `Disconnected`);
  - the ADC fails for 250 ms (`SensorFault.ReadFailed`, and `sample` restarts).
  - Every expectation is met.
- **The done-when is met:** `aether sim examples/obc/src/main.ae` prints ten housekeeping packets received by the ground in 10 simulated seconds, then the summary line. It takes under a second on the host.
- **Tests** in `compiler/aether/tests/build.rs`: the demo with its script through `aether sim`, and a usage error.
- **Docs:**
  - SPEC 11 (`aether sim`), 11.1 (`--summary`, the ADC, the link, the ground side), the new 11.2 (scripts), and appendix B (the baud rate);
  - PLAN, DEVELOPING, CLAUDE.md, the README and the demo's README.

**Differences from the guide:** the option is `--for`, not `--duration`, as for the simulator itself. The output has no `[sim …]` prefix or mode lines.

**Left, for the demo row (sittings 43–47):** project mode (`aether.toml`), traces, and a demo script. Also still open:

- `Duration` overflow saturates;
- the AIR validator doesn't check built-in argument types;
- runtime frames aren't counted in stacks.

**The runtime row is done** (planned 40–44, done as 38–42).
