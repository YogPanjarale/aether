# Structs and enums

:::planned Partly available
Tuple and unit structs, `@layout`, `invariant`, variants with named fields, and `@repr` on an enum whose variants carry data aren't built. Today struct fields always stay in the order they're declared.
:::

## Structs

A struct groups named fields. Fields are written one per line, with no commas:

```aether
struct Reading {
    temp: Celsius
    battery: Volt
    taken_at: Instant
}
```

Create one by naming every field. When a local variable has the same name as a field, write it once:

```aether
let temp = thermistor.read()?
let r = Reading { temp, battery: 3.71 V, taken_at: clock.now() }
```

Access fields with a dot, and update a mutable binding's fields directly:

```aether
var r = Reading { ... }
r.battery = 3.68 V
```

### Tuple structs and unit structs

```aether
struct Apid(UInt16)        // a single-field wrapper with its own type
struct Heartbeat           // no fields
```

Wrapper structs are a cheap way to keep values with the same representation apart. An `Apid` and a sequence number are both `UInt16`, but you cannot pass one where the other is expected.

### Struct layout

By default the compiler may reorder fields to reduce padding. For data that must match hardware or a wire format, fix the layout:

```aether
@layout(c)          // C-compatible field order and alignment
@layout(packed)     // no padding at all
```

Wire formats are usually better described with [`packet`](../hardware/packets.md), which also generates encoders.

## Enums

An enum is a value that is exactly one of several variants. Variants may carry data:

```aether
enum Mode {
    Nominal
    Safe
    Fault(FaultCode)
}

enum Command {
    Ping
    SetMode { op_mode: Mode }
    Reboot { delay: Duration }
}
```

Variants are named through their enum, `Mode.Safe` or `Command.SetMode { mode: Mode.Safe }`. Inside a `match` on a value of known type you can drop the prefix:

```aether
match cmd {
    .Ping => reply(Ack)
    .SetMode { op_mode } => system.enter(op_mode)
    .Reboot { delay } => schedule_reboot(delay)
}
```

### Enums with fixed representations

Enums that cross a wire or map to register values can fix their discriminants:

```aether
@repr(UInt8)
enum Mode {
    Nominal = 0x01
    Safe = 0x02
    Fault(FaultCode) = 0x0F
}
```

## Deriving common behaviour

`@derive` generates standard trait implementations:

```aether
@derive(Copy, Eq, Debug)
struct Vec3 {
    x: Float
    y: Float
    z: Float
}
```

`Copy` is special: it changes how values of the type move. See [Ownership and moves](../memory/ownership.md).

## Invariants

A struct can state an invariant that every value must satisfy. The compiler checks it at construction and after every method that takes `&var self`:

```aether
struct Window {
    lo: Celsius
    hi: Celsius

    invariant lo <= hi
}
```

See [Range types and contracts](../correctness/contracts.md).
