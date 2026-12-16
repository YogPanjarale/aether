# Sitting 133: task groups

The owner asked for databases, message queues and networking to be fast, with benchmarks to show it, and then: "commit and next". Sitting 132 found that an Aether program serves only as many connections at once as it declares tasks, so its server benchmarks serve one connection. This sitting adds the guide's dynamic tasks (`performance/parallelism.md`, "Dynamic tasks"): a `TaskGroup` that starts a task per connection.

**Done when:** a native program can serve many connections at once with `TaskGroup.spawn`, the SPEC says how, tests cover it, and `bench/` measures echo and the key-value server with many connections.

## The design

```aether
async task serve
    state conns: TaskGroup<capacity = 1000> = TaskGroup.new()
{
    let Ok(listener) = tcp.listen(7311) else { return }
    loop {
        let Ok(conn) = listener.accept().await else { return }
        if not conns.spawn(echo(conn)) {
            conn.close()                       // full: the group has 1000 running
        }
    }
}

async fn echo(conn: tcp.Stream) { ... }
```

- **The type:** `TaskGroup<capacity = N>`, `N` a `Size` constant of at least 1. `TaskGroup.new()` is an empty group. Native programs only, like `HashMap`.
- **`group.spawn(f(args)) -> Bool`:** the argument is a call of an `async fn` returning `()`, written without `.await`. The call starts as a task of its own and runs alongside the one that spawned it; `spawn` returns at once. It returns false when `N` spawned tasks are still running, and then the call doesn't start (its arguments are dropped).
  - The arguments move into the new task. A type holding a reference can't be one, since the task may outlive what it borrows.
  - The guide's `spawn` returns `Err(Full(args))`; a `Bool` is simpler, and with `Copy` handles like `tcp.Stream` the caller still has what it passed. Recorded as a difference.
- **`group.len() -> Size`:** how many of its tasks are running.
- **Where the frames live:** each spawned call's frame comes from the system allocator when it starts and goes back when it ends, so a group holds at most `N` frames, each of a size known when the program is built. The guide puts them in static memory, `N` times the frame size; that needs the frame size where the group's type is laid out, which comes later.
- **Running:** the runtime polls spawned tasks in the same loop as async tasks, when they're ready or what they wait for has happened, in the order they became ready. `io_event`, `sleep` and `recv` wait as in any async task.
- **Faults:** a spawned task that raises ends; the fault is reported under the task that spawned it, "in a spawned task". If that task has no `on fault` handler, the program stops, as for any unhandled fault.
- **When the owner restarts:** its state is made again, with an empty group. Tasks the old group spawned run on until they end.

## Order of work

1. Runtime: the spawned tasks' table, `aether_rt_group_spawn`, polling and waking them, faults.
2. Types: `TaskGroup<capacity = N>`, `TaskGroup.new()`, `spawn`, `len`; the checks.
3. AIR and LLVM: `Callee::Spawn(f)`, which asks the runtime for a frame, starts the call in it and returns whether it could.
4. Tests, then the benchmarks at many connections.

## Done

- **The language (SPEC E.19):**
  - `TaskGroup<capacity = N>` and `TaskGroup.new()`; a group isn't `Copy` or `Share`.
  - `group.spawn(f(args)) -> Bool`: one call of an `async fn` returning `()`, with no references in its parameters and no `.await`. Anything else is the new `E0213`, which has an `aether explain` entry. Outside native programs it's `E1203`.
  - `group.len() -> Size`.
- **The compiler:**
  - `Ty::TaskGroup`, laid out as an 8-byte slot, the address of the runtime's record, null until the first spawn.
  - AIR's `Callee::Spawn(f)`, which the dump prints as `spawn[f]` and the validator checks, and `Builtin::GroupLen`.
  - In LLVM, `spawn` asks `aether_rt_group_spawn` for a frame, starts the call in it, and stores whether it could. When the group is full, the arguments are dropped.
- **The runtime (`spawn.rs`, Linux only):**
  - a table of spawned tasks, polled when no declared task is released;
  - waits for time, channels and sockets, with sockets found by key and no scan;
  - faults reported under the owner;
  - frames from the system allocator.
  - The simulator has stubs: `spawn` returns false and `len` is 0.
  - A first version chained the spawned tasks' wake time into `next_release` in every build. That made the browser runtime 0.5 KiB bigger, which the web demo's recorded size caught, so it's now Linux only.
- **Tests:**
  - `tests/ui/native/spawn.ae` and `tcp-group.ae` run on Linux in build tests:
    - a full group, tasks that end, and a fault ended under `on fault ignore`;
    - two connections served at once, and a third turned away.
  - `spawn_errors.ae` and `browser/spawn_profile.ae` cover the errors.
  - Full suite: 561 passed; fmt and clippy are clean, including the runtime for Linux and for the browser.
- **Benchmark:** `bench/conns` has 100 connections at once, each doing 1,000 ping-pongs of 64 bytes, in seven languages, with a client of 100 threads. `run.py` gained `--benches`.

  | Language | Time | How it serves the connections |
  | --- | --: | --- |
  | Go | 392 ms | many threads |
  | Rust | 422 ms | many threads |
  | Java | 571 ms | many threads |
  | C | 5.5 s | one thread, `epoll` |
  | Aether | 6.3 s | one thread |
  | JavaScript | 7.8 s | one thread |
  | Python | 11.6 s | one thread |

  Under WSL2 each socket read or write costs tens of microseconds of system time, so a one-thread server is bound by one core.
  - Two attempts to close the 1.2× gap to C made no difference:
    - skipping the per-step scan of spawned tasks when none waits on a timer (kept, since it's cheap);
    - dropping `EPOLLOUT` from the socket registration (reverted).
  - The likely cause is the extra `read` ending in `EAGAIN` that edge-triggered sockets need after each message.
- **Left:**
  - an event loop per core (`bind_reuse_port`), which is what would bring Aether near Go and Rust here;
  - `kv` with many connections; this was in "Done when" and isn't done;
  - waiting for a group's tasks and cancelling them;
  - groups on the board and in web pages;
  - frames in the memory report;
  - 8 bytes leak each time a group's owner restarts.
