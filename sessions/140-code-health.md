# Sitting 140: code health

The owner asked for a pass over the code for unhealthy things that could slip through: not new features, but places where a mistake is waiting to happen.

## Done

- **The survey:**
  - Clean: there are no `todo!`, `unimplemented!`, `dbg!` or TODO/FIXME markers, and no ignored tests.
  - Every lint allowance was read. Most are `too_many_arguments` or `type_complexity`, which are harmless. The six `mut_from_ref` ones are the runtime's accessors to global state. All but one were used safely; `events.rs` was not (below).
- **Fuzzing:** a throwaway script took every `.ae` file in `tests/ui` and `examples`, and mutated it: cut it short, deleted, duplicated or swapped lines, deleted characters, and replaced words.
  - **Front end:** 11,280 mutants through `check`, `query symbols`, `fmt`, `query hover` and `query complete`. There were no panics and no hangs.
  - **Back end:** about 8,500 mutants per pass. The 1,500 to 1,600 of them that pass `check` went through `aether debug llvm`, which runs AIR lowering, its validator and LLVM code generation. One crash.
- **The crash, fixed:**
  - **The trigger:** a function outside `extend`, `impl` and `trait` that takes `self`, as in `fn twice(&var self) -> Int32 { self.read() * 2 }`.
  - **Why it got through:** it passed `check`, because `self` had no type, and an untyped value silences the errors that use it. Code generation then hit `unreachable!` (`Mul` on `()`).
  - **The fix:** the resolver now rejects the parameter with E0111.
  - **Test:** `tests/ui/resolve/self-outside-methods.ae`.
- **Two more holes in `check`, fixed:** further passes turned up two other cases where `check` gave a value the error type without reporting anything. The error type then silenced everything that used it, and code generation crashed (`len of ()`, and a `{}` where an integer was expected).
  - **A known name that isn't a variant in a pattern** (`let Frame(var f) = x else ...`, with `Frame` a struct). The resolver accepts any global value there, and the type checker assumed the resolver had reported it. It's now `E0202`, "`Frame` is not a variant".
  - **A module, system, device or board used as a value** (`var running = tcp`). It's now `E0201`, "`tcp` is a module, not a value".
  - Test: `tests/ui/types/not-values.ae`.
- **E0605, promised by SPEC 7.1 but never checked:** a deadline longer than the period, or than a channel-released task's minimum interval, was accepted. The schedule analysis now reports it at the `deadline`, with the largest allowed value as help. Found by the agent writing the Aether course chapter. Test: `tests/ui/m1/e0605-deadline-past-period.ae`.
- **Undefined behaviour in the event loop, fixed** (`runtime/aether_rt/src/events.rs`):
  - **What was wrong:** `step`, `start`, `poll` and `start_async` held the `&'static mut Sched` from `sched()` across calls into compiled code: a task's body, `poll`, `setup` and `init`. That code calls back into the runtime (`overdue` at each loop iteration, `wait_signal`, channels), which takes a second `&mut Sched` and writes through it.
  - **Why it mattered:** two live `&mut` to the same value is undefined behaviour in Rust. LLVM is told that the first one is the only way to that memory for the whole call. Nothing miscompiled yet, because the caller didn't reread what the callee wrote, but the next edit to `poll` could have made it a real bug.
  - **The fix:** the four functions take the state again after each call. `sched()`'s comment states the rule. `spawn.rs` already did this.
- Full suite 590 passed; fmt and clippy are clean; the `os`, release and browser runtimes build.

## Left

- **The fuzz script** is in the session's scratch space, not the repository. Making it a test (`cargo test -p aether --test fuzz`, with a fixed seed and a small count) would keep this class of bug from coming back.
- **Fuzzing the runtime:** running the mutants that build, on the simulator, wasn't done.
- **Other findings from writing the course chapter, not changed:**
  - A `for` variable over `0..4` has its type's full range, not `0..4`, so passing it where `UInt8 range 0..19` is wanted is E0802. A `let` of a plain type also loses the interval.
  - `p.1` on a tuple is a syntax error.
  - `aether debug ...` isn't in `--help`.
  - These are language decisions to make, not slips.
- **`unwrap` and `expect` in the compiler** (about 240) weren't read one by one. The fuzzing is the evidence that the reachable ones hold.
