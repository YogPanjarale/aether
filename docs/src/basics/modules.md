# Modules and visibility

:::planned Partly available
Renaming with `as`, `pub(package)` and `aether fmt --fix-effects` aren't built, and neither is the standard library as split up below. Today the built-in types, units, `log` and `clock` need no import, and the standard modules are `boards.SimSat`, `boards.ShrikeLite`, `web.dom`, `net.ws`, `net.tcp`, `net.ws_server` and `io.fs`.
:::

## Files are modules

Each `.ae` file is a module named after its path under `src/`:

| File | Module |
| --- | --- |
| `src/sensors.ae` | `sensors` |
| `src/drivers/adc.ae` | `drivers.adc` |
| `src/drivers/thermistor.ae` | `drivers.thermistor` |

`src/main.ae` holds the program's `system` and is the root of the build.

## Imports

```aether
import drivers.adc                     // use as `adc.Adc`, `adc.init(...)`
import drivers.thermistor.Thermistor   // use as `Thermistor`
import core.units.{Volt, Celsius, Duration}
import telemetry as tm                 // rename
```

Imports are at the top of a file and are not transitive: importing `telemetry` does not give you what `telemetry` imported.

## Visibility

Everything is private to its module unless marked `pub`:

```aether
pub struct Frame {
    pub apid: Apid
    seq: UInt16          // private: only this module can read or set it
}

pub fn encode(f: &Frame, out: &var [UInt8]) -> Result<Size, EncodeError> { ... }
fn crc(bytes: &[UInt8]) -> UInt16 { ... }   // private helper
```

`pub(package)` makes an item visible to the whole package but not to dependencies.

## Visibility and effects

Effects are inferred for private functions but must be written on `pub` functions. A public signature is a promise to other modules, so it is spelled out where a reader and a reviewer can see it:

```aether fails
pub fn sample(adc: &var Adc) -> UInt16 {
    adc.start()
    adc.DR.read()
}
```

```diag
error[E0401]: public function `sample` performs effects not declared in its signature
  --> src/sensors.ae:1:8
   |
 1 | pub fn sample(adc: &var Adc) -> UInt16 {
   |        ^^^^^^ inferred: `uses hw`
   |
help: add the effects to the signature: `pub fn sample(adc: &var Adc) -> UInt16 uses hw`
```

`aether fmt --fix-effects` writes the inferred clauses for you.

## The standard library

The standard library is split by what it requires from the target:

| Module | Contents | Profiles |
| --- | --- | --- |
| `core` | Numbers, units, `Option`, `Result`, iterators, fixed-capacity collections, formatting | All |
| `core.time` | `Instant`, `Duration`, clocks | All |
| `rt` | Tasks, channels, pools, shared values, supervision | All |
| `hw` | Register and pin abstractions, interrupt registration | `bare-metal`, `realtime` |
| `net` | Async TCP/IP and UDP sockets with bounded buffers | `realtime`, `native` |
| `link` | UART, SPI, I²C, CAN, CAN-FD and SpaceWire framing | All |
| `ccsds` | Space packet and transfer frame encoders | All |
| `os` | Files, processes and environment | `native` |

Using a module the active profile does not provide is a compile error, not a link error.
