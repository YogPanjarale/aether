# A satellite onboard computer

This chapter builds the program used in Aether's competition demonstration: a simulated satellite onboard computer that samples sensors, monitors its health, builds telemetry packets and sends them to the ground. It uses nearly every feature in this guide. At the end, we make four small mistakes and watch the compiler reject each one.

:::note Illustrative
This is the reference program the prototype compiler is being built to compile. Outputs shown here are illustrative.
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
    mode: Mode as UInt8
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
pub fn summarise<const N: Size>(window: &Ring<Reading, N>, mode: Mode, faults: UInt16) -> Housekeeping? {
    let n = window.len()
    if n == 0 { return None }
    let temp = window.iter().map(|r| r.temp).mean()
    let battery = window.iter().map(|r| r.battery).min()?
    Some(Housekeeping { mode, temp, battery, samples: n as UInt8, faults })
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
        let (mode, faults) = status.with(|s| (s.mode, s.fault_count))
        let Some(hk) = summarise(&window, mode, faults) else { return }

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
    mode: Mode
    fault_count: UInt16
    dropped: UInt32
}
```

A few things worth noticing:

- The real-time tasks never block indefinitely. `sensors.read` has the bounded effect `block(100 us)`, which counts toward `sample`'s response time.
- Telemetry frames come from a pool and move through `frames` without copying. When `downlink` finishes with a frame, dropping it returns the slot.
- `health_check` turns readings into faults; it never decides what to do about them. The `supervise` block decides: a low battery escalates and switches the system to `safe`, which stops `build_telemetry` and keeps the rest running.

## Build and inspect

```sh
$ aether build
   Compiling obc v0.1.0 (realtime, host)
    Analysis memory ok · effects ok · contracts 14 proven, 2 checked
             schedule ok in modes nominal, safe (4 assumptions)
             faults: all 4 fault types handled
    Finished target/host/debug/obc
```

```sh
$ aether report schedule --mode nominal
  task              prio  period    deadline  wcet     response  slack
  health_check      4     ≥ 100 ms  50 ms     200 us   0.2 ms    49.8 ms
  sample            3     100 ms    20 ms     1 ms     1.4 ms    18.6 ms
  build_telemetry   2     1 s       200 ms    5 ms     6.6 ms    193.4 ms
  downlink (async)  bg    -         -         -        -         -
  utilisation 1.7 % · all deadlines met · 4 assumptions
```

## Run it

```sh
$ aether sim --duration 10 min --script test/eclipse.sim
[sim   0.000 s] mode nominal
[sim   1.000 s] downlink: Housekeeping seq=1 temp=21.48 °C batt=3.95 V
...
[sim 342.100 s] fault PowerFault.LowBattery(3.29 V) in health_check → escalate
[sim 342.100 s] mode nominal → safe (build_telemetry stopped)
[sim 600.000 s] stopped · 0 deadline misses · 2 frames dropped · 1 mode change
```

## Four mistakes the compiler catches

Each of these is a one-line change to the program above.

### 1. Using a reading after sending it

Remove `@derive(Copy)` from `Reading`, so readings move instead of copying:

```diag
error[E0301]: use of moved value `r`
  --> src/main.ae:24:27
   |
23 |         readings.tx.send(r)
   |                          - value moved into channel `readings` here
24 |         to_health.tx.send(r)
   |                           ^ value used after move
   |
help: `Reading` is not `Copy`; derive it with `@derive(Copy)`, or send `r.clone()`
```

### 2. Writing to a read-only register

In the ADC driver, try to clear the status flag by writing it:

```diag
error[E0701]: register `Adc.SR` is read-only
  --> src/drivers/adc.ae:31:12
   |
31 |     self.SR.write(|r| r.eoc = false)
   |             ^^^^^ `write` requires `write` or `read_write` access
   |
help: on this device, `eoc` is cleared by reading `DR`
```

### 3. Sending the wrong message type

Send the housekeeping packet itself instead of a pooled frame:

```diag
error[E0602]: message type does not match channel `frames`
  --> src/main.ae:51:24
   |
51 |         frames.tx.send(hk)
   |                        ^^ expected `Owned<TelemetryFrame>`, found `Housekeeping`
   |
note: `frames` is declared as Channel<Owned<TelemetryFrame>, capacity = 8, overflow = reject>
      at src/main.ae:13
```

### 4. Exceeding the memory budget

Double the frame pool to 64 slots:

```diag
error[E0502]: pool memory exceeds the system budget
  --> src/main.ae:14:5
   |
 7 | @budget(stack = 8 KiB, pool = 16 KiB, static = 8 KiB)
   |                        -------------- budget declared here
...
14 |     pool frame_pool: Pool<TelemetryFrame, 64>
   |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ 64 × 260 B = 16.3 KiB
   |
help: reduce the capacity to 63 or fewer, or raise the pool budget
```

Each of these mistakes would compile in C. Several would compile in Rust. In Aether, all four are caught before the program ever runs, and the message points at the line that has to change.
