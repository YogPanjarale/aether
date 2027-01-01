# A 90-second demo video: script and shot list

For the owner to record. Every output quoted here was printed by the compiler and simulator for this script, except in shot 5, which needs the real board and hasn't been rehearsed. The longer demos are in `DEMO.md`. The guide's build doesn't publish this folder: it reads the pages that `docs/src/SUMMARY.md` lists.

## Before recording

1. Put `aether` on `PATH`. It must be newer than release v0.0.1, which doesn't have newtons or kilograms.
2. Work on a copy of the first program, since shot 2 edits it: `cp docs/video/burn.ae /tmp/burn.ae`.
3. Use a terminal about 130 columns wide, with the type as large as that allows; the longest telemetry lines are about 110 characters. Clear it between shots.
4. Run each command once before recording, so that the files are in the disk cache.
5. **Board (the owner):** plug in the Shrike-Lite and do shot 5 once before the day. Decide then between 5A and 5B.

## Shots

| Time | Shot | On screen | Text over the picture |
| --- | --- | --- | --- |
| 0:00–0:06 | 1. Title | The Aether logo, then the editor with `burn.ae` open | **Aether**: a language for satellites, robots and flight controllers |
| 0:06–0:32 | 2. The units mistake | `aether check` rejects it; fix it; check again | A force is not an impulse |
| 0:32–0:50 | 3. The satellite | `aether sim` in `examples/obc` | Simulated satellite, simulated time |
| 0:50–1:08 | 4. Faults | The eclipse script | Low battery · link lost · sensor failed |
| 1:08–1:20 | 5. The board | The Shrike-Lite, filmed | The same compiler, on an RP2040 |
| 1:20–1:30 | 6. Close | The logo and the repository's address | github.com/YogPanjarale/aether |

### Shot 2: the units mistake (0:06–0:32)

Hold on the function for a few seconds:

```aether,fails
fn total_impulse(first: NewtonSecond, thrust: Newton, burn: Duration) -> NewtonSecond {
    first + thrust
}
```

Then, in `/tmp`:

```text
$ aether check burn.ae
error[E0203]: cannot add `NewtonSecond` and `Newton`
 --> burn.ae:5:11
  |
5 |     first + thrust
  |     ----- `NewtonSecond`
  |           ^
  |             ------ `Newton`
  |
note: `NewtonSecond` is an impulse and `Newton` is a force; adding needs the same kind of quantity
```

Change the line to `first + thrust * burn`, and check and run it. The check prints nothing. Stop the shot on the `impulse` line.

```text
$ aether check burn.ae
$ aether sim --for 1s burn.ae
[120 ns] info plan: impulse 1104.822 N*s, delta-v 2.21 m/s
[1 s] finished · 0 deadline misses · 0 faults · 0 packets received · 0 writes refused as busy
```

The program passes the first impulse as `100 lbf*s`, in pound-force seconds, and the total is in newton-seconds: 444.822 + 22 × 30 = 1104.822. Point at that literal as the narration says "pound-force".

### Shot 3: the satellite (0:32–0:50)

In `examples/obc`:

```text
$ aether sim --for 5s
[1.491 ms] ground uart1: Housekeeping seq=0 op_mode=Nominal temp=21.58 °C battery=3.933 V samples=1 faults=0
[1.001 s] ground uart1: Housekeeping seq=1 op_mode=Nominal temp=22.02 °C battery=3.934 V samples=10 faults=0
[2.001 s] ground uart1: Housekeeping seq=2 op_mode=Nominal temp=22.18 °C battery=3.933 V samples=10 faults=0
[3.001 s] ground uart1: Housekeeping seq=3 op_mode=Nominal temp=22.34 °C battery=3.941 V samples=10 faults=0
[4.001 s] ground uart1: Housekeeping seq=4 op_mode=Nominal temp=21.99 °C battery=3.933 V samples=10 faults=0
[5 s] finished · 0 deadline misses · 0 faults · 5 packets received · 0 writes refused as busy
```

The run takes well under five seconds of real time, because the time is simulated. Don't slow the picture down to make it look live.

### Shot 4: faults caught (0:50–1:08)

Same folder. The `grep` leaves out the low-battery fault lines, one every 100 ms; keep the command in the picture so that this is visible.

