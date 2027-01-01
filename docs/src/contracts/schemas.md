# Schemas

Satellites fly for fifteen years; ground software is replaced every few. Robots in a fleet run different firmware versions on the same network. Data in these systems must survive **version skew**: a newer sender talking to an older receiver, and the other way round.

Protocol Buffers solved this for services by numbering fields and defining what a reader does with numbers it doesn't know. Aether adopts the same model as a language construct, the **schema**, and adds the two things embedded systems need: bounded sizes and physical units.

:::planned Not in the compiler yet
`schema` is `E0190` in today's compiler, and there is no `aether schema` command, codec or `.proto` support. Of the table below, only `packet` is built, for CCSDS packets (`SPEC.md` 3.10).
:::

| Declaration | Layout | Evolves across versions | Use it for |
| --- | --- | --- | --- |
| [`packet`](../hardware/packets.md) | Fixed, bit-exact | No: a change is a new packet | CCSDS, CAN and other formats defined by a standard |
| `schema` | Tagged fields, like protobuf | Yes, with checked rules | Telemetry, commands and messages between independently updated systems |
| `@derive(Json)` on a struct | Field names | Loosely | Data that never leaves one program version |

## Declaring a schema

```aether src/schemas/hk.ae
schema Housekeeping {
    op_mode: Mode                                  @ 1
    temp: Celsius per 0.01 degC                 @ 2
    battery: Volt per 1 mV                      @ 3
    faults: Vec<FaultCode, 16>                  @ 4
    note: Option<String<64>>                    @ 5    // added in v2
    reserved @ 6                                       // was `heater_on: Bool`, removed in v3
}

@open
schema enum Mode {
    Nominal @ 1
    Safe    @ 2
    Detumble @ 3
}
```

Every field has a **field number** after `@`, the same notation registers use for bit positions. The number, not the name or position, identifies the field on the wire, so fields can be renamed or reordered freely. `reserved` marks a number that was used once and may never be used again.

A schema is also an ordinary type. You construct it, match on it and pass it around like a struct:

```aether
let hk = Housekeeping {
    op_mode: Mode.Nominal,
    temp: r.temp,
    battery: r.battery,
    faults: Vec.new(),
    note: None,
}
```

### What protobuf has, and what Aether adds

| Protobuf | Aether schema | Difference |
| --- | --- | --- |
| `int32 temp = 2;` | `temp: Celsius per 0.01 degC @ 2` | The unit and scale are part of the declaration and checked |
| `repeated FaultCode faults = 4;` | `faults: Vec<FaultCode, 16> @ 4` | Every repeated field and string has a capacity |
| `optional string note = 5;` | `note: Option<String<64>> @ 5` | |
| `oneof payload { ... }` | A `schema enum` with data, each variant numbered | Matched exhaustively |
| `map<string, int32>` | `Map<String<16>, Int32, 8> @ n` | Bounded |
| `reserved 6;` | `reserved @ 6` | |
| Enums are open; unknown values are kept as integers | Closed by default; `@open` adds an `Unknown(Int32)` variant | You decide whether unknown values are an error |

Because every field is bounded, the compiler knows the largest possible encoding of every schema. It is available as `Housekeeping.MAX_WIRE_SIZE`, so you can size buffers and check frame limits at compile time:

```aether
comptime assert Housekeeping.MAX_WIRE_SIZE <= 256, "must fit one telemetry frame"
```

Decoding is bounded the same way. A message claiming 40 fault codes is rejected with `Err(SchemaError.Capacity { field: "faults", limit: 16 })` rather than overflowing a buffer, which matters when the bytes come from a radio.

## Wire formats

A schema describes data; a **codec** decides the bytes:

| Codec | Bytes on the wire | Interoperates with |
| --- | --- | --- |
| `Proto` | Protocol Buffers binary encoding | Every protobuf library, in any language |
| `Cbor` | CBOR with integer keys (the field numbers) | CBOR libraries; compact on constrained links |
| `Json` | The protobuf JSON mapping, with field names | Browsers, `curl`, log tools |

```aether
let n = hk.encode<Proto>(&var buf)?
let back = Housekeeping.decode<Proto>(&buf[0..n])?
```

