# Sitting 7: `device`, `board` and `packet`

**Goal:** parse the hardware items of SPEC 3.8–3.10, so that every item kind except `system` parses.

**Done when:**

- **AST:**
  - `Device`: registers with a name, offset, type, access mode, and optional bit fields (name, type, bit or bit range, optional access).
  - `Board`: peripherals (`name: Type [@ address]`) and settings (`clock = 84 MHz`).
  - `Packet`: fields `name: Type [as WireType [per scale]]`.
- **Parser:**
  - Access modes are the contextual words `read`, `write`, `read_write` and `write_only` (SPEC 2.2).
  - `per` is contextual in packet fields.
  - Members are separated by newlines or `;`, as for structs.
  - Guide features outside M1 give `E0190`: `irq` in devices, `retained` memory in boards.
- **Errors:** a missing or unknown access mode lists the four valid ones. A `per` without `as` is a parse error, since SPEC 3.10 requires both.
- **Tests:**
  - Parser tests for each form, using the spec's and the guide's examples.
  - The demo's `telemetry.ae` gets past its packet; only the open `mode` question remains.
  - UI tests for the new errors; the fuzz test extended with the new words.

## Done

**Built:**

- **AST:** `ItemKind::Device` (registers, each with offset, type, `Access`, and fields with a bit or bit range and an optional access); `ItemKind::Board` (`Peripheral` with an optional address, `Setting`); `ItemKind::Packet` (fields with an optional wire type and `per` scale). `Access` holds `read`, `write`, `read_write` and `write_only`.
- **Parser:** `parser/hardware.rs`.
  - It reuses the member-list and item-header helpers from sitting 6, so newline handling, `;`, the comma message and recovery behave the same as for structs.
  - Access words, `per`, `irq` and `retained` are contextual identifiers, as SPEC 2.2 lists.
- **Errors:**
  - A missing or unknown access mode lists the four modes.
  - A missing `@`, `reg` or `field`.
  - `per` without `as` gets help showing the right order.
  - `irq` and `retained` give `E0190`.
  - A broken register skips to the end of its line, so the device's other registers still parse.
- **SPEC:** grammar blocks for `device` and `board` in 3.8–3.9, which had only examples. 3.8 also fixes that a bit range `a..b` excludes `b`, like every other range, so `@ 0..5` is five bits, matching the guide's `sq1` example. 3.10 notes that `per` without `as` is a syntax error.
- **Tests:**
  - 6 hardware tests: the spec's and the guide's device, both board styles, the packet, 11 error headlines, recovery inside a device, and a 20,000-case fuzz test.
  - 2 new UI tests (`ok-hardware`, `hardware-errors`).
  - `later-items` and the item error table now use `system`, since `packet` parses.

**Demo status:** every item in `examples/obc/src` except `system Obc` parses. The only other errors are `mode` as a packet field, parameter and struct-shorthand name in `telemetry.ae`, still the open keyword question from sitting 5.

**Left for later:** `system`, tasks, channels and pools (sitting 8).

**Time:** one sitting.
