# Sitting 73: decoding packets

**Goal:** `Housekeeping.decode(bytes)`, so a page can read the satellite's telemetry with the same `packet` definition (SPEC 3.10, the guide's "Packets").

**Done when:** a packet decodes back to the values it was encoded from, and a short buffer, another packet's header, a damaged CRC and a value that isn't a variant are each refused with their own error.

## Done

- **Language:** `P.decode(bytes: &[UInt8]) -> Result<P, DecodeError>` for every packet `P`. It is an associated function, so a user `extend` function of the same name takes its place. `DecodeError` is a new prelude enum: `Length`, `Header`, `Crc`, `Range`. It is `Copy`, `Eq` and `Debug` like `EncodeError`.
- **Checks, in order:** the length must be `WIRE_SIZE`. In the header, the version, type, secondary-header flag and APID, the sequence flags (`0b11`) and the data length must be right; the sequence count isn't checked. The CRC must match. An enum field must hold one of its discriminants, and a `Bool` 0 or 1.
- **Compiler:** the type checker, `Builtin::Decode` in AIR (with the dump and the validator), and in LLVM a decoder per packet type next to the encoder. It reads big-endian with sign extension and multiplies a quantity by its `per`. It uses the runtime's `aether_rt_crc16`, which the browser runtime has too.
- **Tests:** `tests/ui/run/decode.ae` (the round trip and the four errors, on the simulator) and `tests/ui/types/decode.ae` (`decode` on a struct, a wrong argument, an unused result, a `Result` used as the packet).

**Decided:** quantities are `Float32` in programs, so a decoded `3.95 V` reads `3949.9998 mV`. SPEC says so instead of rounding behind the program's back.

**Left for later:** secondary headers, `@spacewire` and range-typed fields (none of them exist in packets yet).
