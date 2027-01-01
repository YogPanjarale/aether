# Pattern matching

:::planned Partly available
String and quantity patterns (`"ok"`, `3.3 V..3.6 V`), ranges with an open end, array and slice patterns, and variants with named fields (`.SetMode { mode }`) aren't built. The other patterns are, with exhaustiveness checks, guards, `if let` and `let ... else`.
:::

`match` takes a value, compares it against patterns in order and runs the first arm that matches. Every possible value must be covered, so adding a variant to an enum turns every incomplete `match` into a compile error. That is a feature: it shows you every place that needs to handle the new case.

```aether
fn rate_for(op_mode: Mode) -> Hertz {
    match op_mode {
        .Nominal => 1 Hz
        .Safe => 0.1 Hz
        .Fault(code) if code.is_critical() => 0.0 Hz
        .Fault(_) => 0.05 Hz
    }
}
```

## Patterns

| Pattern | Matches |
| --- | --- |
| `42`, `"ok"`, `true` | A literal value |
| `0..=9` | Any value in a range |
| `x` | Anything, binding it to `x` |
| `_` | Anything, without binding |
| `.Fault(code)` | An enum variant, binding its payload |
| `.SetMode { mode }` | A variant with named fields |
| `Reading { temp, .. }` | A struct, binding some fields and ignoring the rest |
| `(a, b)` | A tuple |
| `[first, .., last]` | An array or slice by position |
| `p1 \| p2` | Either pattern |
| `p if cond` | A pattern with a guard |

Quantity literals work in range patterns:

```aether
let band = match battery {
    ..3.3 V => Band.Critical
    3.3 V..3.6 V => Band.Low
    _ => Band.Ok
}
```

## Exhaustiveness

```aether fails
fn name(m: Mode) -> Str {
    match m {
        .Nominal => "nominal"
        .Safe => "safe"
    }
}
```

```diag
error[E0207]: `match` does not cover every value of `Mode`
  --> src/modes.ae:2:11
   |
 2 |     match m {
   |           ^ pattern `.Fault(_)` not covered
   |
help: add an arm: `.Fault(_) => ...`
```

## `if let` and `let ... else`

When you only care about one pattern, `if let` is shorter than a `match`:

```aether
if let Some(r) = readings.rx.try_recv() {
    history.push_overwrite(r)
}
```

`let ... else` binds a pattern or leaves the current block:

```aether
let Some(frame) = frames.take(Frame.empty()) else {
    stats.pool_exhausted += 1
    return
}
```

## Matching moves or borrows

Matching on a value moves it if a pattern binds a non-`Copy` payload. Match on a reference to borrow instead:

```aether
match &cmd {
    .SetMode { op_mode } => apply(op_mode)    // `op_mode` is a `&Mode`
    _ => {}
}
```
