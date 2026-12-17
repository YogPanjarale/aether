# The demos

Three scripted demos: M1, the satellite (below); M2, its telemetry on a web page ([The M2 demo](#the-m2-demo)); and M3, a ground station between them ([The M3 demo](#the-m3-demo)).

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

- One `system` declares everything: the board, four channels with their capacity and overflow policy, a pool of telemetry frames, and five tasks with periods, deadlines and priorities.
- `sample` owns the ADC and reads it every 100 ms. `health_check` raises faults for implausible readings. `build_telemetry` averages readings into a CCSDS packet once a second. `downlink` sends packets over `uart1`. `uplink` takes commands from the ground on `uart2` (the M2 demo uses it).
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

# The M2 demo

Four minutes: the same satellite's telemetry on a web page whose code is Aether, compiled to WebAssembly. The page decodes packets with the satellite's own packet definition. The compiler rejects mistakes on the page side too, and it checks what the page costs to download.

One script drives it, `examples/web/demo.sh`. Its output, without the live step, is recorded in `examples/web/demo.expected`, and a test (`the_web_demo_script_runs_as_recorded` in `compiler/aether/tests/build.rs`) checks it still matches.

## Before you start

1. Build the compiler and put it on `PATH`, as for M1. Build the browser runtime for release: `cargo build-browser --release` in `runtime/aether_rt`. The sizes in step 3 are those of the release runtime.
2. Run `bash examples/web/demo.sh --no-pause --no-live` once to check everything works.
3. Make sure nothing is using ports 8000 (the page) and 8090 (the simulator's bridge); the script checks and stops if one is taken.
4. Open `examples/web/dashboard/src/main.ae` in VS Code, with the terminal beside it.

Then run `bash examples/web/demo.sh`. It pauses before each step.

## The talk track

**0:00, step 1: one packet, two programs (about 45 s).** The dashboard's `aether.toml` depends on the satellite's project, and `main.ae` imports `obc.telemetry.{Housekeeping}`: the satellite's own file. `Housekeeping.decode` checks the length, the header, the CRC and the mode before the page sees any field. Change the packet on the satellite and the page changes with it, or stops compiling.

**0:45, step 2: three mistakes (about 1 min).** Each is a one-line change to a copy, rejected by `aether check`:

1. The page reads a field the satellite doesn't send (`E0204`). The note lists the fields that exist.
2. The battery voltage asked for in degrees Celsius (`E0201`): units cross from the satellite's code to the page's.
3. A loop on a page that never waits or ends (`E0504`, from the panel example): it would freeze the tab, so it isn't allowed.

**1:45, step 3: the download (about 45 s).** `aether report size` shows the release build's files with their gzip sizes, against the budget in `aether.toml`, and the module's bytes by owner. The runtime is most of it. Then the same page with a 16 KiB budget: the release build fails with `E0507` and names the largest parts.

**2:30, step 4: live (about 1 min 15 s).** The script serves the page and opens it; it says "no simulator" and retries each second. Press Enter and the simulated satellite starts with the eclipse script. Within a second the page shows telemetry. Over ten seconds the battery sags below 3.3 V, the fault count climbs, and packet 5 never arrives, because the script drops the link. Then choose Safe and press Send. The page encodes the satellite's own telecommand, `SetMode` (from `obc.commands`, like the telemetry), and the simulator sends it up the satellite's uplink. At once the satellite's log on the page shows `command: mode Safe`, and within a second the mode turns Safe: the satellite took the command and says so in its next packet. In safe mode it saves power, so packets now come every 5 s. Press Enter to stop both.

**3:30, step 5: for learners.** The guide's "Try it in the browser" page runs six of these programs beside their source, including Corridors, a small game. Show it if there's time.

**Close.** "The same compiler, the same checks, from the satellite to the page that watches it."

## If something goes wrong

- **The script says a port is in use:** something is left from an earlier run. `ss -ltnp | grep -E ':8000|:8090'` shows what.
- **The browser doesn't open** (no `cmd.exe`, `xdg-open` or `open`): open <http://localhost:8000/web/> by hand.
- **`can't find the browser runtime library`:** build the browser runtime (`cargo build-browser --release`) or set `AETHER_RT_WASM_LIB`.
- **Short of time:** skip step 5, and the third mistake in step 2.

## What not to claim

The page is checked by the compiler, but it still runs in a browser: the WebSocket, the DOM and the JavaScript loader are the browser's. Sizes are measured with gzip at level 9; a server's own compression will differ. The simulator's timing isn't a real satellite's.

# The M3 demo

Four minutes: a ground station written in Aether, running on Linux. It receives the simulated satellite's downlink as raw bytes, keeps every packet on disk, and serves the M2 dashboard. The page's commands go up the link through it. The compiler checks the ground station's durability, its units and its profile as it checks the satellite.

One script drives it, `examples/native/demo.sh`. Its output, without the live step, is recorded in `examples/native/demo.expected`, and a test (`the_native_demo_script_runs_as_recorded` in `compiler/aether/tests/build.rs`) checks it still matches.

## Before you start

1. Build the compiler and put it on `PATH`, as for M1. Build the runtime for Linux programs (`cargo build-os`, and `cargo build-os --release` for release builds, which prefer it) and the browser runtime (`cargo build-browser`) in `runtime/aether_rt`.
2. Run `bash examples/native/demo.sh --no-pause --no-live` once to check everything works.
3. Make sure nothing is using ports 8000 (the page), 8090 (the ground station) and 8091 (the satellite's link). The script checks, and stops if one is taken.
4. Open `examples/native/ground/src/main.ae` in VS Code, with the terminal beside it.

Then run `bash examples/native/demo.sh`. It pauses before each step.

## The talk track

**0:00, step 1: one packet, three programs (about 30 s).** The ground station's `aether.toml` depends on the satellite's project, as the dashboard's does. `Housekeeping.decode` is the satellite's own packet definition. The ground station finds packets in a raw byte stream by their CCSDS length field, as a ground station behind a radio must. `stored` takes an `fs.Durable`: the only way to say a packet is safe.

**0:30, step 2: three mistakes (about 1 min 15 s).** Each is a one-line change to a copy, rejected by `aether check`:

1. A packet counted as stored straight after `append`, before the sync (`E1505`). The `Pending` that `append` gives may be only in the operating system's cache, and only a sync gives a `Durable`.
2. The temperature taken as a voltage (`E0201`): units cross from the satellite's packet into the ground station.
3. The satellite importing `net.tcp` (`E1203`): sockets need an operating system, and the satellite's profile is `realtime`.

**1:45, step 3: what's taken on trust (about 15 s).** `aether report assumptions` lists every write counted as durable without a sync. The ground station has none.

**2:00, step 4: live (about 2 min).**
- **Start.** The script builds the ground station and the page, starts the satellite with `--link 8091` and the eclipse script, and starts the ground station in a temporary directory. Then it opens the page.
- **Receiving.** The ground station prints each packet as it arrives, then again once it's on disk. The page is the M2 dashboard, unchanged, now fed by the ground station. The battery sags, the fault count climbs, and packet 5 never arrives, because the script drops the link.
- **A command.** Choose Safe and press Send. The command goes to the ground station, up the raw link, and the satellite's next packet says Safe.
- **Restart.** Press Enter to stop the ground station: the page says "disconnected", and the script shows the archive's size. Press Enter to start it again. It reads the archive back ("the archive holds N packets, the last one M"), reconnects, and carries on appending, and the page reconnects by itself.
- **Stop.** Press Enter to stop everything.

**Close.** "One language from the satellite to the ground station to the page, with the same packet definition and the same checks."

## If something goes wrong

- **The script says a port is in use:** something is left from an earlier run. `ss -ltnp | grep -E ':8000|:8090|:8091'` shows what.
- **`can't find the native runtime library`** when building the ground station: build it with `cargo build-os`, or set `AETHER_RT_OS_LIB`.
- **The page's log stays empty:** that's expected here. The raw link carries packets, not the satellite's log lines, which only the simulator's bridge sends.
- **Short of time:** skip step 3, and the second mistake in step 2.

## What not to claim

The ground station runs on Linux, but the satellite is still the simulator, and the "radio" is a TCP connection on the same machine. A packet is counted as stored after `fsync` returns, which is as far as the operating system's promise goes; what the disk does after that isn't checked. It serves one page at a time.
