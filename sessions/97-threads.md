# Sitting 97: parallel threads

M3's threads row, planned at 5 sittings: "Scoped threads with `Send` and `Share` checks". The owner allowed sittings to be merged. The work the row needs was done in this one sitting, so the row is closed here, and the 4 sittings saved go to the buffer (`PLAN.md`).

**Goal:** a native program can use every core, and a data race between its threads is a compile error.

**Done when:**
- a loop body can run on several threads, borrowing the caller's locals, on the simulator and on Linux;
- changing a value from several threads is `E1502`, and using what can't be shared is `E1501`;
- faults in threads are reported deterministically.

## The design

The guide's `thread.scope(|s| s.spawn(|| ...))` needs closures, and Aether has none yet (they come after M3). So this row does what the guide calls parallel iteration, as syntax rather than a library call. Each form is a scope: it ends when all its threads have.

- `par for x in 0..n { }`, and over `&xs` / `&var xs` of an array or slice;
- `par { s1; s2 }`: one thread per statement.

`Send` and `Share` aren't written as traits. The rules in SPEC E.16 decide them: channels, pools, heaps and peripherals aren't `Share`, and values can't move into the threads.

## Done

- **Syntax:** `par` is a keyword (76 now; the VS Code grammar has it). `ExprKind::For` gained `par: bool`, and `ExprKind::Par(Block)` is new. The parser, printer, visitor, resolver, type checker, moves and effects analyses and AIR lowering all handle both.
- **Type checker:**
  - **`E1506`:** `return`, `break`, `continue` or `?` leaving a `par` body, and a `let` at the top of `par { }`.
  - **`E1507`:** `.await` in a body.
  - **`E1501`:** a channel, pool, heap or peripheral from outside used in a body (by local kind, or by type: endpoints, drains, peripheral types).
  - **`E0201`:** `par for` over a value rather than a range or a borrow.
  - **`E1203`:** `par` in a program whose system isn't native.
- **Effects:** `E1507` when a body has `hw`, `block` or `alloc`. It points at the operation, or at the call that leads to it.
- **Moves and borrows:**
  - **`E1501`:** moving a value from outside into the threads.
  - **`E1502`,** by recording every access to an outer place through the borrow checker's `access` hook. In `par for` any write (assignment, `&var`, a `&var self` method) is an error, with "body runs on many threads" at `par for`. In `par { }`, it's a write in one statement to what another statement uses, with the other use as the secondary label.
- **AIR** (`aether_air/src/build/par.rs`):
  - **The body is outlined** into `<fn>.parN(env: &Env, i: usize)`. `Env` is a tuple of `&var` borrows of each captured local, `self`, or task `owns`/`state` field, with the range start or collection first.
  - **`Builtin::Par(FnId)`** calls it, with an unwind edge.
  - **Ranges** count `hi - lo` in 64 bits, so `Int8` ranges and the like don't overflow.
  - **`par { }`** switches on `i`.
- **LLVM:** `aether_rt_par(n, body, env) -> u8` is called with the body's function pointer. When a program uses `par`, the simulator's cycle count is added atomically (`atomicrmw add monotonic`).
- **Linux builds no longer count cycles at all** (`codegen_for`, `counts_cycles`), since only the simulator's clock comes from them. With 8 threads all adding to one counter, a test program took 49 s. Without the counter it takes 2.1 s, at 6m37s → 15 s of CPU time (debug build, 16 cores, by hand; not a benchmark).
- **Runtime** (`runtime/aether_rt/src/par.rs`):
  - **Scheduling:** on `sim` and `os`, `std::thread::scope` with one thread per core at most, the caller's included. Workers take indices from an atomic counter.
  - **Faults:** a thread-local slot catches each worker's fault (`aether_rt_raise` checks it), and the lowest index's fault is raised in the caller after the join.
  - **Ticks:** `aether_rt_tick` returns 0 in workers.
  - **Log lines:** they take a spin lock from `log_begin` to `log_end`.
  - **Elsewhere:** a plain loop, which isn't reachable today because of `E1203`.
- **Tests:**
  - **UI tests:**
    - `native/par` (run): `&var` slices, per-slot results, `par { }` with a nested `par for`, a `&var self` method, and a fault from indices 3, 5 and 6 raising index 3's;
    - `native/par-mistakes`;
    - `native/par-races`;
    - `native/par-profile`.
  - **Build test:** `par_runs_on_threads_on_the_simulator_and_linux` runs `compiler/aether/tests/par.ae` on the simulator and three times on Linux. It checks the sums, and that every thread's log line arrives whole.
  - **Runtime unit tests:** every index runs once; the lowest fault is kept.
- **Docs:** SPEC E.16, the keyword list, and the error table (`E1501`, `E1502`, `E1506`, `E1507`, and `E1203` widened). `aether explain` covers the four new codes. The guide's diagnostics table lists `E1506` and `E1507`. PLAN has its check-in, and the threads row is now 1 sitting with the buffer at 9.
- **Re-recorded:** the web demo's sizes, which went down 0.1 KiB.

## Decided

- **`par` syntax rather than `thread.scope`**, because the language has no closures. `thread.scope`, `spawn`, `par_iter` and `par_fold` wait for closures after M3.
- **Fault order:** every index runs even if one faults. The lowest index's fault wins, so output doesn't depend on timing.
- **Arrays are whole for `par { }` conflicts,** as for borrows (SPEC 9.2): `a = xs[0]` and `xs[1] = 7` in two statements conflict.
- **The simulator counts all threads' work as one core's,** so simulated time stays deterministic.
- **Logging is allowed in bodies;** lines stay whole, in any order.

## Not done

- `ThreadPool` in a system, multi-core async executors, `Atomic<T>` and the `sync` package (guide, "Threads and parallelism").
- `par for` over `List` and `HashMap`. Their reads go through runtime calls that are safe, but haven't been checked from threads.
- An example program in `examples/native/` that uses `par`. The build test's program is the nearest thing.
- The guide's own chapter on parallelism still shows `thread.scope` and `par_iter`. It's the design reference, and SPEC E.16 says what exists.
