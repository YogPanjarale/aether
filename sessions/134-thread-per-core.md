# Sitting 134: a loop per core

After sitting 133 the owner asked to close the gaps the benchmarks showed ("sure go over gap"). The largest was serving many connections: an Aether server runs on one event loop, so in `bench/conns` it took 6.3 s where the servers on many threads took about 0.4 to 0.6 s. Under WSL2 each socket read and write costs tens of microseconds, so a server on one core is bound by it.

**Done when:** a native program can run its async tasks on every core, the SPEC says how, tests cover it, and `bench/conns` measures it.

## The design

The guide's `ThreadPerCore` executor (`performance/parallelism.md`, "Async on many cores", and the key-value store in `databases/kv-store.md`):

```aether
executor cores: ThreadPerCore<cores = all>

@executor(cores)
async task serve { ... tcp.listen_reuse_port(7000) ... }
```

- Tasks marked `@executor(cores)` run on every core, each with its own state; others run on the first core.
- **Processes, not threads.** Compiled code keeps tasks' state, heaps and the runtime's records in globals. Threads would need all of them per thread, which also breaks `par` and `thread.scope`, whose threads read the same globals. A process per core gives the guide's shared-nothing cores with no change to how globals are reached. Recorded as a difference.
- Since cores share nothing, a system with an executor has no channels or pools for now. The guide's channels between cores come later.
- `tcp.listen_reuse_port` (the guide's `bind_reuse_port`) sets `SO_REUSEPORT`, so each core listens on the port and Linux spreads connections.

## Done

- **The language (SPEC E.20):**
  - `executor name: ThreadPerCore<cores = N | all>` in a native system, at most one. `executor` is a keyword only there.
  - `@executor(name)` on async tasks.
  - `tcp.listen_reuse_port(port)` in `net.tcp`.
  - `E0407` covers a second executor, a bad type or core count, a bad or unknown `@executor`, `@executor` on a periodic task, and channels or pools beside an executor. It has an `aether explain` entry. Executors in other profiles are `E1203`.
- **The compiler:** the parser, the resolver (which skips the executor's type), the checks in `attrs.rs` with `executor_cores`, and the `aether dump types` line. AIR's `System.cores` and `Task.every_core` go into new fields at the end of the runtime's system and task records.
- **The runtime (`cores.rs`, Linux only):**
  - forks a process per extra core before any task starts; on the other cores, the task table holds only the `@executor` tasks;
  - core 0 watches SIGCHLD and passes SIGINT and SIGTERM on, with one `stopped by` line;
  - a failed core stops the rest; core 0 waits for the others when its tasks end;
  - each other core asks Linux for SIGTERM if core 0 dies.
- **Tests:**
  - `tests/ui/native/cores.ae` runs on Linux in a build test: three processes, 30 connections echoed, the first core's task run once, and one SIGINT that stops all of them with exit 130.
  - `executor_errors.ae` and `browser/executor_profile.ae` cover the errors.
  - A two-core program whose tasks fault exits 1 and leaves no process behind; I checked this by hand.
  - Full suite: 565 passed. fmt and clippy are clean, including the runtime for Linux and for the browser.
- **Benchmarks:**
  - The Aether and C `conns` servers use every core: Aether with the executor, C with a thread per core, each with `SO_REUSEPORT` and `epoll`.
  - They run until stopped. `run.py` starts each server in a process group of its own and sends it SIGINT once the client is done.
  - GNU `time` gives only the largest single process, so `run.py` also adds up the server's processes every 10 ms and keeps the larger figure.
  - `conns`, 15 runs: Aether 617 ms (it was 6.3 s), C 676 ms, Rust 459, Go 409, Java 591, Node 8.1 s, Python 11.5 s. Memory: Aether 21.8 MiB across 16 processes, C 1.9 MiB.
  - The other benchmarks ran about 3–5% slower than in sitting 133, every language alike, which is within this machine's run-to-run noise.
- **Decided:** processes rather than threads, and no channels or pools beside an executor yet. Both are recorded in the SPEC as differences from the guide or as not yet.
- **Left:**
  - channels between cores (shared memory between the processes), and `core.id()`;
  - `kv` with many connections, sharded by key as in the guide's store;
  - executors in the memory report;
  - Aether's per-core memory (about 1.4 MiB per process), which could shrink.
