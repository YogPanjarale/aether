# Errors, Option and Result

Aether has no exceptions and no `null`. A value that might be missing is an `Option`, and an operation that might fail returns a `Result`. Both are ordinary enums.

:::planned Partly available
`?` doesn't convert errors yet: the error types must match, and there is no `From`. `checked_add`, `try_into` and `at_or_raise` aren't built, and `get` works on a `Vec` but not on an array or slice. Recovery is each task's `on fault restart` or `on fault ignore`; there is no supervisor.
:::

```aether
enum Option<T> {
    Some(T)
    None
}

enum Result<T, E> {
    Ok(T)
    Err(E)
}
```

`T?` is shorthand for `Option<T>`:

```aether
fn find(id: UInt16) -> Reading? { ... }
```

## Defining errors

Errors are enums, usually one per module or driver:

```aether
@derive(Debug, Eq)
enum SensorError {
    NotReady
    Timeout
    OutOfRange(Celsius)
}
```

## The `?` operator

`?` unwraps an `Ok` or `Some`, or returns the `Err` or `None` from the current function:

```aether
fn read_both(t: &var Thermistor, b: &var BatteryMonitor) -> Result<Reading, SensorError> uses hw {
    let temp = t.read()?
    let battery = b.read()?
    Ok(Reading { temp, battery, taken_at: clock.now() })
}
```

When the error types differ, implement `From` for the outer error type and `?` converts automatically.

## Errors are not faults

Aether separates two kinds of failure:

| | Errors | Faults |
| --- | --- | --- |
| Represented as | `Result` and `Option` values | A task-level failure, raised with `raise` |
| Handled by | The caller, in code | The task's supervisor, by policy |
| Example | A sensor returned an implausible value | A sensor stopped responding entirely |
| Effect in signature | None; it's in the return type | `uses raise(SensorFault)` |

Use errors for conditions the caller can deal with. Raise a fault when the task cannot continue its job and recovery is a system-level decision, such as restarting the task or switching the satellite to safe mode.

```aether
let r = sensors.read(&var adc).or_raise(SensorFault.ReadFailed)
```

`or_raise` converts an `Err` into a fault. Faults are covered in [Faults, supervision and modes](../concurrency/faults-and-supervision.md).

## No panics

There is no `panic` and no `unwrap` that aborts. The operations that would panic in other languages return an `Option` or a `Result` (`get`, `try_from`), raise a fault you declared, or raise a **runtime fault**: `ArithmeticFault` for overflow or division by zero, and `ContractFault` for an index out of bounds.

```aether
let x = table[i]           // checked at run time, unless the compiler can show `i` is in range
let y = samples.get(i)?    // a `Vec`: returns None when out of range
let z = samples.get(i).or_raise(LookupFault.Index)  // raises a declared fault
```

Runtime faults aren't in signatures, and the compiler doesn't make you handle them. A task's `on fault` clause covers them too. Without one, a runtime fault **stops the program**:

```aether
task read every 10 ms
    state i: Size = 0
{
    let table: [UInt8; 3] = [10, 20, 30]
    let x = table[i]
    log.info("{x}")
    i += 1
}
```

```text
[80 ns] info read: 10
[10 ms] info read: 20
[20 ms] info read: 30
[30 ms] fault read: ContractFault, no handler; stopping
```

An index that is wrong in a constant is found when you compile:

```aether fails
const TABLE: [UInt8; 3] = [1, 2, 3]
const LAST: UInt8 = TABLE[3]
```

```diag
error[E0801]: index 3 is out of bounds
  --> src/lookup.ae:2:27
   |
 2 | const LAST: UInt8 = TABLE[3]
   |                           ^ the array has 3 values
```

The design goes further, and asks for a proof or a `get` wherever an index might be out of range. See [What Aether checks, and what it can't](../correctness/limits.md).