Scaled fields are sent as integers in their declared scale, so `temp: Celsius per 0.01 degC` travels as a zig-zag varint of hundredths of a degree. Any protobuf reader can decode it; the exported `.proto` (below) documents the unit.

Unknown fields, from a sender with a newer schema, are skipped by default. A program that relays messages it doesn't understand, such as a gateway, can keep them with `@keep_unknown(max = 128 B)`, which re-emits them when the message is encoded again.

## Evolving a schema safely

The rules for changing a schema without breaking other versions are easy to state and easy to forget. Aether checks them against a lock file.

```sh
$ aether schema lock                 # record the current schemas, typically at each release
$ aether schema check                # compare the working tree with schema.lock
```

`schema.lock` records every published schema's field numbers, types, units, scales and capacities. `aether build` runs the check too, so a breaking change fails the build:

```diag
error[E1401]: field number 6 of `Housekeeping` is reserved
  --> src/schemas/hk.ae:8:32
   |
 8 |     heater_duty: Ratio         @ 6
   |                                ^^^ `6` was `heater_on: Bool` in schema.lock (v2.1.0)
   |
note: an older sender would put a Bool where this version expects a Ratio
help: use the next free number, `@ 7`
```

| Change | Verdict | Why |
| --- | --- | --- |
| Add a field with a new number | Compatible | Old readers skip it; new readers see `None` or the default |
| Rename a field | Compatible | Names are not on the wire (but they are in JSON; see the warning below) |
| Remove a field and reserve its number | Compatible | |
| Remove a field without reserving it | Error `E1402` | A later field could reuse the number |
| Reuse a reserved or existing number | Error `E1401` | |
| Change a field's type incompatibly | Error `E1403` | `Int32` to `Int64` is fine; `Int32` to `String` is not |
| Change a field's unit or scale | Error `E1404` | `per 0.01 degC` to `per 0.1 degC` silently changes every value by ten times |
| Lower a capacity | Error `E1405` | New readers would reject data old senders produce |
| Raise a capacity | Warning `W1401` | Old readers reject values longer than their limit |
| Remove a variant from an enum | Error `E1406` | Old senders still produce it |

The unit check is one protobuf cannot do, because protobuf does not know what the numbers mean. A scale change is a classic source of telemetry bugs that a type checker misses. Aether catches it because the scale is part of the schema.

Renaming changes the JSON encoding, so `aether schema check` warns about renames when any topic or service uses the `Json` codec for that schema.

## Protobuf files in and out

Schemas interoperate with the protobuf ecosystem in both directions.

**Export** turns Aether schemas into `.proto` files, so Python, Go, C++, Java and TypeScript teams can use the standard `protoc` toolchain:

```sh
$ aether schema export --format proto --out ../ground/protos/
```

```text ../ground/protos/fleet/hk.proto
// Generated by aether 0.3 from src/schemas/hk.ae. Do not edit.
syntax = "proto3";
package fleet;

message Housekeeping {
  Mode mode = 1;
  sint32 temp = 2;              // unit: 0.01 degC
  uint32 battery = 3;           // unit: 1 mV
  repeated FaultCode faults = 4;  // max 16
  optional string note = 5;     // max 64 bytes
  reserved 6;
}
```

**Import** turns existing `.proto` files into Aether schemas. List them in the manifest:

```toml aether.toml
[interfaces]
proto = ["protos/robot/*.proto"]

[interfaces.proto.bounds]          # protobuf has no capacities; supply them
"robot.PointCloud.points" = 4096
"*.string" = 64                    # default for every string field
```

The toolchain generates ordinary Aether modules under `target/gen/`, which you can open and read. Protobuf has no capacities, so you supply them; a field without one is an error, not an unbounded buffer. Units can be added the same way, with `[interfaces.proto.units]`. See [Interface formats](interchange.md) for how imports work in general.

:::design Why schemas are part of the language
Protobuf is a separate language with a code generator. That works well between services, but it puts the most important contract in a system, the shape of its data, outside the compiler that checks everything else. Making `schema` a declaration means the same compiler checks units, capacities, version compatibility and every use of every field, and the `.proto` files become an export for the rest of the world rather than a second source of truth.
:::
