# Sitting 80 (buffer): commands from the page to the satellite

**Goal:** the dashboard can command the simulated satellite, for example into safe mode, through the same bridge that brings its telemetry.

**Done when:** a button on the page sends a telecommand the satellite decodes with its own packet definition, and the next housekeeping packet shows the result.

## Done

- **Language:** `Uart.read(&var self, buf: &var [UInt8]) -> Result<Size, UartError> uses hw`.
  - It moves the bytes that have arrived into the start of `buf`, as many as fit, and never waits. `Err(.Disconnected)` while the link is down.
  - Wired through the checker, effects (`hw`), AIR (`Builtin::UartRead`, validated), LLVM and `aether_rt_uart_read`.
- **Simulator** (SPEC 11.1, 11.2, D.8):
  - **The link carries bytes up:** at 115 200 baud, into a 256-byte buffer. Bytes that arrive while the link is down are lost.
  - **The ground side prints what it sends:** `ground uart2: sent SetMode seq=0 op_mode=Safe`.
  - **A new script event,** `uartN send Name field=value …`, encodes any packet the program declares from the program's packet table: quantities in their printed unit, enums by name, integers as is. Mistakes print `can't send … : why`.
  - **The bridge** now reads masked client frames. Binary messages go up `uart2`, SimSat's uplink. Text, pings and fragments are ignored; unmasked or over-long frames close the connection.
- **RP2040:** `usb.read` returns what the PC sent; previously the runtime threw it away. It builds and passes clippy, but hasn't been tried on the board, and `aether monitor` sends nothing yet.
- **The satellite** (`examples/obc`):
  - `src/commands.ae` declares `SetMode` (APID 0x043, telecommand).
  - A fifth task, `uplink`, every 100 ms on `uart2`, gathers bytes until a whole `SetMode` has arrived and decodes it. It passes the mode to `build_telemetry` through a new `modes` channel, and logs `command: mode Safe`. A damaged command is logged and the buffer is cleared, so it starts again with the next bytes.
  - `build_telemetry` keeps the commanded mode as `state` and reports it in each packet.
  - `test/command.sim` commands Safe at 2.5 s and Nominal at 5.5 s.
- **The dashboard:**
  - A Mode select and a Send button.
  - A `commands` task encodes `SetMode` and sends it on the latest connection. The `ground` task hands each new socket over through a `sockets` channel, since `ws.Socket` is `Copy`; the commands task can't share the socket any other way while `ground` waits in `recv`.
  - It's 22.5 KiB after gzip, up from 21.5 KiB.
- **The guide's dashboard demo:** the controls are there. In replay mode the button is disabled ("Commands need a simulator"); in `?local` mode it commands a real simulator. The page shows `commands.ae` too.
- **The M2 demo:**
  - The live step now ends with a command: choose Safe, press Send, watch the mode change. The talk track in `DEMO.md` is updated.
  - Both demos' recordings were re-recorded: the satellite's reports now include `uplink`, and source lines moved by two. The M1 talk track says five tasks and four channels.
- **Tests:**
  - **New UI test** `run/uplink.ae` (with `uplink.sim`) covers:
    - reads of 4 bytes for a 13-byte packet;
    - `Disconnected`;
    - a command lost while the link is down;
    - all five script errors.
  - **New build test** `the_ground_commands_the_demo_satellite`.
  - **The dashboard browser test** clicks Send and waits for Safe.
  - **Unit tests:** the link's uplink timing and loss, and parsing `send`.
- **Checked by hand:**
  - page → bridge → satellite → page in headless Chromium, Safe then Nominal;
  - the guide's dashboard demo in both modes.

**Decided:**
- **Commands go up `uart2`, not `uart1`.** Only one task may own a peripheral, so reading `uart1` would have meant folding the uplink into `downlink`. A separate uplink radio is common on small satellites, and it leaves M1's four tasks as they were.
- **No acknowledgement packet.** The next housekeeping packet's mode is the acknowledgement, which is how the page shows it.

**Not done:**
- Log and fault lines over the bridge.
- A command acknowledgement or a command counter.
- `aether monitor` sending commands to the board.
- Safe mode doesn't change the satellite's behaviour beyond reporting it.

**Also updated:** four front-end tests that count the demo's files and tasks (now five of each), and the demo's recorded AIR (`compiler/aether_air/tests/obc.air`), re-recorded and read through.

**Totals:** 384 tests pass (three new: the UI test, the build test, the link's unit test). fmt and clippy are clean for the host, wasm32 and the RP2040.
