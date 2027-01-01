# Packets and wire formats

Data leaving the processor must be laid out exactly: field order, widths, byte order, scaling. A `packet` declaration describes that layout once and generates the encoder, decoder and size constants from it.

A packet's layout is fixed: change a field and you have a new packet. That is right for formats a standard defines bit by bit, such as CCSDS or CAN. For messages that must keep working while sender and receiver are updated separately, use a [schema](../contracts/schemas.md), which numbers its fields the way Protocol Buffers does.

:::planned Partly available
CCSDS packets are built: `@ccsds`, scaled fields, `encode` and `decode`, `WIRE_SIZE`, the CRC and the sequence counts (`SPEC.md` 3.10). `@can`, `@frame`, `@spacewire`, `@endian`, `saturate`, secondary headers and `clock.uptime()` aren't.
:::

## A housekeeping packet

```aether
@ccsds(apid = 0x042, kind = telemetry)
packet Housekeeping {
    op_mode: Mode as UInt8
    temp: Celsius as Int16 per 0.01 degC
    battery: Volt as UInt16 per 1 mV
    current: Ampere as Int16 per 1 mA
    faults: UInt16
    uptime: Duration as UInt32 per 1 s
}
```

Each field states its value type and its wire type. `per` gives the scaling: `temp: Celsius as Int16 per 0.01 degC` stores 21.53 °C as the integer 2153. Because units are types, the compiler knows the conversion and rejects a scale with the wrong dimension (`per 1 mV` on a temperature).

The generated API:

```aether
let hk = Housekeeping { op_mode, temp, battery, current, faults: fault_log.count(), uptime: clock.uptime() }

let n = hk.encode(&var buf)?                     // writes header + fields + CRC, returns length
let back = Housekeeping.decode(&buf[0..n])?      // validates header, length and CRC

comptime assert Housekeeping.WIRE_SIZE == 6 + 13 + 2   // primary header + data + CRC
```

## Encoding rules

| Option | Default | Meaning |
| --- | --- | --- |
| Byte order | Big-endian | `@endian(little)` to change |
| Out-of-range values | Error | A value that does not fit its wire type returns `Err(EncodeError.Range)`; `saturate` clamps instead |
| CRC | Always, for CCSDS | CRC-16/CCITT-FALSE over the header and fields, after the last field |
| Sequence counts | Automatic | CCSDS sequence counters are maintained per APID by the encoder |

## CCSDS

The `ccsds` module implements the CCSDS Space Packet Protocol primary header (version, type, APID, sequence flags and count, data length) and secondary headers for time codes. `@ccsds(apid = ..., kind = telemetry | telecommand)` is all a packet needs.

:::planned Transfer frames
CCSDS TM/TC transfer frames, virtual channels and COP-1 are planned as library features on top of packets.
:::

## CAN and CAN-FD

```aether
@can(id = 0x120, format = standard)
packet MotorCommand {
    rpm: WheelSpeed as Int16 per 1 rpm
    torque_limit: Float as UInt8 per 0.5
}

@can(id = 0x121, fd = true)
packet ImuSample { ... }
```

Classic CAN frames hold at most 8 bytes of data and CAN-FD frames at most 64, and the compiler checks it:

```diag
error[E1002]: packet `MotorStatus` does not fit a classic CAN frame
  --> src/can_msgs.ae:12:1
   |
12 | @can(id = 0x130, format = standard)
   | ----------------------------------- classic CAN: 8 data bytes
13 | packet MotorStatus {
   |        ^^^^^^^^^^^ encodes to 10 bytes
   |
help: use `fd = true` for CAN-FD (up to 64 bytes), or split the packet
```

## SpaceWire, UART and raw links

For links without a standard packet format, `@frame` describes a custom framing with sync words, length fields and a checksum:

```aether
@frame(sync = 0xEB90, length = UInt16, crc = crc16_ccitt)
packet DebugRecord { ... }
```

SpaceWire packets use `@spacewire(address = [...])`, which prepends path addresses and appends the end-of-packet marker.

## Decoding untrusted input

Decoders never trust their input. A decode either returns a valid value, with every field in range and every range type satisfied, or an error saying what was wrong. A malformed telecommand cannot produce an invalid `Mode` or an out-of-range `BatteryPct` inside the program.
