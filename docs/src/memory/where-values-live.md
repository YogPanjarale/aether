# Where values live

Aether has no garbage collector and no global heap that code can use without saying so. In a real-time program, every value lives in one of the four places below. Native and browser programs can also declare heaps, each with a name and a size limit, and `uses alloc(main)` in a signature says which one a function allocates from (`SPEC.md` E.2 and E.3).

:::planned Partly built
Today's compiler has the stack, task state, pools, and heaps in native and browser programs. `static` items, `Atomic` and scratch arenas aren't built; use `const` for tables. A pool can be used only in its system's task bodies, not yet inside a function.
:::

| Storage | Declared with | Lifetime | Size known |
| --- | --- | --- | --- |
| Stack | Local `let` and `var` | Until the end of the scope | At compile time, per function |
| Static | `static` at module level | The whole program | At compile time |
| Task state | `state` in a task header | The whole program, owned by one task | At compile time |
| Pool | `pool` declarations | From `take` until the slot is dropped | Capacity at compile time |

Because each of these has a compile-time size, the compiler can add them up. That is what makes [memory budgets](budgets.md) possible. A heap has a limit, checked as the program runs, but no worst case worked out by the compiler.

## Stack

Locals live on the stack of the task that runs the code. The [resource analyzer](budgets.md) computes the worst-case stack depth of every task by walking its call graph, which is why recursion is rejected (`E0503`; bounded recursion is planned) and why there are no variable-length arrays on the stack.

## Static storage

*Planned: `static` is `E0190` in today's compiler.*

```aether
static CRC_TABLE: [UInt16; 256] = crc.make_table(0x1021)   // computed at compile time, in flash
static BOOT_COUNT: Atomic<UInt32> = Atomic.new(0)          // mutable, but only through atomics
```

Static values are immutable unless their type provides safe interior mutability, such as `Atomic<T>` or a [`shared`](../concurrency/shared-state.md) value. There is no `static var` holding a plain struct, because two tasks could write it at once.

## Task state

```aether
task build_telemetry every 1 s deadline 200 ms priority 2
    state seq: UInt16 = 0
    state history: Ring<Reading, 16> = Ring.new()
{
    seq += 1
    ...
}
```

`state` variables persist between activations of one task. Only that task can see them, so no synchronisation is needed. Task state is reserved statically, so it counts toward the system's static memory, not its stack.

## Pools

A pool is a fixed number of slots of one type, reserved statically:

```aether
pool frames: Pool<TelemetryFrame, 32>
```

Taking a slot returns an `Owned<T>`, a handle that owns the slot and returns it to the pool when dropped:

```aether
fn build(r: &Reading) -> Option<Owned<TelemetryFrame>> uses alloc(frames) {
    var f = frames.take(TelemetryFrame.empty())?   // None when all 32 slots are in use
    f.encode(r)
    Some(f)
}
```

`Owned<T>` values can be moved through channels without copying the payload, which makes pools the natural way to pass large buffers between tasks.

:::design Why pools instead of a heap
A general-purpose heap can fragment, takes unpredictable time and fails in ways that depend on the history of the program. A pool of fixed-size slots has none of those problems: taking and returning a slot is constant time, and the worst case is simply "all slots are in use", which the code must handle because `take` returns an `Option`. Zig's explicit allocators inspired the idea of naming the allocator; Aether's design goes further and makes the pool part of the function's type.
:::

## Scratch arenas

*Planned: there is no `Arena` type in today's compiler.*

Some work needs temporary memory of varying size, such as formatting a report. A scratch arena is a fixed-size region that is reset at the end of each task activation:

```aether
task format_report every 10 s deadline 1 s priority 1
    state scratch: Arena<4 KiB> = Arena.new()
{
    let text = scratch.format("mode={op_mode} batt={battery}")?   // uses alloc(scratch)
    downlink.send_text(text)
}   // scratch is reset here
```

Nothing allocated from an arena may outlive the activation, and the compiler enforces it with the same rules as borrows.

## What the embedded profiles do not have

- No `malloc`, `new` or global allocator.
- No growable `Vec` without a capacity.
- No reference counting. (`Rc`-style sharing has no fixed bound on how long memory stays alive.)
- No variable-length stack arrays.

The `native` and `wasm-browser` profiles add declared heaps, growable collections (`List`, `Text`, `HashMap`) and `Box`, for programs such as databases and games whose data sizes are not known in advance. `Arc` is planned. Allocating from a heap is still an effect, which public functions must declare. See [Allocators and growable data](../performance/allocators.md).
