# Sitting 17: systems and tasks

Sittings 14–16 checked every function and method body. Task bodies, and everything only tasks use, are still unknown. This sitting checks them. (The split of sittings 14–19 is in `sessions/14-function-bodies.md`.)

**Goal:** every task in a system is type-checked: its `owns`, its `state`, its body, and the channels, pools and faults it uses.

**Done when:**

- **The board (SPEC 7.1, Appendix B):**
  - `board = SimSat.take()` gives `board` the SimSat board type, whose fields are `adc1: Adc`, `uart1` and `uart2: Uart`, and `pins: Gpio`.
  - `SimSat.take()` anywhere else is `E0190`.
- **Tasks:**
  - `owns x = expr` is checked with `board` in scope, and `x` takes the type of `expr`.
  - `state x: T = expr` is checked against `T`. `expr` must be a constant expression, or a call to an associated function such as `Ring.new()`; otherwise it's `E0131`.
  - The body is checked like a function body that returns `()`. In it, `owns` and `state` names can be changed, and the system's channels and pools are in scope.
- **Channels (SPEC 7.2):**
  - `ch.tx` and `ch.rx` are the endpoints; any other field is `E0204`.
  - `send(x)` gives `()` for `drop_oldest` and `block`, and `Result<(), Full<T>>` for `reject`.
  - `try_send(x)` gives `Result<(), Full<T>>`.
  - `try_recv()` gives `T?`.
  - `drain()` can be iterated with `for`, giving `T`.
  - `take()` gives `T`.
  - **Errors:**
    - a message of the wrong type is `E0602`, in the guide's form;
    - `take()` outside a task released by that channel is `E0604`;
    - an endpoint used by two tasks is `E0601`, labelling both uses as in the guide. Since `senders = many` is not in M1, the help is different.
- **Pools (SPEC 7.3):** `p.take(init)` gives `Owned<T>?`, with `init` checked against `T`.
- **Faults (SPEC 8.3):**
  - `raise e` needs a value of an enum marked `@fault` (`E0201` otherwise), and has type `!`.
  - `r.or_raise(f)` on `Result<T, E>` gives `T`, and `f` must be a fault value.
- **`log` formats (SPEC 9.4):**
  - each `{path}` and `{path:?}` is typed, following fields from a local, a parameter or a `state` name;
  - `{path}` needs a printable type (integers, floats, `Bool`, `Char`, `Str`, quantities). Otherwise it's `E0201`, with help to use `{path:?}`;
  - any other placeholder form is `E0190`.
- **Still not checked:**
  - `{x:?}` and `==` needing `@derive(Debug)` and `@derive(Eq)`, unused values (`E0206`), and attribute placement (`E0115`): sitting 18;
  - `on fault` being required (`E0901`), effects, peripheral ownership (`E0702`), moves and borrows: sittings 20–27.
- **Output:** `aether debug types` lists each task's bindings, like a function's.
- **Tests:**
  - unit tests per rule;
  - a UI test;
  - the demo, task bodies included, has no errors.

## Done

**Built:**

- **`aether_types/src/check/system.rs`:** systems and tasks.
  - Each system's `board` item is checked first; then each task is checked with its own context: `owns` with `board` in scope, `state` against its written type, then the body.
  - Channel endpoints, their methods, `E0601`, `E0602` and `E0604`.
  - Fault values for `raise` and `or_raise`.
  - `log` format strings: each placeholder's path is rebuilt as an expression (`r.temp`) and checked like one, so unknown names and fields get the usual errors.
- **Types:** `Ty::Endpoint` (`ch.tx`, `ch.rx`) and `Ty::Drain` (what `drain()` gives, iterated with `for`).
- **`boards.SimSat`:** gained the board type `SimSat`, which `take()` gives, with the fields `adc1`, `uart1`, `uart2` and `pins`.
- **`aether debug types`:** lists each task's `owns` and bindings.

**Rules implemented:** everything listed in the brief.

- `board = SimSat.take()`, and `E0190` for `take()` anywhere else.
- `owns`, and `state` with `E0131` for an initializer that isn't a constant or an associated function call.
- Task bodies, with `owns` and `state` names changeable.
- Channels: `send`, `try_send`, `try_recv`, `drain`, `take`, with their types from the overflow policy; `E0602` in the guide's form; `E0604`; `E0601` labelling both tasks as in the guide.
- Pools: `p.take(init)`.
- `raise` and `or_raise` with fault values (`E0201` otherwise, with help to add `@fault` when it's an enum).
- `log` placeholders: printability (`E0201`, with help to use `:?`), unsupported forms (`E0190`), and an unclosed `{` (`E0102`).

**Decisions:**

- **Recorded in SPEC:**
  - **7.1:** `E0190` for `take()` elsewhere; `board`'s fields; `E0131` for `state` initializers.
  - **7.2:** a task released by `on ch.rx` uses `ch.rx` for `E0601`.
  - **8.3:** `raise` and `or_raise` need fault values (`E0201`).
  - **9.4:** placeholder errors; range types print as integers.
- **`E0601` help:** the guide suggests `senders = many`, which is not in M1, so the help says to give each task its own channel.
- **A function may `raise`.** Whether a handler exists is `E0901`, checked with effects.
- **Not done:** `board` must be the *first* system item is not checked yet. It needs nothing from types, so it goes with the other system rules in sittings 20–27.

**Tests:**

- **`aether_types/tests/check.rs`:** five new tests: tasks, the board and `state`, channels, faults, `log` formats.
- **New UI test:** `tests/ui/types/tasks.ae`, with `E0602`, `E0604`, a format error, a non-fault `raise` and `E0601`.
- **Re-recorded:** `types/ok-signatures.stdout` (the task's `owns` and bindings), and the E0001 note in `check/not-implemented.stderr` and `lex/all-literals.stderr`.
- **Demo and guide:**
  - The whole demo, task bodies included, has no errors, and every binding has its type.
  - All 190 guide code blocks ran without panics, with no new errors.

**Different from the brief:** one addition. Being released by `on ch.rx` counts as using `ch.rx` for `E0601`, which the brief didn't say.

**Left for later:**

- **Sitting 18:** `@derive(Copy, Eq, Debug)` with `E0304`, `==` needing `Eq`, `{x:?}` needing `Debug`, `get` needing `Copy`, unused values (`E0206`), and attribute placement (`E0115`, which isn't checked anywhere yet).
- **Sittings 20–27:**
  - `board` as the first system item;
  - `on fault` being required (`E0901`);
  - effects;
  - peripheral ownership (`E0702`);
  - moves and borrows.

**Time:** one sitting.
