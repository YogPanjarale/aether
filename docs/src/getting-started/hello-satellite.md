# Hello, Satellite

Most languages start with "Hello, world". Aether programs usually have no screen, so ours starts with a heartbeat: a task that blinks an LED and logs a counter once a second.

## Create a project

```sh
$ aether new hello_sat
     Created project `hello_sat` (profile: realtime, board: SimSat)
$ cd hello_sat
```

This creates:

```text
hello_sat/
├── aether.toml
└── src/
    └── main.ae
```

## The program

Replace `src/main.ae` with:

```aether src/main.ae
import boards.SimSat

@profile(realtime)
system HelloSat {
    board = SimSat.take()

    task heartbeat every 1 s deadline 100 ms priority 1
        owns led = board.pins.pa5.into_output()
        state beats: UInt32 = 0
    {
        led.toggle()
        beats += 1
        log.info("heartbeat {beats}")
    }
}
```

Let's read it line by line.

- `import boards.SimSat` brings in a board definition. `SimSat` is a simulated satellite board that ships with the toolchain, so you can run everything on your laptop.
- `@profile(realtime)` selects the [execution profile](../targets/profiles.md): a priority-based real-time scheduler.
- `system HelloSat { ... }` declares the whole program: its hardware, tasks, channels and memory. An Aether executable has exactly one `system`.
- `board = SimSat.take()` takes ownership of the board. `take()` can only be called once; every peripheral now belongs to the system.
- `task heartbeat every 1 s deadline 100 ms priority 1` declares a periodic real-time task. Its body runs once per second and must finish within 100 ms of being released.
- `owns led = ...` moves pin PA5 into the task, configured as an output. No other task can touch it.
- `state beats: UInt32 = 0` declares task-local state that survives between activations.
- `log.info("heartbeat {beats}")` formats into the log channel without allocating.

## Build and run

```sh
$ aether build
   Compiling hello_sat v0.1.0 (realtime, host)
    Analysis memory ok · effects ok · schedule ok (1 assumption)
    Finished target/host/debug/hello_sat
$ aether sim --duration 3 s
[sim 0.000 s] SimSat: pa5 -> output
[sim 0.000 s] heartbeat 1
[sim 1.000 s] heartbeat 2
[sim 2.000 s] heartbeat 3
[sim 3.000 s] stopped after 3 s · 0 deadline misses
```

## What the compiler checked

Even this small program went through every analysis. Ask for the schedule report:

```sh
$ aether report schedule
Schedule report · system HelloSat · profile realtime

  task        period   deadline   wcet      response   ok
  heartbeat   1 s      100 ms     ≤ 40 us*  ≤ 40 us    yes

  * assumption: no @wcet given; using the host simulator estimate.
    Declare @wcet(...) or import measurements before flying this code.
```

The `*` matters. The compiler can prove that the task never blocks and never allocates, but it cannot know how long the code takes on your real processor. It says so, instead of pretending. You will see this pattern throughout Aether: [compiler reports](../targets/reports.md) separate what was proven from what was assumed.

## Break it on purpose

Try toggling the LED from a second task:

```aether src/main.ae fails
    task blink_fast every 100 ms deadline 10 ms priority 2
        owns led = board.pins.pa5.into_output()
    {
        led.toggle()
    }
```

```diag
error[E0702]: peripheral `board.pins.pa5` is already owned
  --> src/main.ae:14:20
   |
 8 |         owns led = board.pins.pa5.into_output()
   |                    -------------- first taken by task `heartbeat`
...
14 |         owns led = board.pins.pa5.into_output()
   |                    ^^^^^^^^^^^^^^ taken again here
   |
help: share a pin between tasks through a channel or a `shared` value,
      or give the pin to one task and send it commands
```

Hardware ownership is checked exactly like memory ownership. That is the theme of this whole guide.
