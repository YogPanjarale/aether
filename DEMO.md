# The M1 demo

Five minutes: a satellite onboard computer written in Aether. It runs on a simulated board with telemetry going to a simulated ground station, and the compiler rejects seven mistakes before the program ever runs.

Everything is driven by one script, `examples/obc/demo.sh`, so the demo is the same every time. Its full output is recorded in `examples/obc/demo.expected`, and a test (`the_demo_script_runs_as_recorded` in `compiler/aether/tests/build.rs`) runs the script and checks it still matches.

## Before you start

1. Build the compiler and put it on `PATH` (`QUICKSTART.md`, step 1).
2. Run `bash examples/obc/demo.sh --no-pause` once. That checks everything works, and it warms up the build.
3. Open `examples/obc/src/main.ae` in VS Code with the Aether extension (`editors/vscode/`), and keep a terminal beside it at large type.
4. Optional, for the timeline: run `cd examples/obc && aether sim --for 2s --trace-file obc.json` and load `obc.json` at ui.perfetto.dev in a browser tab.

Then run `bash examples/obc/demo.sh`. It pauses before each step; press Enter to go on.

## The talk track

**0:00, the program (about 45 s).** Show `src/main.ae`.

- One `system` declares everything: the board, three channels with their capacity and overflow policy, a pool of telemetry frames, and four tasks with periods, deadlines and priorities.
- `sample` owns the ADC and reads it every 100 ms. `health_check` raises faults for implausible readings. `build_telemetry` averages readings into a CCSDS packet once a second. `downlink` sends packets over `uart1`.
- The `@budget` line declares how much stack, pool and static memory the system may use.

**0:45, step 1: checks and reports (about 1 min).**

- `aether check` passes.
- `report memory` shows each task's stack, measured from the compiled code, plus the pool and the static memory, each against the budget.
- `report schedule` shows response-time analysis from the declared `@wcet` figures: every task meets its deadline, with the slack. Say that the analysis is only as good as the `@wcet` figures it's given; the report lists them as assumptions.

**1:45, step 2: ten simulated seconds (about 45 s).** `aether sim` builds the program with LLVM and runs it on the simulator. Once a second, a housekeeping packet crosses the simulated UART at 115 200 baud, and the ground station decodes it: sequence number, mode, temperature and battery voltage. The summary line counts deadline misses and faults: none.

**2:30, step 3: an eclipse (about 45 s).** A script, `test/eclipse.sim`, drives the board.

- The battery sags below 3.3 V, and `health_check` raises `PowerFault.LowBattery`; the fault count climbs in the telemetry.
- The link drops at 5 s, and `downlink` reports `Disconnected`. Packet 5 is lost.
- The ADC fails at 7 s, and `sample` restarts each time, as its `on fault restart` says.
- The script's five expectations are all met.

**3:15, step 4: four mistakes (about 1 min 15 s).** Each is a one-line change to a copy of the program, shown as a diff, and each is rejected by `aether check`, before anything runs:

1. Two tasks owning the ADC (`E0702`).
2. A real-time task that can block, because its channel waits when full (`E0402`).
3. Volts added to degrees (`E0203`).
4. A deadline the schedule can't meet (`E0603`). The note shows how the 1.3 ms response time adds up.

Point out that each error names the line, says why, and suggests a fix.

**4:30, step 5: three more, if there's time (about 30 s).** A frame used after it was sent (`E0301`), the wrong message type on a channel (`E0602`), and a pool over the memory budget (`E0502`).

**Close.** "Memory, time, concurrency, hardware and units, checked together by one compiler." `aether explain E0603` gives the longer story of any error.

## If something goes wrong

- **`aether: command not found`:** set `AETHER=/path/to/aether` and run the script again.
- **`can't find the runtime library`:** run `cargo build` in `compiler/`, which builds `libaether_rt.a` next to `aether`, or set `AETHER_RT_LIB`.
- **Short of time:** skip step 5, and the reports in step 1.

## What not to claim

The simulator's timings come from a cost model of a 100 MHz processor, not from a real board, and `@wcet` figures are declared, not measured. The analysis shows the program stays within its declared limits. It doesn't guarantee hard real-time behaviour on hardware, which M1 doesn't target.