```text
$ aether sim --script test/eclipse.sim | grep -v LowBattery
[1.491 ms] ground uart1: Housekeeping seq=0 op_mode=Nominal temp=21.98 °C battery=3.95 V samples=1 faults=0
[1.001 s] ground uart1: Housekeeping seq=1 op_mode=Nominal temp=22.42 °C battery=3.952 V samples=10 faults=0
[2.001 s] ground uart1: Housekeeping seq=2 op_mode=Nominal temp=22.58 °C battery=3.95 V samples=10 faults=0
[3.001 s] ground uart1: Housekeeping seq=3 op_mode=Nominal temp=22.74 °C battery=3.784 V samples=10 faults=0
[4.001 s] ground uart1: Housekeeping seq=4 op_mode=Nominal temp=22.39 °C battery=3.588 V samples=10 faults=0
[5 s] warn downlink: downlink failed: Disconnected
[6.001 s] ground uart1: Housekeeping seq=6 op_mode=Nominal temp=22.58 °C battery=3.219 V samples=10 faults=5
[7 s] fault sample: SensorFault.ReadFailed, restarting
[7.001 s] ground uart1: Housekeeping seq=7 op_mode=Nominal temp=22.53 °C battery=3.199 V samples=10 faults=15
[7.1 s] fault sample: SensorFault.ReadFailed, restarting
[7.2 s] fault sample: SensorFault.ReadFailed, restarting
[8.001 s] ground uart1: Housekeeping seq=8 op_mode=Nominal temp=22.73 °C battery=3.199 V samples=10 faults=25
[9.001 s] ground uart1: Housekeeping seq=9 op_mode=Nominal temp=22.42 °C battery=3.201 V samples=10 faults=35
[10 s] finished · 0 deadline misses · 44 faults · 9 packets received · 0 writes refused as busy
expect line 15: met at 1.001 s
expect line 16: met at 5.6 s
expect line 17: met at 7 s
expect line 18: met
expect line 19: met
```

Zoom to these in turn: `[5 s] … Disconnected`; the three `ReadFailed, restarting` lines; `seq=8`, which shows telemetry carrying on; and `0 deadline misses`. Packet 5 is missing: it was lost with the link.

### Shot 5: the real board (1:08–1:20), needs the owner

Nothing in this shot was run for this script. Both programs pass `aether check`.

- **5A, the safe one.** In `examples/shrike/blink`, run `aether flash` and film the board: two short flashes of the LED every second. This program has been seen running on the board (sitting 51), though with the compiler of that time.
- **5B, if it works in rehearsal.** In `examples/shrike/obc`, run `aether flash`, then `aether monitor`. About once a second a decoded packet should appear, starting `ground usb: Housekeeping seq=`. By the project's notes, this has **never been seen on the real board**. If it isn't working on the day, use 5A. Don't show simulator output in its place.

Film the board and the terminal in one picture if possible, so that it's clear which is which.

## Narration

188 words. Shots 2 and 3 are the fullest, at about 150 words a minute.

> **(1)** This is Aether, a programming language for satellites, robots and flight controllers.
>
> **(2)** In 1999, Mars Climate Orbiter was lost after one program wrote pound-force seconds and another expected newton-seconds. In Aether, units are part of the type. Here I add a force to an impulse. The compiler refuses, and says why: one is a force, the other an impulse. Multiply by the burn time, and it compiles. The pound-force value is converted as it's read.
>
> **(3)** Here is a satellite's onboard computer, in Aether, on a simulated board. It reads its sensors, builds packets, and sends them to a simulated ground station. Before it ran, the compiler checked its memory budget, its deadlines, and that no two tasks share a device.
>
> **(4)** Now things go wrong. The battery sags. The radio link drops, and one packet is lost. Then the sensor stops answering. Each failed reading raises a fault, the task restarts, and telemetry carries on. No deadlines missed.
>
> **(5)** And this is real hardware: an Aether program on a small RP2040 microcontroller board, built by the same compiler.
>
> **(6)** Aether. Version 0.0.1 is out, and open source. Try to break it.

For 5B, say instead: "And this is real hardware: the same design on a small RP2040 board, sending its own chip temperature to my laptop."

## Don't claim

- **Guaranteed safety or hard real time.** The compiler shows that a program stays within the limits it declares. `@wcet` figures are declared, not measured, and the schedule analysis is only as good as they are.
- **That the simulator's timings are a real board's.** They come from a cost model of a 100 MHz processor. "No deadlines missed" is about this simulated run.
- **That Aether would have saved the orbiter.** Its numbers crossed between two programs in a file. Aether makes a program write the unit down at that boundary; it can't check what another program meant.
- **That shot 2 is the orbiter's bug.** It's a related mistake, a force where an impulse belongs. Pound-force seconds are converted, not rejected.
- **That all faults are recovered from.** Here a task restarts because its author wrote `on fault restart`. The lost packet stays lost.
- **That the satellite is real, has flown, or is used by anyone.** Keep the word "simulated" in the narration and on screen.
- **That the satellite demo runs on the board,** unless 5B has been seen working. Its board version is also a different program: no battery reading, and USB instead of a radio link.
- **That the published release runs shot 2.** v0.0.1 came out before the units for forces.

## Checklist for the recording

- [ ] Shots 2 to 4 re-run with the compiler in the video, and the output compared with this page
- [ ] Shot 5 filmed on the board (5A or 5B, and the matching narration)
- [ ] "Simulated" visible in shots 3 and 4
- [ ] A release newer than v0.0.1 published, or the version left out of the close
