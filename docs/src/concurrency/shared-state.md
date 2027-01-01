# Shared state

Message passing should be your first choice, but some data is naturally shared: a health summary every task updates, or a configuration table several tasks read. Aether allows shared state only through types that make concurrent access safe, and it checks how long each task holds them.

:::planned Not built yet
Nothing on this page is built: not `shared`, atomics or `Versioned<T>`. Today, tasks pass values through [channels](channels.md).
:::

## `shared` values

```aether
system Obc {
    shared health: Shared<HealthState> = HealthState.default()

    task sample every 100 ms deadline 20 ms priority 3 {
        let r = ...
        health.with(|h| h.last_battery = r.battery)
    }

    task build_telemetry every 1 s deadline 200 ms priority 2 {
        let snapshot = health.with(|h| *h)       // copy out
        ...
    }
}
```

`with` runs a closure while holding exclusive access. The closure is the **critical section**, and it is the only place the data can be touched. You cannot leak a reference out of it.

## Priority ceilings, computed for you

Aether uses the **immediate priority ceiling protocol**. When a task enters `health.with`, its priority is raised to the highest priority of any task that uses `health`. While it holds the value, no other user can preempt it, so there is no waiting and no deadlock.

The compiler knows every task that uses each `shared` value, so it computes the ceiling itself. You never write a priority for a lock. It also measures each critical section's worst case and adds it as **blocking time** to the response time of every higher-priority task. See the `blocking` column in the [schedule report](real-time-tasks.md).

## Keep critical sections short

Critical sections must be bounded: no `block`, no `await`, no unbounded loops. The compiler rejects anything else:

```aether fails
health.with(|h| {
    h.log_all(&var uart)      // uses io, block
})
```

```diag
error[E0606]: critical section on `health` may block
  --> src/telemetry.ae:41:21
   |
41 |     health.with(|h| {
   |                 ^^^ critical section starts here
42 |         h.log_all(&var uart)
   |         -------------------- `log_all` uses `block`
   |
note: blocking while holding `health` would delay sample (priority 3) by an unbounded time
help: copy the data out first: `let h = health.with(|h| *h)`, then log outside
```

## Atomics

For single counters and flags, atomics avoid critical sections altogether:

```aether
static BOOT_COUNT: Atomic<UInt32> = Atomic.new(0)

BOOT_COUNT.fetch_add(1)
let n = BOOT_COUNT.load()
```

Atomic operations use the target's native instructions where available and are lowered to a short critical section otherwise. The memory report tells you which.

## Read-mostly data

Configuration that is written rarely and read often can use `Versioned<T>`, a double-buffered value. Writers prepare a new copy and publish it in one step, and readers never wait:

```aether
shared config: Versioned<Config> = Config.default()

config.update(|c| c.downlink_rate = 2 Hz)      // writer
let rate = config.read().downlink_rate          // reader, never blocks
```

`Versioned<T>` costs twice the memory of `T`, which the memory report shows.
