# A satellite onboard computer

This chapter builds the program used in Aether's competition demonstration: a simulated satellite onboard computer that samples sensors, monitors its health, builds telemetry packets and sends them to the ground. It uses many of the features in this guide. At the end, we make six small mistakes and watch the compiler reject each one.

:::planned Partly available
The listings show the program as designed, and today's compiler doesn't compile them as they stand: `async` tasks, `shared`, `mode` and `supervise` aren't built for this profile, and nor are user-written drivers, `core.units`, `mean()` or a `Ring` of any size. `examples/obc` in the repository is the version that compiles. There, `downlink` is a periodic task, each task has its own `on fault` policy, and an `uplink` task takes commands from the ground (`SPEC.md`, Appendix C).

From [Build and inspect](#build-and-inspect) on, the output is real, from `examples/obc`, so its line numbers are that program's.
:::

## The design

```text
              ┌──────────────┐  fault  ┌────────────┐
          ┌──▶│ health_check │────────▶│ supervisor │──▶ enter safe
┌───────┐ │   └──────────────┘         └────────────┘
│sample │─┤ readings (16, drop_oldest)
└───────┘ │   ┌─────────────────┐ frames (8, reject) ┌──────────┐
  100 ms  └──▶│ build_telemetry │───────────────────▶│ downlink │──▶ UART
              └─────────────────┘                    └──────────┘
                     1 s                               async
```

| Task | Kind | Timing | Owns | Job |
| --- | --- | --- | --- | --- |
| `sample` | Real-time | every 100 ms, deadline 20 ms | ADC | Read temperature and battery voltage |
| `health_check` | Sporadic | on each reading | — | Check ranges, raise faults |
| `build_telemetry` | Real-time | every 1 s, deadline 200 ms | — | Pack readings into CCSDS housekeeping packets |
| `downlink` | Async | background | UART | Send packets to the ground |

## The project

```toml aether.toml
[package]
name = "obc"
version = "0.1.0"
edition = "2027"

[target]
profile = "realtime"
arch = "host"
board = "SimSat"

[report]
fail_on_assumptions = false
```

## Shared types

```aether src/types.ae
import core.units.{Celsius, Volt}
import core.time.Instant

pub type BatteryPct = Int range 0..=100

@derive(Copy, Debug)
pub struct Reading {
    pub temp: Celsius
    pub battery: Volt
    pub taken_at: Instant
}

@repr(UInt8)
@derive(Copy, Eq, Debug)
pub enum Mode {
    Nominal = 1
    Safe = 2
}

@fault
pub enum SensorFault {
    ReadFailed
    Implausible(Celsius)
}

@fault
pub enum PowerFault {
    LowBattery(Volt)
}

@fault
pub enum TelemetryFault {
    Encode
}
```

## Sensors

```aether src/sensors.ae
import types.{Reading, SensorFault}
import drivers.adc.{Adc, AdcError}
import core.units.{Celsius, Volt}

const THERMISTOR_CH = 1
const BATTERY_CH = 0

/// Reads one ADC channel and converts it to volts.
fn read_volts(adc: &var Adc, ch: UInt8 range 0..19) -> Result<Volt, AdcError>
    uses hw, block(50 us)
{
    adc.start_conversion(ch)
    let raw = adc.read_result()?
    Ok(Volt.from_counts(raw, full_scale: 3.3 V, bits: 12))
}

/// Converts the thermistor divider voltage to a temperature.
fn to_celsius(v: Volt) -> Celsius {
    // linearised around 25 °C for the demo thermistor
    25.0 degC + (v - 1.65 V) / 0.01 V * 1.0 K
}

pub fn read(adc: &var Adc) -> Result<Reading, AdcError> uses hw, block(100 us) {
    let t = read_volts(adc, THERMISTOR_CH)?
    let b = read_volts(adc, BATTERY_CH)? * 2.0      // 1:2 divider on the battery line
    Ok(Reading { temp: to_celsius(t), battery: b, taken_at: clock.now() })
}
```

## Telemetry

```aether src/telemetry.ae
import types.{Mode, Reading}

@ccsds(apid = 0x042, kind = telemetry)
pub packet Housekeeping {
    op_mode: Mode as UInt8
    temp: Celsius as Int16 per 0.01 degC
    battery: Volt as UInt16 per 1 mV
    samples: UInt8
    faults: UInt16
}

pub struct TelemetryFrame {
    pub bytes: [UInt8; 256]
    pub len: Size
}

extend TelemetryFrame {
    pub fn empty() -> TelemetryFrame { TelemetryFrame { bytes: [0; 256], len: 0 } }
}

comptime assert Housekeeping.WIRE_SIZE <= 256

/// Averages a window of readings into one housekeeping packet.
pub fn summarise<const N: Size>(window: &Ring<Reading, N>, op_mode: Mode, faults: UInt16) -> Housekeeping? {
    let n = window.len()
    if n == 0 { return None }
    let temp = window.iter().map(|r| r.temp).mean()
    let battery = window.iter().map(|r| r.battery).min()?
    Some(Housekeeping { op_mode, temp, battery, samples: n as UInt8, faults })
}
```

## The system

```aether src/main.ae
import boards.SimSat
import types.{Reading, Mode, SensorFault, PowerFault, TelemetryFault}
import telemetry.{Housekeeping, TelemetryFrame, summarise}
import sensors

@profile(realtime)
@budget(stack = 8 KiB, pool = 16 KiB, static = 8 KiB)
system Obc {
    board = SimSat.take()

    channel readings: Channel<Reading, capacity = 16, overflow = drop_oldest>
    channel to_health: Channel<Reading, capacity = 4, overflow = drop_oldest>
    channel frames: Channel<Owned<TelemetryFrame>, capacity = 8, overflow = reject>
    pool frame_pool: Pool<TelemetryFrame, 32>
    shared status: Shared<Status> = Status.default()

    @wcet(1 ms)
    task sample every 100 ms deadline 20 ms priority 3
        owns adc = board.adc1
        on fault restart
    {
        let r = sensors.read(&var adc).or_raise(SensorFault.ReadFailed)
        readings.tx.send(r)
        to_health.tx.send(r)
    }

    @wcet(200 us)
    task health_check on to_health.rx min_interval 100 ms deadline 50 ms priority 4 {
        let r = to_health.rx.take()
        if r.temp > 120.0 degC or r.temp < -60.0 degC {
            raise SensorFault.Implausible(r.temp)
        }
        if r.battery < 3.3 V {
            raise PowerFault.LowBattery(r.battery)
        }
    }

    @wcet(5 ms)
    task build_telemetry every 1 s deadline 200 ms priority 2
        state window: Ring<Reading, 10> = Ring.new()
    {
        for r in readings.rx.drain() { window.push_overwrite(r) }
        let (op_mode, faults) = status.with(|s| (s.op_mode, s.fault_count))
        let Some(hk) = summarise(&window, op_mode, faults) else { return }

        let Some(var frame) = frame_pool.take(TelemetryFrame.empty()) else {
            status.with(|s| s.dropped += 1)
            return
        }
        frame.len = hk.encode(&var frame.bytes).or_raise(TelemetryFault.Encode)
        if let Err(Full(_)) = frames.tx.send(frame) {
            status.with(|s| s.dropped += 1)
        }
    }

    async task downlink priority background
        owns uart = board.uart1
    {
        loop {
            let frame = frames.rx.recv().await
            if let Err(e) = uart.write_all(&frame.bytes[0..frame.len]).with_timeout(100 ms).await {
                log.warn("downlink failed: {e:?}")
            }
        }   // frame dropped here: its slot returns to frame_pool
    }

    mode nominal = { sample, health_check, build_telemetry, downlink }
    mode safe = { sample, health_check, downlink }
    initial nominal

    supervise {
        sample => restart(limit: 3, window: 10 s)
        health_check => escalate
        build_telemetry => restart(limit: 1, window: 5 s)
        otherwise => enter safe
    }
}

@derive(Copy, Default)
struct Status {
    op_mode: Mode
    fault_count: UInt16
    dropped: UInt32
}
```

A few things worth noticing:

- The real-time tasks have no unbounded waits. `sensors.read` has the bounded effect `block(100 us)`, which counts toward `sample`'s response time.
- Telemetry frames come from a pool and move through `frames` without copying. When `downlink` finishes with a frame, dropping it returns the slot.
- `health_check` turns readings into faults; it never decides what to do about them. The `supervise` block decides: a low battery escalates and switches the system to `safe`, which stops `build_telemetry` and keeps the rest running.

## Build and inspect

```sh
$ aether build
Built target/host/debug/obc
```

`aether build` prints nothing about the checks when they pass. The schedule has a report of its own:

```sh
$ aether report schedule
Schedule report · system Obc · profile realtime

  task             prio  period    deadline  wcet    blocking  response  slack
  health_check     4     ≥ 100 ms  50 ms     200 us  0         200 us    49.8 ms
  sample           3     100 ms    20 ms     1 ms    100 us    1.3 ms    18.7 ms
  build_telemetry  2     1 s       200 ms    5 ms    0         6.3 ms    193.7 ms
  downlink         1     100 ms    100 ms    2 ms    0         9.3 ms    90.7 ms
  uplink           1     100 ms    100 ms    1 ms    0         9.3 ms    90.7 ms

  utilisation 4.8 % · all deadlines met

  assumptions (5):
    sample           @wcet(1 ms)    src/main.ae:18
    health_check     @wcet(200 us)  src/main.ae:28
    build_telemetry  @wcet(5 ms)    src/main.ae:41
    downlink         @wcet(2 ms)    src/main.ae:74
    uplink           @wcet(1 ms)    src/main.ae:87
```

The response times are only as good as the `@wcet` values, which were written by hand: see [What Aether checks, and what it can't](../correctness/limits.md).

## Run it

```sh
$ aether sim --for 10min --script eclipse.sim
[1.491 ms] ground uart1: Housekeeping seq=0 op_mode=Nominal temp=21.98 °C battery=3.95 V samples=1 faults=0
[1.001 s] ground uart1: Housekeeping seq=1 op_mode=Nominal temp=22.42 °C battery=3.952 V samples=10 faults=0
...
[300 s] warn downlink: downlink failed: Disconnected
...
[328 s] fault health_check: PowerFault.LowBattery, ignored
...
[600 s] finished · 0 deadline misses · 2681 faults · 540 packets received · 0 writes refused as busy
expect line 7: met at 328 s
expect line 8: met
```

Each line starts with the simulated time. The ground station's lines are what the simulated ground side decoded from the bytes `downlink` sent over `uart1`. The script (in [Testing and simulation](../targets/testing-and-simulation.md#simulating-a-system); the example's own `test/eclipse.sim` is a shorter one) ramps the battery down from 2 minutes and drops the link between 5 and 6 minutes, so 60 of the 600 packets are lost. The battery falls below 3.3 V at about 5 min 28 s, and from then on `health_check` raises a fault for each low reading, which its `on fault ignore` records. In the full design, `supervise` would switch the system to `safe` instead.

## Mistakes the compiler catches

Each of these is a one-line change to `examples/obc`. The first four are kinds of mistake the demo script (`examples/obc/demo.sh`) also shows; the last two come with ordinary type and move checking.

### 1. Two tasks owning one peripheral

Give `health_check` its own handle on the ADC by adding `owns adc = board.adc1` to its header:

```diag
error[E0702]: peripheral `board.adc1` is already owned
  --> src/main.ae:30:20
   |
20 |         owns adc = board.adc1
   |                    ---------- first taken by task `sample`
...
30 |         owns adc = board.adc1
   |                    ^^^^^^^^^^ taken again by task `health_check`
   |
help: give the ADC to one task, and send that task commands through a channel
```

### 2. Waiting inside a real-time task

Declare `to_health` with `overflow = block`, so `sample` would wait whenever the channel is full:

```diag
error[E0402]: real-time task `sample` calls a function that may block
  --> src/main.ae:25:9
   |
25 |         to_health.tx.send(r)
   |         ^^^^^^^^^^^^^^^^^^^^ `send` on channel `to_health` uses `block`
   |
note: `to_health` is declared with `overflow = block`, so `send` waits while it is full
note: blocking inside a real-time task can make it miss its deadline (20 ms)
help: use `to_health.tx.try_send(...)`, which returns immediately,
      or declare the channel with `overflow = reject` or `overflow = drop_oldest`
```

A `loop` in a real-time task is rejected the same way, with `E0504`; see [Control flow](../basics/control-flow.md#loop).

### 3. Adding a temperature to a voltage

In `to_celsius`, forget to convert the voltage before adding it:

```diag
error[E0203]: cannot add `Celsius` and `Volt`
  --> src/sensors.ae:18:15
   |
18 |     25.0 degC + (v - 1.65 V)
   |     --------- `Celsius`
   |               ^
   |                 ------------ `Volt`
   |
note: `Celsius` is a temperature and `Volt` is a voltage; adding needs the same kind of quantity
```

### 4. A deadline the task set can't meet

Tighten `sample`'s deadline from 20 ms to 1 ms:

```diag
error[E0603]: task `sample` can miss its deadline
  --> src/main.ae:19:30
   |
19 |     task sample every 100 ms deadline 1 ms priority 3
   |                              ^^^^^^^^^^^^^ deadline 1 ms
   |
note: worst-case response time is 1.3 ms:
        own execution              1 ms    (@wcet, src/main.ae:18)
        own blocking               100 us  (uses block(100 us))
        interference health_check  200 us  (higher priority, 1 release)
help: relax the deadline to at least 1.3 ms, or reduce the execution time of `sample` or of higher-priority tasks
```

### And two more

Remove `@derive(Copy)` from `Reading`, so readings move instead of copying:

```diag
error[E0301]: use of moved value `r`
  --> src/main.ae:25:27
   |
24 |         readings.tx.send(r)
   |                          - value moved into channel `readings` here
25 |         to_health.tx.send(r)
   |                           ^ value used after move
   |
help: `Reading` is not `Copy`; add `@derive(Copy)` to its declaration
```

Send the housekeeping packet itself instead of a pooled frame:

```diag
error[E0602]: message type does not match channel `frames`
  --> src/main.ae:69:46
   |
69 |         if let Err(Full(_)) = frames.tx.send(hk) {
   |                                              ^^ expected `Owned<TelemetryFrame>`, found `Housekeeping`
   |
note: `frames` is declared as `Channel<Owned<TelemetryFrame>, capacity = 8, overflow = reject>` at src/main.ae:14
```

Exceeding a memory budget (`E0502`, see [Memory budgets](../memory/budgets.md#when-a-budget-is-exceeded)) is caught the same way. Writing to a read-only register (`E0701`, see [Devices and registers](../hardware/devices-and-registers.md#what-the-compiler-rejects)) will be, once register access is built.

Each of these mistakes would compile in C, and several would compile in Rust. In Aether, these six are caught before the program ever runs, and the message points at the conflict. Other mistakes still get through: [What Aether checks, and what it can't](../correctness/limits.md) says where the checks stop.
