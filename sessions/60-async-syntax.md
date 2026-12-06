# Sitting 60: async syntax and checking

**Done when:** `async fn`, `async task` and `.await` parse and are checked, with clear errors for each misuse.

Sittings 60–64 were worked through together in one session; each brief records its part.

## Done

- **Syntax:**
  - `async fn` (top level and in `extend`);
  - `async task name ... { }` in a system (`Release::Async` in the AST);
  - `e.await` as a postfix operator (`ExprKind::Await`).

  The M1 "not supported yet" errors for all three are gone.
- **`sleep`** is a prelude function (`PreludeKind::Fn`), and `recv` a method of `ch.rx`.
- **Checking** (`aether_types`):
  - `FnSig.is_async`.
  - `.await` outside async code is `E0208`, with help for a task and for a function.
  - The operand must be a call of an async function, `sleep(d)` or `ch.rx.recv()`; anything else is `E0209`. Each of these must be awaited where it's called (`E0209`). The check marks the call under `.await`, and the call consumes the mark, for plain calls and all three method-call paths.
  - `uses await` is accepted on async functions only (`E0208`). It parses although `await` is a keyword.
- **`E0210`** (`check/asyncs.rs`): an async function that awaits itself, directly or through others, with the path.
- **Profiles:** an async task in `@profile(realtime)` is `E0190`. In a web page, `priority`, `deadline` and `@wcet` stay `E0406`.
- **Effects:** an endless loop in a browser task, with no `.await` in it, is `E0504`, "a loop that never gives the page back". Before, nothing reported it.
- `aether explain` covers `E0208`, `E0209` and `E0210`; the guide's diagnostics index lists them.

**Tests:** `tests/ui/browser/`:
- `async.ae` (pass);
- `async_errors.ae`, `async_recursion.ae`, `async_loop.ae`, `async_effect.ae` and `realtime_async.ae` (fail, blessed).

The old tests expecting "async is not supported yet" are updated.

**Decided:**
- **No future values:** an async call is awaited where it's made. This keeps every frame's size known without generic future types.
- **A loop counts as waiting** if an `.await` appears anywhere in its body (SPEC D.1 says so).
