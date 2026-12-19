# Native servers and concurrency

::: objectives
- build and run a native program for Linux, and know how it's scheduled;
- write async tasks and async functions, and know the rules for `.await`;
- read and write files with `io.fs`, and know `Pending` from `Durable`;
- write TCP and WebSocket servers, and serve many clients with a `TaskGroup`;
- run work on several threads with `par` and `thread.scope`, and read the race errors;
- spread a server over cores with `ThreadPerCore`, `PerCore` channels and reply slots;
- follow the key-value store and the ground station.
:::

## A native program

`@profile(native)` makes a program for Linux. `aether build` links it with the operating-system runtime into an executable; `aether sim` still runs it on the simulator, on simulated time:

@run 09/hello.ae

An `async task` with no release clause runs once, from the start. On Linux the times are real: here the first line came 0.9 ms after the program started. Times like this vary from run to run.

@fig event-loop A native program on Linux: one thread, one event loop, waiting in `epoll_wait` when nothing is ready.

On Linux, one thread runs every task. Released real-time tasks run one at a time, *to completion*: nothing preempts them. The schedule report's analysis assumes preemption, so for a native program it's advice, not a check. The operating system can also delay the whole process. Between releases the program waits in `epoll_wait`, on a timer set for the next release.

## Async tasks

An async task runs in the background, when no periodic task is ready. It can *wait*, with `.await`, and other tasks run meanwhile. `recv().await` waits for a message:

@run 09/async-recv.ae

The same program gives the same lines in the simulator and on Linux, with simulated and real times.

An `async fn` can wait too. A call of one must be awaited, from async code:

@run 09/async-fn.ae

(`a`'s messages start with `a:` because the message says so; the task's name comes before it.) Between `a`'s rounds, `b` woke at 50 ms.

### The rules

A call of an async function without `.await` is refused; there are no future values to keep:

@run 09/async-not-awaited.ae

`.await` only works in async code:

@run 09/await-outside.ae

An async function can't await itself. Its state lives inside its caller's, and a frame can't contain itself:

@run 09/async-recursion.ae

An async task has no priority or deadline: it runs when nothing else is ready, so nothing could promise one:

@run 09/async-priority.ae

Async tasks are for native programs and web pages, not the real-time profile:

@run 09/async-realtime.ae

Chapter 3 showed the last rule: a loop in an async task must wait (`E0504`), so the others get a turn.

### Async frames

@fig async-frame An async function compiles to a state machine. Its frame is part of its caller's, and the task's whole frame is static memory.

Each async task's frame, with the frames of the async functions it awaits, is static memory of a size known when the program is built. The memory report shows it:

@run 09/async-memory.ae

## Files

`io.fs` opens, writes, reads and closes files. Every operation is async:

@run 09/files.ae

Errors are values: opening a file that isn't there gives `Err(NotFound)`.

### Durable writes

A write returns when the operating system has the bytes, which may be only in its cache: a power cut could lose them. `append` returns a `Pending` write; `sync().await` makes it `Durable`. Chapter 6 showed the check that keeps the two apart (`E1505`), and how `report assumptions` lists any write counted as durable without a sync.

## TCP

`net.tcp` gives listeners and streams. An echo server, one connection at a time:

@run 09/tcp-echo.ae

