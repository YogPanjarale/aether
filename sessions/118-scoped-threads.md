# Sitting 118: scoped threads

The 0.0.x row, sitting 4 of about 9.

**Goal:** the guide's `thread.scope` and `spawn` on native programs. Threads may borrow the caller's variables, and get their own copy of a loop's variable. Races are compile errors, as for `par`.

**Done when:**
- a scope with spawned threads runs on the simulator and on Linux;
- races between threads, and between a thread and the scope's closure, are errors;
- a thread can't use channels, block or allocate;
- `cargo test` passes.

## Done

- **Names and types:**
  - `thread` is a prelude service, like `log`, with one function, `scope`.
  - `Ty::Scope` (shown `thread.Scope`) is the type of `s`, and has one method, `spawn`. It's 8 bytes, the runtime's handle, and it's neither `Copy` nor `Share`.
- **Checker (`aether_types/src/check/threads.rs`, new):**
  - **The calls:** `thread.scope(f)` and `s.spawn(f)` take a closure written in the call (`E0202`), typed `&fn(thread.Scope)` and `&fn()`. `thread.scope` is `E1203` outside native programs; `par_profile` now takes the name to report.
  - **Copies:** a spawned closure's uses of locals declared inside the scope's closure are copies, which must be `Copy` (`E1501`), and using `s` in a thread is `E1501`.
  - **`Share`:** `par_shares` became `shared_names`, used for `par` bodies and spawned closures alike ("`c` can't be used from a spawned thread").
- **Races (`moves.rs`):**
  - **Threads:** `thread.scope` is checked like `par { }`. A `Par` now has the scope's spawns: thread 0 is the scope's closure, and each `spawn` gets its own number while its closure is walked. A spawn inside a loop, or inside a closure other than the scope's, is marked as spawning more than once.
  - **What's reported:**
    - a place one thread changes while another uses it;
    - a place a many-times thread changes, labelled "this spawns a thread more than once";
    - a thread changing its copy ("a spawned thread can't change `n`, which it copies").
- **Effects (`effects.rs`):** a spawned closure's body gets `par`'s `E1507` checks. `par_effects` takes who and what it's around, so the message says "a spawned thread can't allocate". The `par` messages are unchanged.
- **AIR:**
  - **Builtins:** `Builtin::ThreadScope` (`(fn(usize)) -> ()`, can raise) and `Builtin::Spawn(FnId)` (`(usize, fn()) -> ()`), with their dump and validator.
  - **Closures:** `closure_as` takes a role. The scope's closure tells its body's function, and closures inside it, where the scope is. A spawned closure's environment holds copies, not borrows, of what's declared there; `ParEnv` knows which slots are copies.
- **LLVM:** `aether_rt_scope(code, env) -> u8`, and `aether_rt_spawn(scope, code, env, size)`, where `size` is the environment tuple's size, from the closure function's first parameter. A program with a scope counts as using threads, as one with `par` does.
- **Runtime (`par.rs`):** these exist only for the simulator and Linux.
  - **`aether_rt_scope`** calls the scope's closure with a handle to a list of spawned closures. If the closure raised, it returns 1. Otherwise it runs the list through `aether_rt_par`, so faults, log locking and worker ticks behave as for `par`.
  - **`aether_rt_spawn`** copies the environment into a 16-byte-aligned buffer.
  - **Test:** a runtime test spawns four closures with copied values.
- **Tests:**
  - **Run:** `tests/ui/native/thread-scope.ae` covers two results, two fields of one struct, a copied `let`, a chain in a thread, and a fault from threads spawned in a loop, with a restart.
  - **Errors:**
    - `thread-scope-races.ae` has five races and an allocation;
    - `thread-scope-mistakes.ae` has a channel, `s` in a thread, a copied struct that isn't `Copy`, and closures not written in the call;
    - `thread-scope-profile.ae` has `E1203`.
  - **Linux:** `thread_scope_runs_on_threads_on_the_simulator_and_linux` in `build.rs` runs `tests/scope.ae` on the simulator, then three times as a Linux program. It checks four stride sums and four logged copies of `k`.
- **Docs:**
  - **SPEC:** new F.11, the error-code rows, and E.16's "Not yet".
  - **The guide (`performance/parallelism.md`):** examples that run, and a TODO box for `iter_var().zip`, threads returning values and nested spawns.
  - **`README.md`:** scoped threads are under what works and off the TODO list.
  - **PLAN:** the check-in, and the row now counts about 9 sittings.

## Decided

- **Threads start when the scope's closure returns,** queued until then. Starting each at `spawn` would need the environment to outlive the scope's closure's frame, and nothing would show the difference: threads can't use channels or block, so they can't wait on each other or on the scope. It reuses `aether_rt_par` whole. SPEC says when they start isn't defined.
- **Copy what's declared inside the scope, borrow what's outside.** A loop's variable changes while threads that borrowed it would still read it. What's declared outside the scope outlives every thread.
- **Races use `par { }`'s check, not borrows.** Two threads writing one variable aren't a borrow conflict in the moves pass, since each `spawn` call ends; as threads, they are.
- **If the scope's closure raises, its threads don't run.** The fault is raised at once, and the queue is dropped.

## Not done

- **Not built:**
  - a thread returning a value;
  - spawning from a thread;
  - per-element `&var` borrows for threads (`iter_var().zip(...)`);
  - `ThreadPool`.
- **Stack:** a spawned thread's stack isn't counted in the task's, as for `par`, since the runtime calls it.
