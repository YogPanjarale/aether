# Fixed-capacity collections

A fixed-capacity collection carries its capacity in its type. A `Vec<Reading, 64>` holds at most 64 readings and occupies the same amount of memory whether it holds 0 or 64. Nothing grows and nothing reallocates.

:::planned Two of these are built
Today's compiler has `Vec` and `Ring`. `Map`, `Set`, `Queue`, `String<N>`, `BitSet` and `push_or_drop` aren't built. Native and browser programs also have `List`, `Text` and `HashMap`, which grow in a declared heap (`SPEC.md` E.4 to E.6).
:::

| Type | Use it for |
| --- | --- |
| `Vec<T, N>` | An ordered list of up to `N` items |
| `Ring<T, N>` | A circular buffer that can overwrite its oldest item |
| `Map<K, V, N>` | A key–value map with up to `N` entries (open addressing) |
| `Set<T, N>` | A set of up to `N` items |
| `Queue<T, N>` | A first-in, first-out queue within one task |
| `String<N>` | UTF-8 text of up to `N` bytes |
| `BitSet<N>` | `N` flags packed into bits |

## Full is a normal outcome

Operations that add items return a `Result`, because "full" is something your code must decide how to handle:

```aether
var faults: Vec<FaultCode, 16> = Vec.new()

match faults.push(code) {
    Ok(()) => {}
    Err(Full(code)) => { stats.dropped_faults += 1 }   // the rejected item is handed back
}
```

`Full` carries the item that did not fit, so nothing is lost silently. For the common cases there are helpers that state the policy in their name:

```aether
history.push_overwrite(r)      // Ring: drop the oldest
faults.push_or_drop(code)      // Vec: drop the new item
log_lines.push(line)?          // propagate the error
```

## Capacities are constants

Capacities are compile-time constants, so you can compute them:

```aether
const SENSORS: Size = 6
const SAMPLES_PER_SENSOR: Size = 10
const WINDOW: Size = SENSORS * SAMPLES_PER_SENSOR

var window: Vec<Reading, WINDOW> = Vec.new()
```

Functions that work with any capacity will take it as a constant generic. That works for arrays (`[T; N]`) today, but not yet for `Vec`:

```aether
fn mean<const N: Size>(xs: &Vec<Celsius, N>) -> Celsius? { ... }
```

## Iterating

Iterators are lazy and never allocate. A chain of them becomes one loop over the collection, and nothing is stored between the steps:

```aether
let hottest = readings.iter().map(|r| r.temp).max()
let critical = faults.iter().filter(|f| f.is_critical()).count()
let threes = (0..20).filter(|i| i % 3 == 0).take(3).sum()
```

An iterator gives copies of elements that are `Copy` and borrows of the others, and a closure like `|r| r.temp` reads a field the same way through either. The chain borrows the collection until it's used up, so a closure in it can't change the collection. An iterator is used where it's made: end the chain with a method such as `count`, `sum`, `max`, `any`, `find`, `fold` or `collect_bounded`, or loop over it with `for`. `SPEC.md` F.10 lists them all.

Because the collection has a fixed capacity, every iterator over it has a known maximum length, which the resource analyzer uses to bound loops without a `bound` annotation.

## Collecting

`collect` needs to know where the results go, so it takes a capacity:

```aether
let hot: Vec<Reading, 8> = readings.iter().filter(|r| r.temp > 60.0 degC).collect_bounded()?
```

`collect_bounded` returns `Err(Full(x))`, with the first reading that didn't fit, if more than eight readings match. Here `Reading` is `Copy`; for elements that aren't, the iterator gives borrows, so `map` out the values to keep first.

:::planned TODO: not in the compiler yet
If the source's capacity is no larger than the target's, the compiler will know it can't fail and accept `collect` (without `_bounded`). Until then, use `collect_bounded`.
:::
