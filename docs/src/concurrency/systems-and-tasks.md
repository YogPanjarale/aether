# Systems and tasks

An Aether program is a **system**: a single declaration that names every task, channel, pool, shared value and peripheral in the program. Nothing runs that the system does not declare. That gives the compiler a complete picture of the program, which is what lets it check memory, timing and communication together.

:::planned Partly available
`shared`, `interrupt`, `mode` and `supervise` aren't built; recovery is each task's `on fault restart` or `on fault ignore`. Async tasks run in native programs and web pages, not in `realtime` systems, and without `priority background`. A task's `on` takes only a channel, and every channel must name its `overflow` policy.
:::

```aether
@profile(realtime)
@budget(stack = 8 KiB, pool = 16 KiB)
system Obc {
    board = ObcRevB.take()

    channel readings: Channel<Reading, capacity = 16, overflow = drop_oldest>
    channel frames: Channel<Owned<TelemetryFrame>, capacity = 8>
    pool frame_pool: Pool<TelemetryFrame, 32>
    shared health: Shared<HealthState> = HealthState.default()

    task sample every 100 ms deadline 20 ms priority 3
        owns adc = board.adc1
    { ... }

    task build_telemetry every 1 s deadline 200 ms priority 2 { ... }

    async task downlink priority background
        owns uart = board.uart1
    { ... }

    interrupt uart_rx on board.uart1.rx priority 5 { ... }

    supervise { ... }
}
```

## What a system contains

| Item | Declares |
| --- | --- |
| `board = ...` | The hardware the system owns. See [Boards](../hardware/boards.md) |
| `channel` | A typed, bounded message queue. See [Channels](channels.md) |
| `pool` | A fixed set of slots for one type. See [Where values live](../memory/where-values-live.md) |
| `shared` | Data several tasks may access under checked locking. See [Shared state](shared-state.md) |
| `task` | A periodic or sporadic real-time task. See [Real-time tasks](real-time-tasks.md) |
| `async task` | A task that runs on the async executor. See [Async tasks](async-tasks.md) |
| `interrupt` | A handler bound to a hardware interrupt |
| `mode` | A named set of active tasks. See [Faults, supervision and modes](faults-and-supervision.md) |
| `supervise` | Fault-recovery policy |

## Task headers

A task header says when the task runs and what it owns:

```aether
task build_telemetry every 1 s deadline 200 ms priority 2
    owns crc = board.crc_unit
    state seq: UInt16 = 0
    on fault restart
{
    ...
}
```

| Clause | Meaning |
| --- | --- |
| `every P` | Released periodically with period `P` |
| `on event` | Released by an event, such as a message arriving (sporadic task) |
| `deadline D` | Must finish within `D` of each release. Defaults to the period |
| `priority N` | Higher numbers run first. Async tasks use `priority background` |
| `owns x = ...` | Moves a resource into the task, once, when the system starts |
| `state x: T = ...` | Task-local state kept between activations |
| `on fault ...` | The task's own fault policy; see [supervision](faults-and-supervision.md) |

The body runs once per activation and returns. The system's scheduler takes care of the repetition.

## Tasks reach system items by name

Inside a task body, the system's channels, pools and shared values are in scope:

```aether
task sample every 100 ms deadline 20 ms priority 3
    owns adc = board.adc1
{
    let r = sensors.read(&var adc).or_raise(SensorFault.ReadFailed)
    readings.tx.send(r)
}
```

The compiler records which task uses which item. That record drives most of the concurrency checks: a channel endpoint must be used by exactly one task, a pool's users must declare `alloc`, and every task touching a `shared` value contributes to its locking analysis.

## Sporadic tasks

A task can be released by an event instead of a clock. It still needs a minimum inter-arrival time so it can be analysed:

```aether
task handle_command on commands.rx min_interval 50 ms deadline 20 ms priority 4 {
    let cmd = commands.rx.take()      // guaranteed present on release
    dispatch(cmd)
}
```

If commands arrive faster than `min_interval`, the extra releases are delayed, and the delay is counted against the channel's capacity.

## Interrupts

```aether
interrupt uart_rx on board.uart1.rx priority 5 {
    let byte = board.uart1.DR.read()
    rx_bytes.tx.try_send(byte).or_count(stats.rx_overruns)
}
```

Interrupt handlers may not block, await or allocate (see [Effects](../memory/effects.md)). Their worst-case execution time and minimum inter-arrival time count as interference for every lower-priority task in the schedule analysis.

## One system per executable

An executable contains exactly one `system`. Libraries never declare systems; they provide functions, types and drivers that a system wires together. This keeps all resource decisions in one file a reviewer can read.
