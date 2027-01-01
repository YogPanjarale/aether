# Traits and generics

:::planned Partly available
Most of this page is built, trait objects and slots included. What isn't: a constant parameter as the capacity of a `Vec` and converting to `T` with `as` (both in `average`), quantities as `Numeric`, `Ord` for your own types, the `io` effect, and the traits `Encode`, `Decode` and `Drop`.
:::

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

A trait can give a method a **default body**, which an implementation gets when it leaves the method out. The body can call the trait's other methods, and when a type overrides one, the default calls the override:

```aether
trait Shape {
    fn area(&self) -> Int32
    fn twice(&self) -> Int32 { self.area() * 2 }
}

impl Shape for Square {
    fn area(&self) -> Int32 { self.side * self.side }   // `twice` comes from the trait
}
```

An implementation may use **fewer** effects than its trait declares, but never more. A trait's `uses` clause is an upper bound that every caller can rely on, and a default body keeps to it too.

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

An associated type can carry bounds and a default. Generic code can rely on the bounds without a `where` clause, and an `impl` that doesn't name the type gets the default:

```aether
trait Sensor {
    type Output: Debug + Copy
    type Unit = Int32
    fn read(&var self) -> Self.Output
}
```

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

## Generic traits

A trait can take type parameters of its own. Each `impl` names them, and a bound either names them too or leaves them to be decided by the type's `impl`:

```aether
trait Convert<T> {
    fn convert(&self) -> T
}

impl Convert<Celsius> for Thermistor {
    fn convert(&self) -> Celsius { ... }
}

fn average<C: Convert<Celsius>>(sensors: &[C]) -> Celsius { ... }
fn first<T, C: Convert<T>>(c: &C) -> T { c.convert() }     // `T` comes from `C`'s `impl`
```

:::planned TODO: more than one `impl` per type
For now a type implements a generic trait once, whatever its arguments, so `Reading` can't be both `Convert<Celsius>` and `Convert<Kelvin>`. Trait objects of generic traits (`&dyn Convert<Celsius>`) aren't built either.
:::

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

A struct gets `Default` by deriving it, which gives each field its own default (zero, `false`, `None`), or with an `impl` that picks the values:

```aether
@derive(Default)
struct Gains { p: Float32; i: Float32; enabled: Bool }

struct Limits { lo: Int32; hi: Int32 }

impl Default for Limits {
    fn default() -> Limits { Limits { lo: -5, hi: 5 } }
}

fn reset<T: Default>(x: &var T) { *x = T.default() }
```

## No trait objects by default

Aether has no hidden dynamic dispatch. When you do need to choose an implementation at runtime, use an enum, which keeps the set of possibilities closed and the stack size known:

```aether
enum AnySensor {
    Thermistor(Thermistor)
    Pt1000(Pt1000)
}
```

When one function should take any implementation without being compiled once per type, borrow it as a **trait object**. The call goes through a table of the type's methods, and has the effects the trait declares:

```aether
fn describe(s: &dyn Shape) -> Int32 { s.twice() }

describe(&square)
describe(&rect)
```

Only methods that take `&self` or `&var self`, and don't mention `Self` or type parameters elsewhere, can be called this way.

To keep different types in one collection, own them in a heap: `Box<dyn Shape, in main>` holds any type that implements `Shape`, and a `Box<Square, in main>` becomes one where one is wanted. Heaps exist on `native` and `wasm-browser`; see [Allocators](../performance/allocators.md#trait-objects).

```aether
var all: List<Box<dyn Shape, in main>, in main> = List.new()
all.push(Box.new(Square { side: 3 }))
all.push(Box.new(Rect { w: 2, h: 5 }))
for s in &all { total += s.area() }
```

Boards have no heap. There, keep each value in a **slot**: `Slot<dyn Sensor, 16>` holds any type that implements `Sensor` and fits in 16 bytes, in place, with the address of its type's method table. Slots go in arrays, `state` and anywhere else a value can, and the compiler checks that each value put in one fits (`E0506`):

```aether
var sensors: [Slot<dyn Sensor, 16>; 2] = [
    Slot.new(Thermistor { raw: 21 }),
    Slot.new(Counter { n: 0, step: 5 }),
]
for i in 0..2 { total += sensors[i].read() }
```

Every slot of one type takes the same space, the size of the largest value you mean to keep, so an enum is smaller when the set of types is known.
