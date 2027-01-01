# Memory budgets

Because stacks, task state, channels and pools all have compile-time sizes, the compiler can compute how much of each a program needs in the worst case. A **budget** is a limit you declare, which the compiler then checks the program against.

:::planned Partly built
In today's compiler, `@budget` goes on a `system` only, not on a task or function. Stack figures leave out the runtime's own frames, and heaps (native and browser programs) have a limit checked at run time instead of a budget. `@recursion` and `@extern` aren't built: any recursion is `E0503`. The diagnostics below show the design; `SPEC.md` 10.1 has the real ones.
:::

```aether
@budget(stack = 8 KiB, pool = 16 KiB, static = 24 KiB)
system Obc {
    ...
    @budget(stack = 2 KiB)
    task sample every 100 ms deadline 20 ms priority 3 { ... }
}
```

Budgets are placed on a `system`; on a `task` or a single function is planned:

| Budget | Covers |
| --- | --- |
| `stack` | Worst-case stack depth. On a system, the sum over all tasks (plus interrupt nesting, once interrupts are built) |
| `pool` | Total size of all pools, including per-slot bookkeeping |
| `static` | Task state and channel buffers (and statics, once they're built) |

## How stack depth is computed

The resource analyzer builds a call graph for each task and finds the deepest path through it. It uses the frame sizes LLVM actually emits, not estimates from the source, so the number reflects the optimised code.

This works only if the call graph is finite and known, which is why Aether requires:

- no recursion (bounding it with `@recursion(max = N)` is planned),
- no calls through untyped function pointers,
- no variable-length stack arrays.

Calls into C code aren't built; the design gives them a declared stack bound: `@extern(stack = 512 B)`.

## When a budget is exceeded

```aether fails
@budget(stack = 8 KiB, pool = 16 KiB)
system Obc {
    pool frames: Pool<TelemetryFrame, 64>    // was 32
    ...
}
```

```diag
error[E0502]: pool memory exceeds the system budget
  --> src/main.ae:3:5
   |
 1 | @budget(stack = 8 KiB, pool = 16 KiB)
   |                        -------------- budget declared here
 2 | system Obc {
 3 |     pool frames: Pool<TelemetryFrame, 64>
   |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ 64 × 260 B = 16.3 KiB
   |
note: pools in this system total 17.1 KiB (frames 16.3 KiB, cmds 0.8 KiB)
help: reduce the capacity of `frames` to 59 or fewer, or raise the budget
```

A stack overrun is designed to name the call path that causes it. Today the error is on the system's budget and points at the task with the largest stack:

```diag
error[E0501]: task `build_telemetry` may exceed its stack budget
  --> src/main.ae:21:5
   |
21 |     @budget(stack = 2 KiB)
   |     ---------------------- budget: 2048 B
   |
note: worst case 2304 B along this path:
        build_telemetry          96 B
        └ telemetry.encode      180 B
          └ ccsds.write_packet  412 B
            └ fmt.write_float  1616 B   ← largest frame
help: `fmt.write_float` formats into a 1.5 KiB local buffer;
      consider `fmt.write_fixed` (no float formatting, 64 B)
```

## The memory report

`aether report memory` lists each task's stack, the pools, the channels and the task state, with totals against the system's budget. See [Compiler reports](../targets/reports.md).

:::warning What budgets do not cover
Budgets cover memory the Aether program declares. They don't cover heaps, the frames and internal structures of the runtime underneath, or anything outside Aether. `aether report assumptions` lists what a program takes on trust.
:::
