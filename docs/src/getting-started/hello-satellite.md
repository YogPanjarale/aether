# Hello, Satellite

Most languages start with "Hello, world". Aether programs usually have no screen, so ours starts with a heartbeat: a task that blinks an LED and logs a counter once a second.

## Create a project

```sh
$ aether new hello_sat
Created project `hello_sat`: hello_sat/aether.toml and hello_sat/src/main.ae
$ cd hello_sat
```

This creates:

```text
hello_sat/
├── .gitignore
├── aether.toml
└── src/
    └── main.ae
```

## The program

`src/main.ae` already holds the program:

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
Built target/host/debug/hello_sat
$ aether sim --for 3s
[70 ns] info heartbeat: heartbeat 1
[1 s] info heartbeat: heartbeat 2
[2 s] info heartbeat: heartbeat 3
[3 s] finished · 0 deadline misses · 0 faults · 0 packets received · 0 writes refused as busy
```

Each line starts with the simulated time. Running code takes simulated time too, from the simulator's cost model, which is why the first heartbeat is logged 70 ns into the first activation. `aether build` checks the program before compiling it, and `aether sim` builds it and runs it on the simulated board.

## What the compiler checked

Even this small program went through every analysis. Ask for the schedule report:

```sh
$ aether report schedule
Schedule report · system HelloSat · profile realtime

  task       prio  period  deadline  wcet    blocking  response  slack
  heartbeat  1     1 s     100 ms    ~80 ns  0         ~80 ns    ~100 ms

  utilisation 0.0 % · all deadlines met · 1 execution time estimated

  assumptions (1):
    heartbeat  no @wcet; ~80 ns measured, the longest of 10 activations in 10 s  src/main.ae:7
  (~: from the simulator's cost model, not a bound; add @wcet for a proof)
```

The `~` matters. The task has no `@wcet` (a declared worst-case execution time), so the report runs the program on the simulator and uses the longest time it saw. The compiler can prove that the task never blocks and never allocates, but it cannot know how long the code takes on your real processor. It says so, instead of pretending. You will see this pattern throughout Aether: [compiler reports](../targets/reports.md) separate what was proven from what was assumed.

## Break it on purpose

Try toggling the LED from a second task. Add this after `heartbeat`, leaving a blank line between them:

```aether src/main.ae fails
    task blink_fast every 100 ms deadline 10 ms priority 2
        owns led = board.pins.pa5.into_output()
    {
        led.toggle()
    }
```

```diag
error[E0702]: peripheral `board.pins.pa5` is already owned
  --> src/main.ae:17:20
   |
 8 |         owns led = board.pins.pa5.into_output()
   |                    -------------- first taken by task `heartbeat`
...
17 |         owns led = board.pins.pa5.into_output()
   |                    ^^^^^^^^^^^^^^ taken again by task `blink_fast`
   |
help: give the pin to one task, and send that task commands through a channel
```

Hardware ownership is checked exactly like memory ownership. That is the theme of this whole guide.
