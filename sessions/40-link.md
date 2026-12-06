# Sitting 40: the UART link and telemetry frames

Third sitting of the runtime row (split in `sessions/38-execution-time.md`). Done in one session with 41 and 42, to be committed together.

**Goal:** `Uart.write` goes over a simulated link with SPEC appendix B's 1 KiB buffer and `Busy`, and a ground side prints the telemetry the demo sends.

## Done

- **The link** (`runtime/aether_rt/src/link.rs`):
  - Each UART queues writes in a 1 KiB buffer, all or nothing, and returns `Busy` if they don't fit.
  - The buffer drains at 115 200 baud, 8N1: 86 805 ns a byte. Each byte has an arrival time.
  - The scheduler hands arrived bytes to the ground side on each of its turns and at preemption points. While idle, it wakes when a queue empties, so ground lines come out in time order.
- **The ground side** reassembles CCSDS packets by the primary header's length and checks the CRC. It looks up the packet type by APID and kind, and prints each field, timed at the packet's last byte: `[1.001 s] ground uart1: Housekeeping seq=1 op_mode=Nominal temp=22.02 °C battery=3.934 V samples=10 faults=0`. Bad CRCs, unknown APIDs and over-long packets get a line of their own.
- **A packet table from the compiler** (`aether_llvm/src/system.rs`, `abi::PacketType`): name, APID, kind, and per field the wire type, `per`, the unit and an enum's variant names. AIR's `PacketField` gained `unit`, since AIR represents quantities as floats.
- **Tests:**
  - `tests/ui/run/link.ae`: every kind of field, `Busy`, a bad CRC and an unknown APID.
  - A runtime unit test for the timing.
  - The demo test now expects five housekeeping packets in 5 s.

**Decided:** 115 200 baud is SimSat's rate. Appendix B gave none; the choice is in SPEC 11.1 and appendix B now.

**Left:** a non-packet byte stream (such as `board.ae`'s three-byte writes) is read as a packet header and waits for bytes that never come. That's harmless, but a real ground station would resynchronise.
