# Sitting 29: the LLVM backend, and functions

First sitting of the LLVM row (planned as 31–39, done from 29 since M1 is two sittings ahead). Sittings 29–31 were done in one session; each has its own brief. The row is split like this:

| Sitting | Work |
| --- | --- |
| **29** | **The `aether_llvm` crate, the calling convention and how a raise unwinds; scalars, control flow, calls; `aether build`** |
| 30 | Data types with SPEC 4's layouts, places, aggregates, equality, the pure built-ins |
| 31 | Asserts, raising, cleanup blocks and drops |
| 32 | Built-in operations as calls into the runtime |
| 33 | Systems and tasks: tables for the scheduler |
| 34 | Linking with lld; `run-pass` tests |
| 35 | Stack sizes into `aether report memory` |
| 36–37 | End-to-end tests, loose ends, removing `spikes/llvm_hello` |

**Goal:** a backend behind `aether_air::backend::Backend` that compiles functions, and the decisions everything after it depends on.

**Done when:**

- **Functions compile:** scalar arithmetic, comparisons, casts, `if`, `match` on integers, loops and calls between functions.
- **`aether build <file>`** writes an object file.
- **Tests run compiled code** and check its results.

## Done

**Decided:**

- **How a raise unwinds:** every Aether function returns an `i1` that says whether it raised. The fault is recorded first with a runtime call, `aether_rt_raise(kind, value, size)`. After each call, the caller branches on the flag to its unwind edge: the cleanup block AIR gave it, or straight out, returning `true` in turn.
  - **Against LLVM exception unwinding:** it needs unwind tables, a personality function and an unwinder library in a `no_std` runtime, and it works differently on `wasm32`.
  - **For the flag:** it needs nothing, works the same everywhere, and the time a raise takes is plain to see in the code.
  - **The cost:** one branch after every call.
- **The calling convention:** `zeroext i1 @"qualified.name"(ptr %ret, params...)`.
  - **The result** is written through `%ret`, which is left out when it has no size.
  - **Parameters:** scalars go by value. Everything else goes as a pointer to a copy that the callee owns, so callees never need to copy their arguments.
  - **Names:** functions keep their qualified AIR names (`sensors.read`), which can't clash with C names or the runtime's `aether_rt_` ones.
- **Locals:** every AIR local gets a stack slot, as rustc does without optimisation. `mem2reg` turns them into registers in release builds (`default<O2>`).
- **Targets:** `SimSat` and `Host`, both the host machine. `wasm32` waits for M2, because SPEC 4's sizes (8-byte references and `Size`) are the host's.

**Built:**

- **The `aether_llvm` crate:**
  - `lib.rs`: `LlvmBackend`, `machine`, `codegen`, and the runtime declarations. Its documentation gives the whole model: code, data, calls and faults, and the runtime.
  - `func.rs`: one AIR function at a time. It compiles:
    - integer arithmetic, with signed or unsigned operations as the type says, and float arithmetic;
    - comparisons (`une` for floats' `!=`, so NaN is unequal) and bit operations;
    - `not` and float negation;
    - casts between integers, between floats, and from integers to floats;
    - `round`, `floor` and `ceil` to integers, saturating, through `llvm.round` and `llvm.fptosi.sat`;
    - `goto`, `if`, `switch` and calls.
  - **`Bool`** is a byte in memory and an `i1` in registers, so the runtime and the tests can read it.
- **`aether build [--release] [--out-dir <dir>] <file>`** writes `<dir>/<name>.o`, by default in `build/` (now in `.gitignore`).
- **`aether debug llvm <file>`** prints the unoptimised IR.
- **The backend interface's `Request`** now carries the program's name, for file names.
- **Tests:** `aether_llvm/tests/run.rs` compiles programs and runs them in LLVM's JIT (MCJIT). It stands in for `aether_rt_raise` and `aether_rt_owned_drop`, recording each call. `aether/tests/build.rs` runs `aether build`.

**Left for later:**

- **Built-in operations** (channels, pools, `Vec`, `Ring`, peripherals, `log`, `clock`, `encode`) are reported as not compilable yet, naming sitting 32. So `aether build` of the demo exits 1.
- **`round`, `floor` and `ceil`** become calls to `roundf`, `floorf` and `ceilf` on a plain x86-64 target. The test process provides them; a `no_std` runtime will have to provide them too (sitting 32 or 34).
