# Sitting 82 (buffer): commanding, finished

**Goal:** finish what sitting 80 left: safe mode should change what the satellite does, and the ground should see a command confirmed and the satellite's log, not only the next packet's mode.

**Done when:** in safe mode the satellite behaves differently, and the dashboard shows the satellite's log lines, including the one that confirms a command.

## Done

- **Safe mode saves power** (`examples/obc`):
  - In `Safe`, `build_telemetry` sends a housekeeping packet every 5 s instead of every second, using a new `quiet` counter in its state.
  - The first packet after a mode change goes out at the next release, so the ground still sees the change within a second.
  - Readings are still gathered every second, so the 5-second packets average the latest window.
  - **Checked:** `the_ground_commands_the_demo_satellite` asserts no packet in the quiet time between the Safe packet at 3 s and the command back to Nominal, and the next packet at 6.001 s.
- **Log and fault lines over the bridge** (SPEC D.8):
  - Each log line and fault line the program prints also goes to every WebSocket client as a text message, exactly as printed. Lines are cut to at most 256 bytes between characters, with a unit test.
  - The ground side's lines, the summary and `--trace` lines aren't sent.
- **`web.dom`:** `e.set_text_utf8(bytes: &[UInt8])` sets an element's text from UTF-8 bytes, such as a `net.ws` text message. The loader decodes it with its `TextDecoder`.
  - It's needed because Aether can't turn bytes into a `Str` yet (`Text` comes in M3).
- **The dashboard:**
  - A "Satellite log" list shows the last five lines, oldest replaced first, using an array of `dom.Element?`.
  - Its receive buffer grew from 64 to 256 bytes, so lines fit and aren't counted as rejected packets.
  - **Checked:** the browser part of the dashboard test now also waits for `info uplink: command: mode Safe` in the page's log.
- **The guide's replay:**
  - `record.mjs` records text messages as `[ms, "line"]` beside the packets, and the replay plays them back as text.
  - `eclipse.json` was re-recorded: the same nine packets, plus 55 lines, mostly `PowerFault.LowBattery`.
  - The recorder now uses `performance.now()`. The first re-recording with `Date.now()` had times going backwards, probably because WSL adjusted the clock mid-run.
  - **Checked** in headless Chromium: the log shows the last five fault lines and nothing faults.
- **Re-recorded:**
  - The M1 demo's output:
    - `build_telemetry`'s stack is 960 B, up from 944;
    - line numbers moved;
    - the first packet arrives at 1.491 ms instead of 1.49 ms, because the first `build_telemetry` run does slightly more work.
  - The M2 demo's output: line numbers, and the download is 22.8 KiB after gzip, up from 22.5.
  - The demo's AIR (`obc.air`).
- **Docs:** SPEC D.6 and D.8, both READMEs, `DEMO.md` (the M2 live step), the M2 demo script's hint, the guide's dashboard section, and `PLAN.md`. PLAN's milestone table now gives the actual counts: M1 57, M2 25, so M3 runs from sitting 83 to about 113.

## Decided

- **`Housekeeping` stays as it is.** A command counter in the packet would change the M1 demo's packets and the guide's recording. The log line confirms a command as soon as it's taken, and the next packet confirms the mode.
- **Safe mode means less telemetry,** a common way for a small satellite to save power. It doesn't touch the real-time tasks: sampling and health checks run as before.
- **The bridge sends lines, not structured events.** The page shows them as they are; parsing them would need text handling the language doesn't have yet.

## Not done

- A command counter or acknowledgement packet.
- `aether monitor` sending commands to the board. `usb.read` on the board is still untried.

**Totals:** 387 tests pass (one new: the bridge's line-cutting unit test; the commanding and dashboard tests check more). fmt and clippy are clean for the host, wasm32 and the RP2040. The guide builds with all six demos.
