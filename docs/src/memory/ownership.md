# Ownership and moves

Every value in Aether has exactly one owner: a variable, a field, a task, a channel slot or a pool slot. When the owner goes away, the value is dropped. When a value is assigned or passed to a function, ownership **moves**, and the old name can no longer be used.

:::planned Partly built
Moves, `@derive(Copy)`, drops and `owns` work as described in version 0.0.1. `Drop` and `Clone` for your own types, lock guards and DMA buffers aren't built, and a channel's ends can be used only in task bodies, so there is no `Sender` type to pass to a function.
:::

```aether
let frame = Frame.empty()
downlink.send(frame)        // ownership moves into the channel
```

This is the model Rust made popular, and Aether adopts it nearly unchanged. What Aether adds is that the same rules apply to **hardware and communication resources**: a peripheral, a channel endpoint and a pool slot are owned values too.

## Use after move

```aether fails
fn report(tx: &var Sender<Reading>, r: Reading) {
    tx.send(r)
    log.debug("sent {r.temp}")
}
```

```diag
error[E0301]: use of moved value `r`
  --> src/report.ae:3:22
   |
 2 |     tx.send(r)
   |             - value moved into the channel here
 3 |     log.debug("sent {r.temp}")
   |                      ^^^^^^ value used after move
   |
help: `Reading` is not `Copy`; read the field before sending:
      `let t = r.temp` before `tx.send(r)`
```

## `Copy` types

Small plain values are copied instead of moved: integers, floats, `Bool`, `Char`, quantities such as `Volt`, and any struct or enum that derives `Copy` and contains only `Copy` fields.

```aether
@derive(Copy)
struct Reading {
    temp: Celsius
    battery: Volt
    taken_at: Instant
}
```

With `Copy`, the example above compiles: `tx.send(r)` sends a copy and `r` remains usable. A type that owns a resource, such as a pool slot, a peripheral or a channel endpoint, can never be `Copy`.

## Drop

When an owner goes out of scope, its value is dropped in reverse order of declaration. Types that hold resources release them in `Drop`:

```aether
impl Drop for Owned<T> {
    fn drop(&var self) { self.pool.release(self.slot) }
}
```

This is how a pool slot returns to its pool, how a lock guard releases its lock and how a DMA buffer is handed back. You rarely implement `Drop` yourself; the standard library types do it.

:::design RAII without hidden cost
Drop runs at a statically known point: the end of the owning scope. It never runs on a different thread, never runs later and never allocates, so it is safe in real-time code. This is the C++ RAII idea with the ordering made explicit and checked.
:::

## Moving into tasks

Tasks take ownership of the resources they use with `owns`. After that, nothing else in the system can touch them:

```aether
task sample every 100 ms deadline 20 ms priority 3
    owns adc = board.adc1
{
    ...
}
```

Moving the same peripheral into two tasks is the same error as using a value after moving it, with a hardware-specific message (`E0702`). See [Boards and peripheral ownership](../hardware/boards.md).

## Explicit copies

Types that are expensive to duplicate do not derive `Copy`, but may implement `Clone`. A clone is always written out, so copying a 256-byte frame is visible in code review:

```aether
let backup = frame.clone()
```
