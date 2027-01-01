# Real-time tasks

A real-time task is released on a schedule and must finish before its deadline. Aether's job is to make the timing assumptions of each task explicit and to check whether the whole set of tasks can meet its deadlines.

:::planned Partly available
Periods, deadlines, priorities, `@wcet(time)` and the schedule analysis are built. `@wcet(from = ...)`, `fail_on_assumptions`, and the modes, interrupts, async tasks and shared-data blocking in the examples aren't. `aether check` leaves a task without `@wcet` out of the analysis, and warns (`W0606`) if other tasks of the system have one; only `aether report schedule` estimates it.
:::

## Periods, deadlines and priorities

```aether
@wcet(2 ms)
task sample every 100 ms deadline 20 ms priority 3 { ... }

@wcet(15 ms)
task build_telemetry every 1 s deadline 200 ms priority 2 { ... }
```

- **Period**: how often the task is released.
- **Deadline**: how long after release it must finish.
- **Priority**: which task runs when several are ready. The `realtime` profile uses fixed-priority preemptive scheduling.
- **WCET**: the task's worst-case execution time on the target.

## Execution time is an input, not a guess

The compiler can bound how many operations a task performs, because loops are bounded and the call graph is known. It cannot know how long those operations take on your processor, with your caches, flash wait states and bus contention. So Aether treats WCET as a declared assumption:

```aether
@wcet(2 ms)                                  // declared by you
@wcet(from = "measurements/sample.json")     // imported from a measurement or WCET tool
```

Tasks without `@wcet` use an estimate from the simulator and are flagged in every report. With `fail_on_assumptions = true`, a missing `@wcet` is an error.

## Schedulability analysis

With periods, deadlines, priorities and WCETs known, the compiler runs **response-time analysis**, a standard technique for fixed-priority systems. For each task it computes the worst-case response time: the task's own execution, plus interference from higher-priority tasks and interrupts, plus the longest time it can be blocked by a lower-priority task holding a shared resource.

```sh
$ aether report schedule
Schedule report · system Obc · profile realtime · mode nominal

  task              prio  period   deadline  wcet     blocking  response  slack
  uart_rx (irq)     5     ≥ 87 us  87 us     4 us     0         4 us      83 us
  sample            3     100 ms   20 ms     2 ms     0.3 ms    2.4 ms    17.6 ms
  build_telemetry   2     1 s      200 ms    15 ms    0.3 ms    18.1 ms   181.9 ms
  downlink (async)  bg    -        -         -        -         -         -

  utilisation 8.1 % · all deadlines met

  assumptions (3):
    sample           @wcet(2 ms)     declared in src/main.ae:14
    build_telemetry  @wcet(15 ms)    declared in src/main.ae:22
    uart_rx          min interval 87 us, from 115200 baud on uart1
```

The numbers above are illustrative. The structure is the point: every result is traceable to an assumption you can check.

## When the task set does not fit

```diag
error[E0603]: task `sample` can miss its deadline in mode `nominal`
  --> src/main.ae:15:5
   |
15 |     task sample every 100 ms deadline 3 ms priority 3
   |                              ^^^^^^^^^^^^^ deadline 3 ms
   |
note: worst-case response time is 3.5 ms:
        own execution         2.0 ms   (@wcet, src/main.ae:14)
        interference uart_rx  0.2 ms   (higher priority, 40 releases)
        blocking on `health`  1.3 ms   (held by build_telemetry, src/telemetry.ae:41)
help: the largest term is blocking on `health`; shorten the critical section
      in build_telemetry, or relax the deadline to 4 ms
```

## Choosing priorities

If you omit `priority`, the compiler assigns **deadline-monotonic** priorities: shorter deadline, higher priority. This is optimal for independent tasks with deadlines no longer than their periods, and it is a good default. Explicit priorities are for when you know better, for example to favour a safety-critical task.

## Overruns at runtime

Analysis is only as good as its assumptions. The runtime checks each activation against its deadline. Only the simulator also compares it with its `@wcet`, and prints a warning the first time a task runs for longer. One still running at its deadline gets a `TimingFault`, which the task's [fault policy](faults-and-supervision.md) handles like any other fault. That detects a missed deadline; it doesn't prevent one. See [what is checked while the program runs](../correctness/limits.md#checked-while-the-program-runs).

:::design Borrowed from Ada and RTIC
The Ravenscar profile of Ada showed that a restricted, analysable tasking model is practical for flight software. Rust's RTIC framework showed that priority-ceiling resource sharing can be checked at compile time. Aether combines both ideas in the language itself and adds the report that connects each result to its assumptions.
:::
