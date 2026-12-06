# Sitting 57: the demo on the board

**Done when** (PLAN): the demo runs on the board, and its packets decode on the PC.

## Done

- **`examples/shrike/obc`:** `examples/obc` for the Shrike-Lite.
  - **Unchanged:** the same four tasks, two channels, frame pool, fault handling and CCSDS `Housekeeping` packet.
  - **Swapped:** the chip's temperature sensor replaces the thermistor, `usb` replaces `uart1`, and the plausibility range is the chip's (−20 to 85 °C).
  - **No battery reading:** the Shrike-Lite has no battery sensor, and a made-up value would be dishonest. That drops `PowerFault`.
  - The LED blinks once per downlinked frame.
  - It builds, and passes `report schedule` and `report memory`.
- **A test builds every program in `examples/shrike/`.**
- **Docs:**
  - SPEC: section 11 (`flash`, `monitor`, `report schedule`) and appendix B.2, now as of sitting 57;
  - PLAN's check-in, DEVELOPING, CLAUDE.md and `examples/shrike/README.md`.

**Done-when not met yet.** The demo hasn't run on the board: nothing since sitting 51 has (see 54). To finish:

```sh
cd examples/shrike/obc
aether flash      # hold BOOTSEL while plugging the board in, this once
aether monitor    # expect "[… s] ground usb: Housekeeping seq=… temp=…" once a second
```

If the LED stays lit after flashing, start-up is stuck before the first task. If it blinks fast, the runtime panicked or hard-faulted. Either way, the next sitting starts there.
