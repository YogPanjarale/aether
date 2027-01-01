# Threads and parallelism

A database that answers a million requests a second, or a game that simulates ten thousand entities in a frame, has to use every core. On the `native` profile Aether provides threads, parallel iteration, multi-core async executors, atomics and lock-free structures. Ownership does for them what it does everywhere else: **a data race is a compile error.**

:::planned Partly available
Built for native programs: `par for` over ranges, arrays and slices, `par { }`, `thread.scope`, a `ThreadPerCore` executor on Linux (each core is a process of its own) with channels between cores, and `TaskGroup`, whose `spawn` returns a `Bool` (`SPEC.md` E.16, E.19–E.22 and F.11). `Send` and `Share` can't be written in programs, and `par_iter`, `par_fold`, `ThreadPool`, work stealing, `Atomic`, the `sync` package and `aether test --explore` aren't built.
:::

## `Send` and `Share`

Two marker traits decide what may cross between threads. The compiler implements them automatically from a type's fields:

| Trait | Means | Not implemented by |
| --- | --- | --- |
| `Send` | Ownership can move to another thread | Thread-local handles, non-atomic reference counts |
| `Share` | `&T` can be used from several threads at once | Types with unsynchronised interior mutation |

```aether fails
let counts = HashMap<Text, UInt64>.new_in(main)
par for line in lines {
    counts.entry(line.word()).add(1)      // every worker mutates one map
}
```

```diag
error[E1502]: `counts` is mutated from several threads at once
  --> src/wordcount.ae:3:5
   |
 2 | par for line in lines {
   | ------- body runs on many threads
 3 |     counts.entry(line.word()).add(1)
   |     ^^^^^^ needs `&var counts`, which only one thread may hold
   |
help: give each worker its own map and merge them with `par_fold`,
      or use `ConcurrentMap` from `sync`
```

The fix the compiler suggests is also the fast one:

```aether
let counts = lines.par_iter()
    .par_fold(|| HashMap.new_in(main), |m, line| { m.entry(line.word()).add(1); m })
    .reduce(|a, b| a.merge(b))
```

## Scoped threads

`thread.scope` runs threads that may borrow from the enclosing stack frame, because the scope does not end until they have all finished:

```aether
fn checksums(a: &Shard, b: &Shard) -> (UInt64, UInt64) {
    var (x, y) = (0, 0)
    thread.scope(|s| {
        s.spawn(|| { x = a.checksum() })        // each thread borrows one shard and one result
        s.spawn(|| { y = b.checksum() })
    })
    (x, y)
}
```

A thread borrows what's declared outside the scope, and gets its own copy of what's declared inside it, such as a loop's variable:

```aether
thread.scope(|s| {
    for k in 0..4 {
        s.spawn(|| { log.info("thread {k}") })
    }
})
```

The compiler checks the threads as it checks `par`: two threads can't both change `x`, and a thread spawned in a loop can't change anything shared.

:::planned TODO: not in the compiler yet
Giving each thread one element of a list to change, with `shards.iter().zip(sums.iter_var())`, isn't built yet; `par for x in &var xs` does that today. Neither are a thread returning a value or spawning from a thread. `SPEC.md` F.11 has what's built.
:::

## Parallel iteration

`par for` and `par_iter()` split work across a thread pool. Work stealing balances uneven items, and the borrow rules above ensure the body is safe to run in parallel:

```aether
par for e in world.query<(&var Position, &Velocity)>() {
    e.0 += e.1 * dt
}
```

The thread pool is declared once in the system, with its threads pinned to cores or not as you choose:

```aether
system Engine {
    threads compute: ThreadPool<count = cores - 2, pin = true>
    ...
}
```

## Async on many cores

For servers, the async executor runs across cores. Two designs are built in, and a system picks one per executor:

| Executor | How it works | Best for |
| --- | --- | --- |
| `WorkStealing<threads = n>` | Tasks move to whichever core is idle | Mixed workloads, many independent requests |
| `ThreadPerCore<cores = n>` | One executor per core; data is partitioned (sharded) and tasks never move | Databases and brokers that want no locks and no cache-line sharing |

```aether
@profile(native)
system KvServer {
    executor shards: ThreadPerCore<cores = all>
    heap main: Heap<limit = 24 GiB, exhausted = raise>

    @executor(shards)
    async task serve {
        ...
    }
}
```

With `ThreadPerCore`, each shard owns its data, and shards talk through bounded cross-core channels, so most of a server's code needs no locks at all. This is the design used by ScyllaDB's Seastar framework and by several high-performance brokers, and the [Redis-like store](../databases/kv-store.md) uses it.

### Dynamic tasks

Embedded systems declare every task up front. A server needs one task per connection. A `TaskGroup` spawns tasks dynamically, with a capacity, so the number of live connections is bounded like everything else:

```aether
state conns: TaskGroup<capacity = 100_000> = TaskGroup.new()

loop {
    let stream = listener.accept().await?
    match conns.spawn(handle_connection(stream)) {
        Ok(()) => {}
        Err(Full(stream)) => stream.reject_busy().await     // backpressure, not collapse
    }
}
```

Every spawned future has a size known at compile time, so the group's memory is `capacity` times that size, and it appears in the memory report.

## Atomics and lock-free structures

```aether
@align(64)
struct Stats {
    requests: Atomic<UInt64>
    bytes_out: Atomic<UInt64>
}

stats.requests.fetch_add(1, .Relaxed)
if ready.load(.Acquire) { ... }
```

Orderings (`.Relaxed`, `.Acquire`, `.Release`, `.AcqRel`, `.SeqCst`) follow the C++ memory model, which every major compiler and CPU implements. The `sync` package provides the structures most programs want instead of raw atomics: bounded SPSC and MPMC queues, `ConcurrentMap`, epoch-based reclamation for lock-free readers, `Mutex<T>`, `RwLock<T>` and `Once<T>`.

`Mutex` and `RwLock` block, so they carry the `block` effect and cannot be used from real-time tasks; real-time code keeps using [`shared` values](../concurrency/shared-state.md) with priority ceilings.

## Testing concurrent code

`aether test --explore` runs a test under a scheduler that tries many interleavings of its threads and atomic operations, and reports the first that fails together with the schedule that produced it. It is slow, so it is meant for the small core of lock-free code, not for whole programs.

:::design Where this comes from
`Send` and `Share` are Rust's `Send` and `Sync` under clearer names; scoped threads and work-stealing iterators come from Rust's standard library and Rayon; thread-per-core comes from Seastar. Aether's additions are bounded `TaskGroup`s, executors declared in the system so they appear in reports, and the effect rules that keep blocking locks out of real-time code.
:::
