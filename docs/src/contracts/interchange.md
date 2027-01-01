# Interface formats

Protocol Buffers is one example of a general idea: describe an interface once, in a machine-readable form, and generate or check everything else from it. Most engineering domains have such a format. Space has XTCE for telemetry and telecommand databases, automotive and robotics have DBC files for CAN, microcontroller vendors publish SVD files for their registers, and web APIs have OpenAPI and AsyncAPI.

Aether treats its own declarations as the source of truth and connects them to these formats in both directions: **import** a format to generate Aether declarations, and **export** Aether declarations so other tools stay in sync.

:::planned Not in the compiler yet
Nothing on this page is in today's compiler: there is no `aether interface` command, no `[interfaces]` table, and no import or export of any format here. The one related thing that is built is the `.d.ts` file `aether build` writes beside a web page's module. "Yes" in the table means designed.
:::

| Domain | Standard format | Aether declaration | Import | Export |
| --- | --- | --- | --- | --- |
| Messages | Protocol Buffers `.proto` | [`schema`](schemas.md) | Yes | Yes |
| RPC | gRPC / Connect services in `.proto` | [`service`](services.md) | Yes | Yes |
| JSON documents | JSON Schema | `schema`, `@derive(Json)` types | Yes | Yes |
| HTTP APIs | OpenAPI 3.1 | `#route` handlers and `service` over Connect | Client generation | Yes |
| Publish/subscribe | AsyncAPI 3 | [`topic"..."`](../networking/pubsub.md#typed-mqtt-topics) declarations | — | Yes |
| Space telemetry and telecommand | XTCE (CCSDS 660), Yamcs and OpenC3 COSMOS definitions | [`packet`](../hardware/packets.md), parameter tables | XTCE | Yes |
| CAN buses | DBC | `@can` packets | Yes | Yes |
| Microcontroller registers | CMSIS-SVD | [`device`](../hardware/devices-and-registers.md) | Yes | — |
| Browser code | TypeScript `.d.ts` | `@export(js)` functions, schemas | — | Yes |
| Robotics middleware | ROS 2 `.msg`/`.srv`, DDS IDL | `schema`, `service` | Planned | Planned |

## Importing

Imports are listed in the manifest:

```toml aether.toml
[interfaces]
proto = ["protos/robot/*.proto"]
dbc   = ["vehicle/drive_bus.dbc"]
svd   = ["vendor/STM32F407.svd"]
xtce  = ["ground/legacy_payload.xml"]
```

The toolchain turns each file into ordinary Aether modules under `target/gen/`. Three properties make this safe:

- **It is a build step, not compile-time code.** [Compile-time code](../correctness/comptime.md) cannot read files, and that rule stays. The manifest names the inputs, the toolchain reads them, and their hashes go into the build evidence, so a flight build records exactly which DBC or SVD it was built from.
- **The output is readable.** `target/gen/drive_bus.ae` is Aether you can open, read and review. There is no hidden generated code.
- **Missing facts are errors.** Most formats lack something Aether needs: protobuf has no capacities, DBC signals have units only as free text, and SVD has no ownership. You supply the missing facts in the manifest, and the import fails until you do, rather than guessing.

For example, a DBC signal becomes a packet field with a real unit:

```text vehicle/drive_bus.dbc (excerpt)
BO_ 291 MotorStatus: 8 MotorCtl
 SG_ speed : 0|16@1+ (0.1,0) [0|6000] "rpm" Dashboard
 SG_ current : 16|16@1- (0.01,0) [-200|200] "A" Dashboard
```

```aether target/gen/drive_bus.ae
// Generated from vehicle/drive_bus.dbc (sha256 3f9c…). Do not edit.
@can(id = 0x123, dlc = 8)
@endian(little)
pub packet MotorStatus {
    speed: AngularVelocity as UInt16 per 0.1 rpm range 0 rpm..=6000 rpm
    current: Ampere as Int16 per 0.01 A range -200 A..=200 A
}
```

Units the importer recognises (`"rpm"`, `"A"`, `"degC"`) are mapped automatically. Anything else needs an entry in `[interfaces.dbc.units]`.

## Exporting

```sh
$ aether interface export --format xtce     --out ground/obc.xtce.xml
$ aether interface export --format cosmos   --out ground/cosmos/targets/OBC/
$ aether interface export --format proto    --out ground/protos/
$ aether interface export --format asyncapi --out docs/fleet.asyncapi.yaml
$ aether interface export --format openapi  --out docs/ops.openapi.yaml
$ aether interface export --format dbc      --out vehicle/drive_bus.dbc
```

Exports keep what each format can hold: units go into XTCE unit sets, OpenAPI `x-unit` extensions and protobuf comments; ranges become XTCE valid ranges and JSON Schema `minimum`/`maximum`; capacities become `maxItems` and `maxLength`.

The most valuable export in a space project is usually XTCE or COSMOS. The ground system's telemetry database is generated from the same `packet` declarations the flight software encodes, so the two cannot drift apart silently.

## Checking for drift

Generated files get edited by hand, or regenerated from an old commit. `aether interface check` compares an exported file with the current source and fails if they differ in anything that matters:

```sh
$ aether interface check ground/obc.xtce.xml
error[E1420]: ground/obc.xtce.xml is out of date with the flight software
  - Housekeeping.battery: scale is 1 mV in src/telemetry.ae, 10 mV in the XTCE file
  - packet `ThermalStatus` (APID 0x044) is missing from the XTCE file
help: regenerate with `aether interface export --format xtce --out ground/obc.xtce.xml`
```

Run it in CI for every exported file, and a ground database can no longer fall behind the code it describes.

:::design One source of truth
Every format in the table above exists because some team needed one authoritative description of an interface. The trouble starts when a project has several: a `.proto`, a hand-written C struct, a ground database and a spreadsheet, each describing the same bytes. Aether's answer is to make the language's own declarations the authority, because they are the only description a compiler checks against the code that actually sends and receives the bytes, and to treat every other format as an export or an import.
:::
