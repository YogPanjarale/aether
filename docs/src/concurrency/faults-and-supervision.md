# Faults, supervision and modes

Things go wrong in orbit: a sensor stops answering, a bit flips, a deadline is missed. Aether's approach comes from Erlang: let the failing part fail cleanly and let a supervisor decide how to recover. Aether makes that model static: the compiler knows every declared fault a task can raise, and each must have a recovery policy.

:::planned Partly available
Declaring faults, `raise`, `or_raise`, and `on fault restart` or `on fault ignore` on each task are built. `supervise`, restart limits, `escalate`, `enter`, `reset` and modes aren't. `restart` resets a task's `state`, not its peripherals, and a program can read only the number of faults recorded, `fault_log.count()`.
:::

## Declaring faults

Faults are enums marked with `@fault`:

```aether
@fault
enum SensorFault {
    ReadFailed
    Stuck(Duration)
    Implausible(Celsius)
}
```

A task raises a fault with `raise`, or with `or_raise` on a `Result`:

```aether
task sample every 100 ms deadline 20 ms priority 3
    owns adc = board.adc1
{
    let r = sensors.read(&var adc).or_raise(SensorFault.ReadFailed)
    if r.temp > 120.0 degC { raise SensorFault.Implausible(r.temp) }
    readings.tx.send(r)
}
```

`raise` ends the current activation immediately. Resources owned by the activation are dropped in order, so pool slots return and critical sections exit. The task's `owns` resources and `state` stay with the task.

The runtime raises a few faults on its own: `TimingFault` for a missed deadline, `ContractFault` for an index out of bounds, `ArithmeticFault` for integer overflow or division by zero, and `MemoryFault.Exhausted` for a full heap. `on fault` handles these too, but the compiler doesn't require it: in a task without a handler, one of them stops the program. A `StackFault` for a stack guard is planned.

## Supervision

Each task either handles its own faults or passes them to the system's supervisor:

```aether
task sample every 100 ms deadline 20 ms priority 3
    owns adc = board.adc1
    on fault restart            // reinitialise state, run again next period
{ ... }
```

The `supervise` block states system-level policy:

```aether
supervise {
    sample => restart(limit: 3, window: 10 s)
    build_telemetry => restart(limit: 1, window: 5 s)
    health_check => escalate
    otherwise => enter safe
}
```

| Policy | Effect |
| --- | --- |
| `ignore` | Skip this activation and continue next period |
| `restart(limit, window)` | Reset the task's `state` and owned peripherals to their initial configuration; give up after `limit` restarts within `window` |
| `escalate` | Pass the fault to the supervisor's `otherwise` arm |
| `enter m` | Switch the system to mode `m` |
| `reset` | Reset the processor, after flushing the fault log |

When a `restart` limit is exhausted, the fault escalates.

## Every declared fault must be handled

The compiler collects every declared fault each task can raise, through its own code and everything it calls, and checks that the policies cover all of them:

```diag
error[E0901]: fault `LinkFault.Bind` raised by `ground_link` has no handler
  --> src/main.ae:58:5
   |
58 |     async task ground_link priority background
   |                ^^^^^^^^^^^ may raise LinkFault.Bind (src/link.ae:22)
   |
note: `ground_link` has no `on fault` clause and `supervise` has no arm for it
      and no `otherwise`
help: add `ground_link => restart(limit: 5, window: 60 s)` to `supervise`
```

## Modes

Spacecraft are usually designed around operating modes: nominal, safe, eclipse, downlink. An Aether system can declare modes as named sets of active tasks:

```aether
mode nominal = { sample, health_check, build_telemetry, downlink, ground_link }
mode safe = { sample, health_check, downlink }
initial nominal
```

`enter safe` stops the tasks that are not in `safe`, at the end of their current activation, and leaves the rest running. Because modes are declared, the compiler runs the schedule analysis **for each mode** and for each transition, so you know the safe mode is schedulable before you need it.

Modes can be entered from supervision, from a task (`system.enter(Mode.safe)`, which requires the `mode` effect) or from a telecommand.

## The fault log

Every fault is recorded in a fixed-size fault log with the task, the fault value, the time and the action taken. The log survives task restarts and, if the board provides retained memory, processor resets. It is how a ground team finds out what happened.

:::design Erlang without a virtual machine
Erlang's "let it crash" philosophy relies on processes that are cheap to restart and isolated from each other. Aether gets the isolation from ownership (a task's resources belong only to it) and the cheap restart from static allocation (resetting a task means re-running its initialisers). The supervision tree is compiled into a static table; there is no runtime process registry.
:::
