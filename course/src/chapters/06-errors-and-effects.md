# Errors and effects

::: objectives
- define fault types, raise faults, and choose a task's fault policy;
- turn results and options into faults with `or_raise`, and read the fault log;
- decide when a problem is a `Result` and when it is a fault;
- read and write `uses` clauses: `hw`, `block(t)`, `block`, `alloc(h)` and `raise(F)`;
- see how effects reach the schedule analysis, and what `report assumptions` lists.
:::

Chapter 4 showed `Result` and `?`, for problems a caller is expected to handle. This chapter adds the other kind: *faults*, for when the current activation can't usefully carry on. Then it covers *effects*, the compiler's record of what each function does besides computing a value.

## Faults

A fault type is an enum marked `@fault`. `raise` ends the current activation, and the task's `on fault` clause says what happens next:

@run 06/raise.ae

The first activation takes the battery from 3.6 V to 3.4 V and logs it. Each activation after that goes below 3.3 V and raises. `on fault ignore` keeps the task's state, so the battery keeps falling, and the fault comes back every time.

@fig fault-flow What happens when an activation faults.

A task that can raise a fault, through its body or any function it calls, must say what to do about it:

@run 06/no-handler.ae

Only `@fault` values can be raised:

@run 06/raise-not-fault.ae

### restart or ignore

`on fault restart` puts the task's `state` back to its initial values; `on fault ignore` keeps it. The two tasks below are the same apart from that clause:

@run 06/restart-ignore.ae

Both fault at 200 ms, when `n` reaches 3. Afterwards `keeps` carries on from 4, and `resets` starts again from 1.

`restart` resets the task's `state` only. The guide describes it re-initialising owned peripherals too; Aether doesn't yet.

### Runtime faults

The runtime raises faults of its own, and a task's `on fault` clause handles them the same way: `ArithmeticFault` (overflow, division by zero), `ContractFault` (a failed index or slice check), `TimingFault` (an activation still running at its deadline, chapter 7) and, in native programs and web pages, `MemoryFault.Exhausted`. Chapter 2 showed the first two. A task with no `on fault` clause stops the program when one happens, with exit code 1.

### The fault log

Every fault is recorded, whatever the policy. `fault_log.count()` reads how many there have been:

@run 06/fault-log.ae

### or_raise

`.or_raise(F.X)` on a `Result` or an option gives the value, or raises the fault:

@run 06/or-raise.ae

### Results or faults?

@fig result-or-fault Results and faults are for different kinds of problem.

Use a `Result` when the caller can do something sensible with the error: retry, use a default, report it upward. Use a fault when nothing in the activation can, and the right thing is to stop this activation and let the task's policy and the fault log take over. A bad byte in a packet is a `Result`; a battery below its safe voltage is a fault.

::: planned Supervision
The guide describes `supervise` blocks, modes and `shared` state for recovery across tasks. None of these are in compiler 0.0.1: each task has its own `on fault restart` or `on fault ignore`, and a fault with no handler stops the program.
:::

## Effects

An *effect* is something a function does besides compute its result. The compiler tracks five:

| Effect | Meaning | Comes from |
| --- | --- | --- |
| `hw` | uses hardware | peripheral methods, such as `adc.read` |
| `block(t)` | may wait, for at most `t` | calls declaring it: `adc.read` is `block(50 us)` |
| `block` | may wait without a bound | `send` on a `block` channel |
| `alloc(h)` | allocates from heap `h` | growing a `List`, `Text` or `HashMap` (chapter 5) |
| `raise(F)` | may raise fault type `F` | `raise`, `or_raise`, calls |

A private function's effects are worked out from its body. A public function, one other modules can call, must declare them with `uses`, so its signature tells callers what they're getting:

@run 06/effects.ae

The error gives the inferred clause, and the help gives the whole signature with it. With the clause added, the program passes:

@run 06/effects-declared.ae

Bounded blocking adds up. Two reads of 50 µs are `block(100 us)`, and a loop with a known bound multiplies: eight reads are `block(400 us)`. Declaring less than the body can do is an error:

@run 06/block-loop.ae

@fig effects-flow Effects flow up through calls; a public function's declaration is checked against what its body does.

`raise(F)` is an effect like the others:

@run 06/raise-effect.ae

Declaring more than the body does is allowed. The names are fixed:

@run 06/unknown-effect.ae

### Effects and real-time tasks

A real-time task has a deadline, so it may not wait without a bound. A `send` on a channel declared with `overflow = block` waits while the channel is full, for as long as it takes:

@run 06/blocking-task.ae

Bounded blocking is allowed, and counted. The schedule report shows each task's blocking beside its execution time, and adds both into its response time:

@run 06/blocking-report.ae

`sample` declares 300 µs of execution time with `@wcet`, and blocks for up to 100 µs in its two ADC reads, so its worst-case response is 400 µs. Chapter 7 explains the analysis.

## Assumptions

Some facts the compiler can't check, and has to take on trust. `aether report assumptions` lists every one, with where it is. For most programs there is nothing to list:

@run 06/assumptions-none.ae

A native program writing a journal is a good example of one that has assumptions. A file write is `Pending` until it's synced; only a sync gives a `Durable` write, and a function that needs one won't take anything less:

@run 06/not-durable.ae

To count a write as durable without syncing, you have to say so, with `fs.Durable.by_policy`, and the report lists the place:

@run 06/assumptions.ae

Chapter 9 covers files. The `@wcet` values a schedule rests on are assumptions of another kind; the schedule report lists those itself (chapter 7), and `report assumptions` doesn't repeat them.

## Common mistakes

::: mistake A fault with no handler
`E0901`. Add `on fault restart` or `on fault ignore` to the task that can raise it.
:::

::: mistake A public function without `uses`
`E0401` gives the clause to add. Copy it into the signature.
:::

::: mistake A blocking `send` in a real-time task
`E0402`. Use `try_send`, or a channel with `overflow = reject` or `drop_oldest`.
:::

## Summary

- Faults end an activation; `on fault restart` resets state, `on fault ignore` keeps it, and every fault goes in the fault log.
- `or_raise` turns an `Err` or `None` into a fault. Use results for what callers handle, faults for what they can't.
- Effects record hardware use, blocking, allocation and faults. Public functions declare them; bounded blocking adds up and reaches the schedule analysis.
- `report assumptions` lists what the program takes on trust.

## Exercises

1. Write a public function that reads ADC channels 0, 1 and 2 in a loop and returns their sum. What `uses` clause does it need? What happens if you declare `block(100 us)`?
2. Write a task that warms a temperature by 10 K every 100 ms from 50 °C and raises `ThermalFault.Overheat` above 75 °C, and a second task that logs the fault count every 500 ms.
3. Use `or_raise` to turn "no element over the limit" into a fault, in a task whose limit rises by 10 each time, with `on fault restart`.

## Solutions

**1.** A first try loops `for ch in 0..3`. That fails, but not because of effects: `adc.read` takes a channel number of type `UInt8 range 0..19`, and a `for` variable doesn't keep its range (chapter 3):

@run 06/ex1-three-wrong.ae

An array of the range type keeps it. Three reads of 50 µs make `block(150 us)`:

@run 06/ex1-three.ae

Declaring `block(100 us)` is too little:

@run 06/ex1-three-less.ae

**2.**

@run 06/ex2-overheat.ae

**3.** The third activation looks for a value over 30, finds none, and faults; `restart` puts the limit back to 10:

@run 06/ex3-or-raise.ae
