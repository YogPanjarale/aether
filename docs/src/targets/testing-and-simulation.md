# Testing and simulation

Most of an Aether program is pure functions, which are easy to test anywhere. The rest is tasks and hardware, which Aether lets you test on your development machine with a simulated board.

:::planned Partly available
`aether sim` is built, with scripts (`SPEC.md` 11.1 and 11.2). `aether test` isn't, and neither are `test` blocks, property tests, scenario tests or `@wcet(from = ...)`.
:::

## Unit tests

Tests are `test` blocks next to the code they test. They are compiled only for `aether test`:

```aether src/power.ae
fn charge_pct(v: Volt) -> BatteryPct
    requires 3.0 V <= v and v <= 4.2 V
{ ... }

test "full battery is 100 %" {
    assert charge_pct(4.2 V) == 100
}

test "empty battery is 0 %" {
    assert charge_pct(3.0 V) == 0
}

test "precondition is enforced" {
    assert_fault ContractFault { charge_pct(5.0 V) }
}
```

```sh
$ aether test
   Compiling obc v0.1.0 (tests, host)
     Running 3 tests in src/power.ae
  ok  full battery is 100 %
  ok  empty battery is 0 %
  ok  precondition is enforced
  passed 3 · failed 0 · 0.02 s
```

## Property tests

`for all` generates inputs from a type, including range types and quantities with ranges:

```aether
test "charge is monotonic" for all (a: Volt in 3.0 V..=4.2 V, b: Volt in 3.0 V..=4.2 V) {
    if a <= b { assert charge_pct(a) <= charge_pct(b) }
}

test "housekeeping round-trips" for all (hk: Housekeeping) {
    var buf = [0; Housekeeping.WIRE_SIZE]
    let n = hk.encode(&var buf)?
    assert Housekeeping.decode(&buf[0..n])? == hk
}
```

## Simulating a system

`aether sim` runs the whole system on the host against a simulated board, with simulated time. Simulated time runs as fast as your machine allows, so an hour of orbit can take a few seconds.

```sh
$ aether sim --for 10min --script test/eclipse.sim
```

The board comes from the program's `system`, and `--for` sets how much simulated time to run (10 s if not given). Simulation scripts drive the board's inputs and inject faults. Voltages are what the ADC pin sees:

```text test/eclipse.sim
at 0 s       adc1.ch0 = 1.975 V           # battery 3.95 V, behind a 1:2 divider
at 0 s       adc1.ch1 = 1.62 V            # thermistor, about 22 °C
at 2 min     adc1.ch0 ramp to 1.6 V over 4 min    # battery 3.2 V
at 5 min     uart1 disconnect
at 6 min     uart1 reconnect
at 7 min     adc1 fail for 3 s            # raises SensorFault.ReadFailed
expect by 6 min  fault PowerFault.LowBattery
expect never     deadline_miss
```

## Scenario tests

The same checks can be written as tests that run a system in simulation:

```aether test/safe_mode_test.ae
import boards.SimSat

test "low battery enters safe mode" in sim(Obc, board: SimSat) {
    sim.board.adc1.channel(0).set(3.9 V)
    sim.run_for(1 min)
    assert sim.op_mode() == Mode.nominal

    sim.board.adc1.channel(0).ramp_to(3.2 V, over: 2 min)
    sim.run_until(|s| s.op_mode() == Mode.safe, timeout: 3 min)?

    assert sim.fault_log().contains(PowerFault.LowBattery)
    assert sim.deadline_misses() == 0
}
```

## What simulation can and cannot tell you

The simulator executes your real code with the real scheduler logic, channels and pools, so it finds logic errors, protocol mistakes and fault-handling gaps. It does not reproduce your processor's timing. Execution times in simulation are estimates, which is why the [schedule report](reports.md) marks simulator-derived WCETs as assumptions. For timing evidence, measure on the target hardware: for a Shrike-Lite board, `aether monitor` saves the times it measured and `aether report schedule` uses them for tasks without an `@wcet`.

:::planned Hardware-in-the-loop
Running test scenarios against a real board over a debug probe, with the host driving inputs through a test fixture, is planned after the first release.
:::
