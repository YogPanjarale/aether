# Range types and contracts

Types tell the compiler what kind of value something is. Contracts tell it what values are allowed. Aether combines both ideas from Ada and SPARK: **range types** that restrict a numeric type, and **contracts** that state what a function requires and guarantees.

## Range types

```aether
type BatteryPct = Int range 0..=100
type Channel = UInt8 range 0..16
type Elevation = Float range -90.0 deg..=90.0 deg
```

A range type has the same representation as its base type, so a `BatteryPct` is a 32-bit integer at runtime. The difference is that the compiler tracks which values are possible and refuses code that could produce one outside the range.

```aether
fn set_channel(c: Channel) uses hw { ... }

set_channel(4)          // fine: a constant in range
set_channel(n)          // fine only if `n` is provably in 0..16
```

When the compiler cannot prove a value is in range, you choose what happens:

```aether
let c = Channel.try_from(n)?           // Result: Err(OutOfRange) when it doesn't fit
let c = Channel.clamp(n)               // clamp to the nearest bound
let c = n as Channel                   // accepted only if provably in range
```

Arithmetic on range types produces the base type, because `BatteryPct + BatteryPct` can reach 200. Convert back explicitly when you need the range again.

## Preconditions and postconditions

```aether
fn charge_pct(v: Volt) -> BatteryPct
    requires 3.0 V <= v and v <= 4.2 V
    ensures result <= 100
{
    let pct = ((v - 3.0 V) / 1.2 V * 100.0).round() as Int
    pct as BatteryPct
}
```

- `requires` states what callers must guarantee.
- `ensures` states what the function guarantees on return. `result` names the return value, and `old(x)` names the value of `x` on entry.

Contract expressions must be pure: they cannot allocate, touch hardware or raise faults.

## How contracts are checked

The compiler tries to prove every contract at compile time using the facts it has: constants, range types, earlier contracts, branch conditions and loop bounds. For each contract, one of three things happens:

| Outcome | What it means | In the build |
| --- | --- | --- |
| **Proven** | Holds on every path | No runtime cost |
| **Checked** | Could not be proven | A runtime check is inserted; failure raises `ContractFault` |
| **Assumed** | You wrote `assume`, taking responsibility | No check; listed in the report |

You decide which outcome is acceptable. In debug builds, everything that is not proven is checked. In release builds the default is the same, and the `[report]` policy can make **checked** contracts an error for code that must be fully proven:

```toml
[contracts]
release = "check"        # check | require-proof
```

## Seeing what was proven

```sh
$ aether report contracts
Contracts · 41 total

  proven    36
  checked    4   (runtime check inserted)
  assumed    1

  checked  src/power.ae:12   requires 3.0 V <= v      caller sensors.ae:40 passes an unchecked ADC value
  checked  src/power.ae:13   requires v <= 4.2 V      caller sensors.ae:40 passes an unchecked ADC value
  checked  src/telemetry.ae:88  ensures result.len() <= 256
  checked  src/modes.ae:19   invariant lo <= hi
  assumed  src/drivers/adc.ae:51  assume raw < 4096    "12-bit ADC: data register upper bits always read as zero"
```

Each **checked** entry tells you where to add a fact that would let the compiler prove it, often a range type at the caller.

## `assume`

`assume` tells the compiler to treat a condition as true. It is for facts about the outside world that no compiler could know, such as a hardware guarantee. Every `assume` must carry a justification string, and every one appears in the report:

```aether
let raw = self.DR.read()
assume raw < 4096, "12-bit ADC: data register upper bits always read as zero"
```

## Invariants

Structs can declare invariants, which are checked at construction and after every method that takes `&var self`:

```aether
struct Window {
    lo: Celsius
    hi: Celsius
    invariant lo <= hi
}
```

:::planned Full proof mode
A `--prove` mode that sends unproven contracts to an SMT solver, in the style of SPARK's GNATprove, is planned after the first release. The 0.1 compiler proves contracts using range analysis and simple symbolic reasoning, and inserts runtime checks for the rest.
:::
