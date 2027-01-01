# Accidents

Software has been part of the cause of real accidents. This page looks at four well-documented ones. For each there's a short summary with a link to a primary source, and what Aether does about that kind of mistake, with a program and the compiler's real output.

Aether would not by itself have prevented any of these accidents. Each had causes beyond one line of code: requirements, reuse of old software in a new setting, testing, and how people worked together. What a language can do is make some mistakes harder to write, or make them fail loudly instead of quietly. [What Aether checks, and what it can't](limits.md) explains the checks used here.

## Ariane 5 flight 501 (1996)

On 4 June 1996, the first Ariane 5 veered off course about 37 seconds after lift-off and broke up. The inquiry board found that both inertial reference systems had stopped, one after the other, for the same reason: a conversion "from 64-bit floating point to 16-bit signed integer value" of a variable called BH, the horizontal bias, overflowed and raised an exception that wasn't handled. The software came from Ariane 4, whose trajectory never produced such large values; the function involved served no purpose after lift-off; and four of seven similar conversions were protected, while BH's was not. ([Inquiry Board report](https://www-users.cse.umn.edu/~arnold/disasters/ariane5rep.html))

**What Aether does.** `as` never loses a value (SPEC 5.1), so the narrowing conversion doesn't compile:

```aether
@profile(native)
system Guidance {
    async task align {
        let horizontal_bias: Float64 = 40000.0
        let bh = horizontal_bias as Int16
        log.info("{bh}")
    }
}
```

```diag
error[E0205]: `Float64` can't be converted to `Int16` with `as`
 --> src/main.ae:5:18
  |
5 |         let bh = horizontal_bias as Int16
  |                  ^^^^^^^^^^^^^^^^^^^^^^^^ this conversion could lose the value
  |
note: `round()`, `floor()` and `ceil()` return `Int32` and saturate: a value past its limits becomes the limit, with no error
help: round, then check the range: `Int16.try_from(x.round())` gives a `Result`; `x.floor()` and `x.ceil()` work the same way
```

Following the help, `round()` gives an `Int`, and `Int16.try_from` checks the range and returns a `Result<Int16, RangeError>`, which the program has to deal with:

```aether
@profile(native)
system Guidance {
    async task align {
        let horizontal_bias: Float64 = 40000.0
        let bh = Int16.try_from(horizontal_bias.round())
        log.info("checked: {bh:?}")
        let clamped = Int16.clamp(horizontal_bias.round())
        log.info("clamped: {clamped}")
    }
}
```

```text
[23.443 us] info align: checked: Err(OutOfRange)
[94.089 us] info align: clamped: 32767
```

The second line is the honest caveat. `Int16.clamp`, like `round()` itself for values beyond `Int`, **saturates**: it gives the nearest value that fits, with no error. A clamped horizontal bias would have kept the software running on a wrong number. Aether makes you choose between checking and clamping; it can't make the choice right for you.

## Mars Climate Orbiter (1999)

Mars Climate Orbiter was lost on 23 September 1999, when it entered the Martian atmosphere on a lower trajectory than expected. The investigation board gave the root cause as "the failure to use metric units in the coding of a ground software file, 'Small Forces', used in trajectory models". The file's impulse data was specified in newton-seconds and delivered in pound-force seconds, so the navigation software underestimated the effect of the thruster firings by a factor of 4.45. ([Mishap Investigation Board, Phase I report](https://www.dcs.gla.ac.uk/~johnson/Mars/MCO_report.pdf))

**What Aether does.** An impulse has its own type, `NewtonSecond`. A literal in pound-force seconds is converted when it's read, and a plain number isn't accepted in its place:

```aether
fn record(impulse: NewtonSecond) {
    log.info("impulse: {impulse}")
}

@profile(native)
system Ground {
    async task report {
        record(100 lbf*s)
        let from_file: Float = 100.0
        record(from_file)
    }
}
```

```diag
error[E0201]: expected `NewtonSecond`, found `Float32`
  --> src/main.ae:10:16
   |
10 |         record(from_file)
   |                ^^^^^^^^^ this is `Float32`
```

The program has to say what the number means. Changing the last line to `record(from_file * 1 N*s)` compiles, and prints:

```text
[19.166 us] info report: impulse: 444.822 N*s
[122.755 us] info report: impulse: 100 N*s
```

The second line is the orbiter's mistake, if the file was really in pound-force seconds. The orbiter's numbers crossed between two programs in a file, and a type can't see what another program meant. What Aether adds is that the unit has to be written down at that boundary, where a reviewer can compare it with the file's specification.

## Patriot missile battery, Dhahran (1991)

In February 1991, a Patriot battery at Dhahran, Saudi Arabia, failed to intercept an Iraqi Scud, which hit a barracks and killed 28 US servicemen. The system kept time as an integer count of tenths of a second, and converted it to seconds by multiplying by 0.1 held in 24 bits, which isn't exact in binary. After about 100 hours of running, the converted time was off by about 0.34 seconds. ([GAO report IMTEC-92-26](https://www.gao.gov/assets/imtec-92-26.pdf))

Robert Skeel pointed out that this drift alone doesn't explain the failure, since tracking uses the difference between two times, whose errors should cancel. They didn't cancel because a more accurate conversion had been added in some places in the program but not all, so an accurate time was subtracted from a truncated one. ([Skeel, SIAM News, July 1992](https://www-users.cse.umn.edu/~arnold/disasters/Patriot-dharan-skeel-siam.pdf))

**What Aether does.** `Duration` and `Instant` are `Int64` counts of nanoseconds (SPEC 4, 5.3), so adding up whole durations is exact. This program adds 100 ms 3,600,000 times, which is 100 hours, and does the same with a `Float32` count of seconds for comparison:

```aether
@profile(native)
system Clock {
    async task uptime {
        var t = 0 s
        var f: Float32 = 0.0
        for i in 0..3600000 {
            t += 100 ms
            f += 0.1
        }
        log.info("Duration after 3,600,000 ticks of 100 ms: {t}")
        log.info("Float32 seconds after the same ticks: {f}")
    }
}
```

```text
[24.993 ms] info uptime: Duration after 3,600,000 ticks of 100 ms: 360000 s
[25.166 ms] info uptime: Float32 seconds after the same ticks: 347024.78
```

The float error here is not the Patriot's (that was a 24-bit fixed-point constant, not a float sum), but it's the same kind of mistake: an inexact tenth, repeated. An integer clock doesn't make every time calculation right. Durations computed from floats are rounded to the nearest nanosecond, and past about 104 days that path loses nanoseconds (SPEC 5.3). And nothing in Aether would stop a program from converting the same time two different ways in two places, which is what Skeel describes.

## Boeing 787 generator control units (2015)

In 2015 the FAA issued Airworthiness Directive 2015-09-07 for every Boeing 787. A 787 powered continuously for 248 days could lose all AC electrical power, because its generator control units could all go into failsafe mode at once. The cause, in the directive's words, was "a software counter internal to the GCUs that will overflow after 248 days of continuous power". Until a software fix, operators had to switch the electrical power off at intervals of no more than 120 days. ([Federal Register, AD 2015-09-07](https://www.federalregister.gov/documents/2015/05/01/2015-10066/airworthiness-directives-the-boeing-company-airplanes))

The directive doesn't give the counter's type. 2^31 ticks of 10 ms is about 248.5 days, which would fit a signed 32-bit count of hundredths of a second.

**What Aether does.** Integer overflow is never silent: it raises `ArithmeticFault` (SPEC 5.2, 8.3), and the task's `on fault` policy decides what happens. This counter starts four ticks short of `Int32`'s maximum, so the overflow comes after 40 ms instead of 248 days:

```aether
// A 32-bit count of 10 ms ticks passes Int32's maximum after
// 2^31 x 10 ms, about 248.5 days. This one starts 4 ticks short of it.
@profile(native)
system Generator {
    task control every 10 ms on fault restart
        state ticks: Int32 = 2147483643 {
        ticks += 1
        log.info("ticks = {ticks}")
    }
}
```

```text
$ aether sim --for 60ms
[50 ns] info control: ticks = 2147483644
[10 ms] info control: ticks = 2147483645
[20 ms] info control: ticks = 2147483646
[30 ms] info control: ticks = 2147483647
[40 ms] fault control: ArithmeticFault, restarting
[50 ms] info control: ticks = 2147483644
[60 ms] finished · 0 deadline misses · 1 fault · 0 packets received · 0 writes refused as busy
```

The fault is recorded, and the task restarts with its state reset. Without `on fault`, the compiler still accepts the program, since it doesn't require handlers for runtime faults, and the same overflow stops it:

```text
[40 ms] fault control: ArithmeticFault, no handler; stopping
[40 ms] stopped early · 0 deadline misses · 1 fault · 0 packets received · 0 writes refused as busy
```

Either way the failure is loud and has a defined outcome, instead of a counter that quietly wraps. It still happens. Whether restarting is the right response for a generator controller is a design question no compiler answers, and the better fix is a counter that can't overflow in the system's lifetime: an `Int64` of 10 ms ticks lasts billions of years.
