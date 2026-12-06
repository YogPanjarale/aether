# Sitting 55: the ground side on the PC

**Done when:** packets the board sends decode on the PC.

## Done

- **`aether monitor [--for <duration>] [--from <file>] [file.ae]`:**
  - Builds the program for the host and runs it with `--ground`: the simulator's ground side (`link.rs`, now with a public `receive`), reading lines from stdin. Log lines pass through; `#<ns> <hex>` lines are reassembled into CCSDS packets and decoded: `[1 s] ground usb: ChipTemperature seq=1 …`.
  - **The bridge:** in WSL, a PowerShell script finds the board's `COM` port by USB ID and passes its lines on. On Linux it reads `/dev/serial/by-id/usb-Aether_…`. Nothing to install.
  - **`--from`** replays a capture. That's how the test checks it without a board: a log line, a packet with CRLF line endings, and a packet cut short.
- Decided: the board sends text, not raw bytes, so log lines and packets share one port and a capture is readable.

**Left:** seeing it with the board (sitting 54's flash).
