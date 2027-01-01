# What Aether checks, and what it can't

A compiler that checks a lot invites people to trust it more than they should. This page lists what the Aether compiler checks today, what happens at run time when a check can only be made there, and where the checks stop. The section numbers refer to `SPEC.md` in the repository, which is the exact description of the compiler; this guide describes more than is built.

## Checked when you compile

**Physical units** (SPEC 5.3). Quantities carry a dimension, so adding a `Volt` to an `Ampere`, or two `Celsius` temperatures, is an error (`E0203`). This catches mixed-up quantities, not wrong numbers: a voltage read from the wrong pin is still a voltage. See [Physical units](units.md).

**Conversions that could lose a value** (SPEC 5.1). `as` only widens: an integer into a wider integer, or into a float that holds every value exactly. `x as Int16` from a `Float64` is `E0205`. To go from a float to an integer you write `x.round()`, `x.floor()` or `x.ceil()`, and then `T.try_from(...)`, which gives a `Result`, or `T.clamp(...)`.

Those float functions **saturate**: a value too large for the result gives the largest integer, with no fault. That keeps the program running, and it can also hide a bad value:

```aether
let big: Float64 = 1.0e12
let r = big.round()
log.info("{r}")
```

```text
[17.998 us] info t: 2147483647
```

If an out-of-range value means something has gone wrong, use `try_from` and handle the error.

**Range types** (SPEC 5.4). A `UInt8 range 0..=100` accepts a value only if the compiler can show it is in range; otherwise it's `E0802`. The analysis isn't flow-sensitive: `if x < 10` doesn't narrow `x`.

**Effects and real-time rules** (SPEC 8.1, 8.2). The compiler works out whether a function touches hardware, blocks, allocates from a pool or raises a fault. A real-time task that could block without a bound, or loop without a bound, is rejected (`E0402`, `E0504`). See [Effects](../memory/effects.md).

**Peripheral ownership** (SPEC 9.3). Two tasks owning the same pin or ADC is `E0702`.

**Memory budgets** (SPEC 10.1). Channel buffers, task state and pools are added up against `@budget`, and stack use is worked out from the frame sizes LLVM reports. Recursion is rejected (`E0503`), so the stack has a bound. The stack figures leave out the runtime's own frames, and the board has no guard below its stack yet (SPEC B.2). See [Memory budgets](../memory/budgets.md).

**The schedule** (SPEC 10.2). Response-time analysis reports a task set that can miss its deadlines (`E0603`). It is only as good as its inputs: the execution times come from `@wcet`, which you write, or from an estimate, which `aether report schedule` marks as one. If only some of a system's tasks have `@wcet`, `aether check` warns that the rest wasn't analysed (`W0606`); if none has, it says nothing. The simulator and `aether report schedule` say when a task ran for longer than its `@wcet` by the simulator's cost model. Silence there doesn't prove the figure on a real processor.

## Checked while the program runs

**Integer overflow** (SPEC 5.2, 8.3). Arithmetic on integers is checked, and overflow or division by zero raises `ArithmeticFault`. The compiler leaves a check out only where it can show it can't fail, such as a loop counter that can't pass the number of iterations.

**Bounds** (SPEC 5.5). An index the compiler can't prove in bounds gets a check, and a failure raises `ContractFault`:

```text
[120 ns] info read: sample 3 is 40
[10 ms] fault read: ContractFault, ignored
```

A task's `on fault restart` or `on fault ignore` decides what happens next, and the fault is recorded in the fault log. The compiler makes you handle faults you declare (`E0901`), but not these runtime faults: a task without a handler stops the program when one happens. See [Faults, supervision and modes](../concurrency/faults-and-supervision.md).

**Deadlines** (SPEC 11.1, B.2, E.10). An activation still running at its deadline raises `TimingFault`. A missed deadline is **detected, not prevented**: the fault comes after the deadline has passed. How well this works depends on where the program runs:

- **The simulator** uses a cost model, not a measurement of any processor. Its times are useful for comparing designs, not as a promise about hardware.
- **The RP2040 board** preempts on the chip's timer, and `report schedule` can use times measured on the board.
- **Linux and Windows** run released tasks one at a time, to completion, with no preemption, and the operating system can delay any of them, so the schedule analysis there is advisory. Windows sometimes misses 1 ms deadlines (`WINDOWS.md`).

The check costs something. In a task with a deadline, each loop iteration calls into the runtime to check the time. In hot loops that adds up; a native task without a deadline pays only a cheap test (SPEC E.10).

## Where the checks stop

- **Timing depends on the chip.** The compiler doesn't know how long your code takes on a particular processor, its caches, or its interrupts. There is no worst-case execution time analysis; `@wcet` is an input you supply.
- **Borrows are lexical** (SPEC 9.2). A borrow bound with `let` lasts until the end of its block, not its last use, so some correct programs are rejected. The fix is an inner block. Returning borrows and keeping them in structs aren't in the language yet.
- **No `unsafe` yet.** `unsafe` is a reserved word (SPEC 2.2) but not part of the language, so there is no escape hatch, and no raw pointers. Code outside Aether isn't checked either: the runtime underneath is written in Rust, and a web page's `extern "js"` functions are JavaScript (SPEC D.5).
- **Contracts** (`requires`, `ensures`, `invariant`) are designed in this guide but not in the compiler (SPEC 13).
- **Logic errors.** A program that correctly computes the wrong thing passes every check.

The checks narrow the kinds of mistake that reach a running system; they don't remove the need for review, testing and testing on the real hardware. [Accidents](accidents.md) looks at four real software accidents and what these checks would and wouldn't have caught.
