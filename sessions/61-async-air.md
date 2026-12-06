# Sitting 61: state machines in AIR

**Done when:** async functions and task bodies lower to AIR state machines, which the dump shows and the validator checks.

## Done

- **AIR additions:**
  - `Terminator::Suspend { resume }`;
  - `Callee::Start(f)`, which puts the arguments in the frame, and `Callee::Poll(f) -> T?`;
  - `Builtin::WaitUntil` and `Builtin::Recv(ch)`;
  - `Ty::Frame(f)`, `Function.frame: Option<Frame>`, and `Release::Async`.
- **Lowering:** each `.await` is a loop around one try. `None` or `false` suspends back to the try; a value goes on.
  - **An awaited call** gets a frame local in the caller. The interception is in `call()`, so plain calls and method calls both work.
  - **`sleep(d)`** computes `now + d` once, with an overflow check, then waits until then.
  - **`recv()`** retries `recv[ch]`.
- **Frames** (`aether_air/src/coroutine.rs`): `_0`, the parameters, awaited frames, borrowed locals, and every local live at a resume block (a backward liveness fixed point). The first version kept every local used in two blocks. Since calls end blocks, that was nearly all of them; liveness cut `settle`'s frame from 9 locals to 4.
- **Dump:** `async fn …`, `// frame: …`, `// states: …`, `suspend -> bbN`, `start[f]`, `poll[f]`, `wait_until` and `recv[ch]`.
- **Validator:**
  - `suspend` is allowed only in async functions, to a recorded state;
  - `start` and `poll` only on async functions, from async functions, with the right argument and result types.

**Fixed on the way:** a body whose value is discarded now discards its last expression's value too. A task ending in `while … bound N` gave invalid AIR, since the `Bool` went into `()`. The bug was there in M1. The test is `tests/ui/air/tail.ae`.

**Tests:** `tests/ui/air/async.ae` records a state machine with a `recv` and an awaited call.
