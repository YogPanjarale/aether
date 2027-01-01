# Borrowing

:::planned Partly built
Today's compiler has `&T`, `&var T` and slices as parameters and local names, with the three rules below. Borrows are **lexical**: one bound with `let` lasts to the end of its block. Borrows that end at their last use, returning borrows (and `from`), and `Vec` methods such as `last` and `remove_first` aren't built (`SPEC.md` 9.2).
:::

Moving a value every time you want to look at it would be tedious. A **borrow** lets code use a value without taking ownership.

| Form | Name | Allows |
| --- | --- | --- |
| `&T` | Shared borrow | Reading. Any number may exist at once. |
| `&var T` | Exclusive borrow | Reading and writing. Only one may exist, and no shared borrows alongside it. |

```aether
fn checksum(bytes: &[UInt8]) -> UInt16 { ... }
fn stamp(frame: &var Frame, seq: UInt16) { frame.seq = seq }

var frame = Frame.empty()
stamp(&var frame, 7)
let sum = checksum(frame.bytes())
```

`&var` is Aether's spelling of Rust's `&mut`. It reuses the `var` keyword so that "this can change" always reads the same way.

## The borrowing rules

1. At any point, a value has either one exclusive borrow or any number of shared borrows.
2. A borrow cannot outlive the value it borrows from.
3. While a value is borrowed, it cannot be moved.

A borrow passed straight to a call lasts for the call. A borrow bound with `let` lasts until the end of its block, so today you put it in an inner block to end it sooner. The design is for a borrow to end at its last use, which would make this compile:

```aether
var history: Vec<Reading, 64> = Vec.new()
let latest = history.last()         // shared borrow starts
log.debug("{latest:?}")             // ... and ends here, at its last use
history.push(r)?                    // fine: no borrow is live
```

## Conflicting borrows

```aether fails
var readings: Vec<Reading, 64> = Vec.new()
for r in &readings {
    if r.is_stale() { readings.remove_first() }
}
```

```diag
error[E0302]: cannot borrow `readings` exclusively while it is borrowed
  --> src/history.ae:3:23
   |
 2 | for r in &readings {
   |          --------- shared borrow starts here, lasts for the whole loop
 3 |     if r.is_stale() { readings.remove_first() }
   |                       ^^^^^^^^ exclusive borrow needed here
   |
help: collect the decision first, then mutate after the loop:
      `let stale = readings.iter().take_while(|r| r.is_stale()).count()`
```

## Returning borrows

*Planned: a function can't return a borrow in today's compiler.* A function that returns a borrow must say which parameter it borrows from, using `from`:

```aether
fn newest(history: &Vec<Reading, 64>) -> &Reading? {
    history.last()                       // one borrowed parameter: `from` is implied
}

fn newest_or(history: &Vec<Reading, 64>, fallback: &Reading) -> &Reading from history, fallback {
    history.last().unwrap_or(fallback)   // may borrow from either
}
```

When there is only one borrowed parameter, `from` can be omitted. If you write `from history` but the body might return `fallback`, the compiler rejects the function (`E0303`). The compiler uses `from` to check every call site without you writing lifetime parameters.

:::design No lifetime parameters
Rust expresses borrow relationships with lifetime parameters such as `'a`. They are powerful but are one of the hardest parts of the language to read. Aether deliberately supports a narrower set of patterns that covers most embedded code: borrows passed into functions, and borrows returned **from** a named parameter.
:::

## Borrows cannot be stored in structs

Struct fields cannot hold borrows (`E0190`). A struct either owns its data or refers to it by index or handle:

```aether
struct Cursor {
    pos: Size              // index into a buffer the caller owns
}

extend Cursor {
    fn next(&var self, buf: &[UInt8]) -> UInt8? { ... }
}
```

This removes a whole category of lifetime puzzles and fits how most embedded code is written: long-lived state is owned by a task, and short-lived views are passed into functions.

:::planned Borrowing structs
Structs that hold borrows, with a `from` relationship on the type, are designed for a later edition once the simpler model has been proven in practice.
:::

## Borrowing across tasks

Borrows never cross task boundaries. To share data between tasks you either move it through a [channel](../concurrency/channels.md) or, once it's built, place it in a [`shared`](../concurrency/shared-state.md) value with checked synchronisation.
