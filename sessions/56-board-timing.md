# Sitting 56: measured times from the board

**Done when:** `report schedule` can use times measured on the board.

## Done

- **Measuring:** the board measures each activation's time on the processor, less the activations that preempted it. Interrupt handlers aren't taken off.
  - Every 10 s the idle loop sends `timing <system> <task> <activations> <longest ns>`, the format of the simulator's `--timing`.
- **Recording:** `aether monitor` keeps the latest line for each task in `target/rp2040/timing.txt` (outside a project, `build/<file>.timing.txt`) and doesn't print them.
- **Reporting:** for a Shrike-Lite program, `report schedule` uses that file when it exists, and says "measured on the board" in the assumptions and the footnote. Otherwise it estimates on the simulator, as before.
  - `aether_analysis::Measured` says where times came from; `Timing` names the tuple.
- **Tests:**
  - the monitor test records times from a capture, and the report then uses them;
  - an analysis test checks the wording.

**Left:** the runtime's own frames in `report memory`. From the debug runtime's disassembly, one preemption level costs about 290 bytes:
- the 32-byte exception frame;
- `aether_preempted` (16);
- `dispatch` (160);
- `activate` (80).

Putting that in the compiler as a constant would drift. It needs the runtime's stack sizes at build time, which needs nightly Rust (`-Z emit-stack-sizes`), as sitting 48 found. SPEC B.2 states the gap.
