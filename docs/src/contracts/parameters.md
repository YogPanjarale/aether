# Configuration and parameter tables

Most embedded projects keep configuration in two places: `#define`s and headers that are fixed when the image is built, and a hand-rolled "parameter table" of thresholds, gains and periods that operators change in the field. The first is unchecked, and the second is a byte array whose layout everyone hopes still matches. Aether describes both with [schemas](schemas.md), so configuration gets the same types, units, ranges and versioning rules as any other data.

:::planned Not in the compiler yet
Nothing on this page is in today's compiler: `schema` and `params` are `E0190`, and there is no `config(...)`, `ParamTable` or `aether report params`. Today, use `const` items for build-time values and a task's `state`, updated through a channel, for values that change.
:::

## Build-time configuration

Values fixed for an image, such as a station ID, a sensor rate or whether the board has a heater, are a schema whose values come from the manifest:

```aether src/config.ae
pub schema BuildConfig {
    station_id: UInt16                              @ 1
    imu_rate: Hertz range 50 Hz..=400 Hz            @ 2 = 100 Hz
    has_heater: Bool                                @ 3 = true
}

pub const CFG: BuildConfig = config("obc")
```

```toml aether.toml
[config.obc]
station_id = 7
imu_rate = "200 Hz"
```

`= 100 Hz` after a field number is its default. `config("obc")` reads the `[config.obc]` table, and the compiler checks it against the schema: a missing required value, a value out of range, a wrong unit (`imu_rate = "200 ms"`) or an unknown key is a build error. The unknown-key check catches the most common configuration bug of all, a typo that silently leaves the default in place:

```diag
error[E1410]: unknown key `imu_rte` in [config.obc]
  --> aether.toml:3:1
   |
 3 | imu_rte = "200 Hz"
   | ^^^^^^^ `BuildConfig` has no field `imu_rte`
   |
help: did you mean `imu_rate`?
```

Because `CFG` is a constant, `comptime if CFG.has_heater { ... }` removes the heater code entirely from boards that have none. A site or mission can supply its own values with `aether build --config sites/kiruna.toml`, which are checked the same way.

## Parameter tables

Some values must change after launch: a battery threshold tuned to an ageing cell, a controller gain, a sampling period. A **parameter table** holds them, persists them, and lets the ground change them safely.

```aether src/tuning.ae
pub schema Tuning {
    low_battery: Volt range 3.0 V..=3.6 V                       @ 1 = 3.3 V
    safe_battery: Volt range 3.2 V..=3.8 V                      @ 2 = 3.5 V
    heater_on_below: Celsius range -40.0 degC..=10.0 degC       @ 3 = -10.0 degC
    sample_period: Duration range 50 ms..=1 s                   @ 4 = 100 ms
    attitude_gain: Float range 0.0..=2.0                        @ 5 = 0.8

    invariant low_battery < safe_battery
}
```

```aether
system Obc {
    params tuning: ParamTable<Tuning> = ParamTable.persistent(board.flash.params)

    task sample every tuning.sample_period deadline 20 ms priority 3
        owns adc = board.adc1
    {
        let r = sensors.read(&var adc).or_raise(SensorFault.ReadFailed)
        if r.battery < tuning.get().low_battery { raise PowerFault.LowBattery(r.battery) }
        readings.tx.send(r)
    }
    ...
}
```

`tuning.get()` returns the current values in constant time and never blocks, so real-time tasks can read parameters freely. The table is double-buffered: an update is prepared on the side and swapped in whole, so a task never sees half an update.

### The analyses use the ranges

`sample` runs `every tuning.sample_period`, a value that can change in flight. The schedule analysis cannot know what the ground will choose, so it uses the worst case the schema allows, the shortest period, 50 ms:

```text
task      period                                deadline  response  ok
sample    50 ms..1 s (tuning.sample_period)     20 ms     4.1 ms    ✓  analysed at 50 ms
```

If the schedule only works at the default of 100 ms, the build fails and says which bound to change:

```diag
error[E0603]: task `build_telemetry` can miss its deadline
  |
note: at tuning.sample_period = 50 ms, the lowest value `Tuning` allows, `sample` runs often enough
      to push `build_telemetry`'s response time to 214 ms (deadline 200 ms)
help: raise the lower bound of `sample_period` to 70 ms, or shorten `sample`
```

The ranges in a parameter schema are therefore not just input validation. They are the promise that lets the compiler keep proving the system correct after the ground changes it.

### Updating from the ground

Updates are partial: the ground sends only the fields it wants to change. `Patch<Tuning>` is a generated schema in which every field is optional, much like a protobuf field mask.

```aether
service SpacecraftOps {
    rpc update_tuning(Patch<Tuning>) -> TuningAck
    rpc read_tuning(Empty) -> Tuning
}

impl SpacecraftOps.Handler for OnboardOps {
    async fn update_tuning(&var self, patch: Patch<Tuning>, ctx: &rpc.Context) -> Result<TuningAck, rpc.Status>
        uses await, hw
    {
        let staged = tuning.stage(patch).map_err(rpc.Status.invalid_argument)?
        let version = tuning.commit(staged).await.map_err(rpc.Status.unavailable)?
        Ok(TuningAck { version })
    }
    ...
}
```

`stage` applies the patch to a copy of the current table and checks every range and every `invariant`, so a patch that sets `low_battery` above `safe_battery` is rejected before anything changes. `commit` swaps the new table in between task releases, increments the table's version, and writes it to flash with a CRC. Persistence alternates between two flash slots, so a reset during a write leaves the previous table intact. At boot the runtime loads the newest valid slot, or the schema's defaults if neither is valid, and records which one it used in the fault log. `tuning.revert()` returns to the previous version.

### Tables across software versions

A table stored by one software version is loaded by the next using the [schema evolution rules](schemas.md#evolving-a-schema-safely): fields added in the new version take their defaults, and numbers the new version no longer knows are ignored. `aether schema check` protects parameter schemas like any other, so an update that would misread the tables already in flash fails the build rather than the spacecraft.

`aether report params` lists every parameter with its range, default, the tasks that read it, and whether it affects timing. `aether interface export --format xtce` includes parameter tables, so ground systems can offer operators exactly the fields and ranges the flight software accepts.
