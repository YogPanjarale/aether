# Traits and generics

## Traits

A trait describes behaviour that several types can share. It lists method signatures, including their effects:

```aether
trait Sensor {
    type Output
    fn read(&var self) -> Result<Self.Output, SensorError> uses hw
}
```

Types implement traits with `impl`:

```aether
struct Thermistor {
    adc: Adc
    channel: UInt8
}

impl Sensor for Thermistor {
    type Output = Celsius

    fn read(&var self) -> Result<Celsius, SensorError> uses hw {
        let raw = self.adc.convert(self.channel)?
        Ok(steinhart_hart(raw))
    }
}
```

An implementation may use **fewer** effects than its trait declares, but never more. A trait's `uses` clause is an upper bound that every caller can rely on.

## Generics

Functions and types can be generic over types and over constants:

```aether
fn max<T: Ord>(a: T, b: T) -> T {
    if a > b { a } else { b }
}

fn average<T: Numeric, const N: Size>(xs: &Vec<T, N>) -> Option<T> {
    if xs.is_empty() { return None }
    Some(xs.iter().sum() / xs.len() as T)
}
```

Constant generics (`const N: Size`) are how capacities flow through the type system. A `Vec<Reading, 64>` and a `Vec<Reading, 8>` are different types, and functions that work with any capacity say so with `const N`.

Generic code is monomorphised: each instantiation is compiled separately, so generics have no runtime cost. The [resource analyzer](../memory/budgets.md) runs after monomorphisation and measures each instantiation on its own.

## Trait bounds

Bounds go after the type parameter, or in a `where` clause when they get long:

```aether
fn log_all<S>(sensors: &var [S]) uses hw, io
    where S: Sensor, S.Output: Debug
{
    for s in sensors {
        if let Ok(v) = s.read() { log.debug("{v:?}") }
    }
}
```

## Standard traits

| Trait | Meaning |
| --- | --- |
| `Copy` | Values are duplicated on assignment instead of moved |
| `Eq`, `Ord` | Equality and ordering |
| `Debug` | Can be formatted with `{x:?}` |
| `Default` | Has a default value, `T.default()` |
| `Numeric` | Supports arithmetic; implemented by numbers and quantities |
| `Encode`, `Decode` | Can be written to and read from bytes; usually derived by `packet` |
| `Drop` | Runs code when a value goes out of scope |

## No trait objects by default

Aether has no hidden dynamic dispatch. When you do need to choose an implementation at runtime, use an enum, which keeps the set of possibilities closed and the stack size known:

```aether
enum AnySensor {
    Thermistor(Thermistor)
    Pt1000(Pt1000)
}
```

:::planned Trait objects on embedded targets
`dyn Trait` values stored in fixed-size slots, for example `Slot<dyn Sensor, 64>`, are designed but scheduled after the first release. On `native` and `wasm-browser`, `Box<dyn Trait, in heap>` is available now; see [Allocators](../performance/allocators.md#trait-objects).
:::
