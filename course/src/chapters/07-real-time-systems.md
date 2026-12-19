# Real-time systems

::: objectives
- connect tasks with channels, and choose an overflow policy;
- write periodic and sporadic tasks, with `state`, `owns`, deadlines and priorities;
- follow preemption and deadline faults in the simulator's trace;
- read the schedule report, and work out a response time by hand;
- fix `E0603` (a deadline the schedule can't meet) and the channel errors.
:::

A real-time system is a set of tasks, each released by a clock or a message, each with a deadline. This chapter puts tasks together: how they share data, which runs first, and how the compiler checks that each finishes in time.

## Channels

A *channel* is a system item: a fixed-size queue between two tasks. One task sends on `ch.tx`; another receives on `ch.rx`. `drain()` takes everything waiting:

@run 07/channel.ae

`produce` runs first at time 0 (its shorter period gives it the higher priority), so `consume` finds one number. After that, `consume` finds three each time.

@fig channel A channel has one sender, one receiver, and a buffer of fixed size in static memory.

### When the channel is full

The declaration says what `send` does when the buffer is full:

- `overflow = drop_oldest`: the oldest item is dropped, and `send` returns `()`.
- `overflow = reject`: the new item is refused, and `send` returns `Err(Full(item))`.
- `overflow = block`: `send` waits for room. That's an unbounded wait, so a real-time task can't do it (chapter 6, `E0402`).

Here a producer sends ten items a second to two channels, and the consumer drains them once a second:

@run 07/overflow-policies.ae

`newest` kept the last four; `oldest` kept the first four and turned the rest away.

@fig overflow The same full buffer, under each policy.

On a `reject` channel, the result of `send` must be used:

@run 07/reject-unused.ae

`try_send` returns a `Result` on any channel, and never blocks. `try_recv()` takes one item, or `None`.

### Channel rules

Each endpoint belongs to one task. Two tasks can't both receive from one channel:

@run 07/two-receivers.ae

A channel carries one type:

@run 07/wrong-message.ae

## Sporadic tasks

A task can be released by a message instead of a clock: `task respond on alarms.rx min_interval 200 ms`. It runs when a message arrives, but no more often than once per `min_interval`. `take()` gives it the message:

@run 07/sporadic.ae

`watch` sends an alarm on its third, sixth and ninth activations, at 200, 500 and 800 ms, and `respond` handles each at once: each comes more than `min_interval` after the one before. Exercise 4 shows what happens when messages come faster. `take()` belongs to the task that the channel releases:

@run 07/take-outside.ae

## Task headers

A task's header, between its release and its body, can hold these clauses, in any order:

| Clause | Meaning |
| --- | --- |
| `deadline 5 ms` | finish within this time of release; default: the period (or `min_interval`) |
| `priority 3` | a constant `UInt8`; higher runs first |
| `state x: T = e` | kept between activations (chapter 1) |
| `owns x = board.adc1` | a peripheral the task owns (chapter 8) |
| `on fault restart` / `on fault ignore` | what a fault does (chapter 6) |

`@wcet(t)` before the task declares its worst-case execution time.

A task's `state` stays with the task. It can be borrowed, not moved away:

@run 07/owns-state-move.ae

A struct literal can't appear in a header, because its `{` would be read as the start of the body. Use an associated function, as `owns-state-move.ae` does with `Frame.empty()`:

@run 07/header-struct.ae

A deadline can't be longer than the period:

@run 07/deadline-past-period.ae

## Priorities and preemption

When several tasks are ready, the one with the highest priority runs. A higher number means a higher priority:

@run 07/priorities.ae

When a task of higher priority is released while another runs, it *preempts* it: the running task is suspended, the new one runs, and then the old one resumes. `aether sim --trace` shows it happening:

@run 07/preemption.ae

The simulator preempts a task at a loop iteration (or when it ends), so `fast`'s release at 4 ms waits 60 ns for `slow` to reach the next one. On the Shrike-Lite board, preemption is immediate (chapter 8).

@fig preemption `slow`'s activation, preempted twice by `fast`.

### Missing a deadline at run time

An activation still running at its deadline raises `TimingFault`:

@run 07/timing-fault.ae

The simulator times activations with its cost model, so this says the code is too slow for the deadline *on the modelled processor*. On a real board the times are the board's own.

## Schedule analysis

Running a program shows one schedule. The compiler can say something about every schedule, given each task's worst-case execution time, `@wcet`. For each task it works out the *worst-case response time*: the longest time from release to finish, counting its own execution, its blocking, and every preemption by tasks of higher priority. This is classical response-time analysis for fixed priorities.

@run 07/schedule.ae

The worst case for `slow` is when all three tasks are released together:

@fig gantt The worst case for `schedule.ae`: everything released at 0. `slow` finishes at 8 ms.

The analysis finds the same 8 ms without drawing anything. It starts with `slow`'s own execution, 4 ms, and asks how many times each higher-priority task can be released in that window, adding their execution each time, until the answer stops changing:

@fig rta The iteration for `slow`.

### When a deadline can't be met

Give `slow` a deadline of 6 ms, and `check` refuses the program, with the breakdown of the 8 ms:

@run 07/deadline-miss.ae

When the higher-priority tasks take more time than there is, the response time grows past the period. Then the note says "more than", and relaxing the deadline can't help:

@run 07/overload.ae

`a` alone uses 60 % of the processor and `b` 50 %; together they're over 100 %.

### Priorities left to the compiler

Tasks without `priority` get *deadline-monotonic* priorities: the shorter the deadline, the higher. Here `telemetry` has a short deadline for its period, but it's still the longest of the three:

@run 07/auto-priority.ae

### Tasks without @wcet

`check` analyses only tasks with `@wcet`. `aether report schedule` fills in the others by running the program in the simulator for 10 s and taking the longest activation it saw, marked `~`:

@run 07/estimate.ae

An estimate isn't a bound: another input could take longer, and the cost model isn't a real processor. Write `@wcet` for a figure you can defend, from measurement on the target with margin, or from analysis.

::: note What the analysis does and doesn't promise
The analysis is exact arithmetic over what you declared: periods, deadlines, priorities, `@wcet` and blocking bounds. If those are right for the hardware, so is the result. The compiler can't check a `@wcet` against real hardware; the schedule report lists every `@wcet` as an assumption for that reason. On Linux (chapter 9), the operating system can delay any task, so there the analysis is advice.
:::

::: planned Modes, shared state and interrupts
The guide's `mode`, `shared`, `interrupt`, `topic` and `senders = many` aren't in compiler 0.0.1 (`E0190`).
:::

## Common mistakes

::: mistake Two receivers on one channel
`E0601`. Give each receiving task its own channel, and send to both.
:::

::: mistake Ignoring the result of `send` on a `reject` channel
`E0206`. Handle `Err(Full(x))`, or discard it with `let _ =` if dropping is fine.
:::

::: mistake A struct literal in a task header
`E0101`, twice. Use an associated function such as `Frame.empty()`.
:::

::: mistake Relaxing a deadline when the system is overloaded
When `E0603` says "more than", the tasks above need less time; no deadline will do.
:::

## Summary

- Channels join one sender to one receiver, with a fixed buffer and an overflow policy.
- Tasks are periodic (`every`) or sporadic (`on ch.rx min_interval`); higher priority preempts lower.
- Response-time analysis adds execution, blocking and interference; `E0603` shows the sum.
- The simulator shows one run, with `--trace`; the analysis covers every run, given the `@wcet` values.

## Exercises

1. Three tasks: `a` (2 ms every 10 ms, priority 3), `b` (3 ms every 15 ms, priority 2), `c` (5 ms every 30 ms, priority 1). Work out each response time by hand, then check with `aether report schedule`.
2. Give `c` a deadline of 9 ms. What does `check` say?
3. Fix `two-receivers.ae` so that both tasks get every number.
4. Write a command handler released by a `reject` channel of four commands with `min_interval 50 ms`, fed by a task sending a command every 20 ms. What happens after a while?

## Solutions

**1.** `a` has nothing above it: 2 ms. `b`: 3 + ⌈3/10⌉·2 = 5, and 3 + ⌈5/10⌉·2 = 5: stable at 5 ms. `c`: start at 5; 5 + ⌈5/10⌉·2 + ⌈5/15⌉·3 = 10; 5 + ⌈10/10⌉·2 + ⌈10/15⌉·3 = 10: stable at 10 ms.

@run 07/ex1-rta.ae

**2.**

@run 07/ex2-rta-miss.ae

**3.** Two channels, and the producer sends to both:

@run 07/ex3-two-channels.ae

**4.** Commands arrive every 20 ms but are handled at most every 50 ms, so the queue fills, and from 140 ms the `reject` channel turns commands away:

@run 07/ex4-sporadic.ae
