# Errors, Option and Result

Aether has no exceptions and no `null`. A value that might be missing is an `Option`, and an operation that might fail returns a `Result`. Both are ordinary enums.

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

There is no `panic`, no `unwrap` that aborts, and no hidden process exit. The operations that would panic in other languages either return a `Result` (`checked_add`, `try_into`), are proven safe by the compiler (array indexing with a proven-in-range index), or raise a declared fault:

```aether
let x = table[i]           // accepted only if `i < table.len()` is provable
let y = table.get(i)?      // returns None when out of range
let z = table.at_or_raise(i, LookupFault.Index)  // raises a declared fault
```

When the compiler cannot prove an index is in range, it asks you to choose:

```diag
error[E0801]: index may be out of bounds
  --> src/lookup.ae:7:15
   |
 7 |     let x = table[i]
   |                   ^ `i` is a `UInt8`; `table` has 200 elements
   |
help: prove the bound with a contract: `requires i < 200`
help: or handle it: `table.get(i)` returns an Option
```