On the simulator there are no sockets, so `listen` fails. On Linux, `nc` sent a line, and the server echoed it back (the `hello` and `again` lines are `nc`'s output). A client connects with `tcp.connect`:

@run 09/tcp-client.ae

### Many connections: TaskGroup

One connection at a time means a slow client holds up the rest. A `TaskGroup` starts an async call as a task of its own, up to its capacity. `spawn` returns `false` when the group is full:

@run 09/spawn.ae

Three clients connect; two are served, and the third is turned away, because the group has room for two. Nothing waits for a spawned task, so a spawned call can't return a value:

@run 09/spawn-value.ae

### WebSockets

`net.ws_server` turns an accepted TCP connection into a WebSocket. This server greets each client and sends every message back. The client is a few lines of JavaScript run with Node:

@code 09/ws-echo/client.mjs

@run 09/ws-echo/ws-echo.ae

## A key-value store

`examples/native/kv` in the repository is a small key-value store that speaks the Redis protocol, so `redis-cli` can talk to it. It keeps keys and values in fixed-size records in a `HashMap`, in a heap of 256 KiB with `exhausted = error`, so a full store answers with an error instead of failing. The system is short:

@code 09/kv/kv.ae 199-277

The rest of the file, before the system, parses the protocol: `parse` finds a command's arguments in the read buffer, and `run` carries it out on the map. Run against `redis-cli`:

@out 09/kv/kv

`EXISTS greeting nope` gets an error, because this store's `EXISTS` takes one key. `GET` of a deleted key prints an empty line, `redis-cli`'s way of showing a nil reply.

## Threads: par

Async tasks share one thread. For work that needs more than one processor, `par for` runs its body for each element, on several threads at once:

@run 09/par-for.ae

`par for x in &var xs` gives each thread its own element to change. That's the only way a `par` body may change something from outside:

@fig par `par for` shares the indices among threads. Each thread may change only its own element.

Adding to one variable from every thread is a data race, and refused:

@run 09/par-race.ae

The fix the help suggests: each thread works on its own element, and the results are combined after `par`:

@run 09/par-fixed.ae

`par { }` runs each statement on a thread of its own:

@run 09/par-block.ae

(The simulator charges 100 ms for summing a million numbers, by its cost model; the Linux program took a few milliseconds.) A `par` body runs to its end without giving way, so it can't wait, use channels, block, allocate or use hardware:

@pair 09/par-await.ae 09/par-channel.ae

Threads need an operating system:

@run 09/par-realtime.ae

### Scoped threads

`thread.scope` starts threads with closures. They may borrow from outside the scope, and the scope returns when every thread has finished, so the borrows can't outlive what they borrow:

@run 09/scope.ae

Two threads changing one variable is a race here too:

@run 09/scope-race.ae

## Cores

Async tasks share one event loop, on one core. A server that should use every core declares an executor, `ThreadPerCore`, and marks the async tasks that run on each core with `@executor`. Each core runs its own copy of those tasks. Each core is a separate *process*, forked before the tasks start, so cores share nothing; `PerCore` channels, one per core in shared memory, carry plain data between them:

@run 09/cores.ae

Each core sends to the next, round a ring of three. The simulator runs one core, so there core 0 sends to itself. On Linux the three lines come from three processes, sorted here by time.

@fig cores Three cores, each a process with its own copy of everything, and a channel per core in memory mapped before the fork.

A plain channel can't join tasks on different cores:

@run 09/executor-channel.ae

Items between cores are copied, so they must be plain data, with no addresses in them:

@run 09/percore-text.ae

### Asking another core

A request to another core often needs an answer. *Reply slots* do that: the asker reserves a ticket, sends it with the request, and awaits the answer; the core that serves the request puts the answer in the asker's slot:

@run 09/replies.ae

Each core asks for 2² and 3², and the key decides which core answers.

::: planned Executors and channels
Work stealing, executors in the memory report, and plain channels in a system with an executor aren't in compiler 0.0.1.
:::

## The ground station

`examples/native/ground` receives the simulated satellite's downlink, as a radio would give it: raw bytes, from the simulator's `--link` port. It finds each CCSDS packet in the byte stream, decodes it with the satellite's own `Housekeeping` declaration, keeps every packet in an archive file, synced to disk, and serves a web page (chapter 10). The satellite's packet comes from the OBC project, through `[dependencies]`:

@code 09/ground/aether.toml

@fig ground The ground station between the simulated satellite and the dashboard page.

Its system has three async tasks, `downlink`, `serve` and `forward`, joined by these channels:

@code 09/ground/src/main.ae 176-186

A packet counts as stored only after a sync has put it on disk. `stored` takes an `fs.Durable`, which only a sync gives (chapter 6):

@code 09/ground/src/main.ae 138-143

Run together for a few seconds, the satellite on the simulator and the ground station on Linux:

@code 09/ground.cmds
@out 09/ground

The ground station started before the satellite's link was up, was refused, and tried again a second later. Then each packet was decoded and stored; the archive holds four packets of 16 bytes. (The `grep` hides the simulator's own `ground` lines.)

## Common mistakes

::: mistake Forgetting `.await`
`E0209`. An async call is only a call with `.await` after it.
:::

::: mistake Expecting the schedule analysis to hold on Linux
Linux doesn't preempt activations in this runtime, and the operating system can delay the process. Treat the report as advice for native programs.
:::

::: mistake Sharing a counter between threads
`E1502`. Give each thread its own element or variable, and combine afterwards.
:::

::: mistake A plain channel with an executor
`E0407`. Use `PerCore<Channel<...>>`, with plain data in it.
:::

## Summary

- Native programs run on Linux on one thread and an `epoll` event loop; `aether sim` runs them on simulated time.
- Async tasks and functions wait with `.await`; their frames are static memory.
- `io.fs`, `net.tcp` and `net.ws_server` are async; `TaskGroup` serves many connections.
- `par` and `thread.scope` use several threads, with races refused at compile time.
- `ThreadPerCore` runs a process per core; `PerCore` channels and reply slots join them.

## Exercises

1. Write an async task that counts down 3, 2, 1 at 100 ms intervals, then prints `lift-off`. Run it on the simulator and on Linux.
2. Fix `scope-race.ae` so that it prints 3.
3. Change the echo server to answer in capital letters. Test it with `nc`.
4. Multiply eight readings by 100 with `par for`, then sum them.

## Solutions

**1.**

@run 09/ex1-countdown.ae

**2.** One variable per thread, added after the scope:

@run 09/ex2-scope-fixed.ae

**3.** `for b in &var buf[0..n]` changes each received byte in place:

@run 09/ex3-shout.ae

**4.**

@run 09/ex4-par-scale.ae
