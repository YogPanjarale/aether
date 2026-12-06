# Sitting 26: AIR design, and lowering functions

The analysis row finished at sitting 25, two sittings early, so the AIR row (planned as sittings 28–30) starts here. Sittings 26–28 were done in one session; each has its own brief. The row is split like this:

| Sitting | Work |
| --- | --- |
| **26** | **AIR's design, the `aether_air` crate, lowering of functions (expressions, statements, calls), the text dump and `aether debug air`** |
| 27 | Patterns and loops, drops and unwinding, built-in operations, systems and tasks |
| 28 | The validator, the backend interface, the demo's AIR reviewed and recorded, tests |

**Goal:** a design for AIR that every backend can start from, and lowering of plain functions into it.

**Done when:**

- **The model is written down** in the crate documentation: functions, types, places, checks, raising, drops, built-ins and systems.
- **`aether debug air <file>`** checks a program, lowers it and prints AIR.
- **The demo's plain functions** (`sensors.*`, `TelemetryFrame.empty`, `summarise`) lower and print.

## Done

**The design** (`compiler/aether_air/src/lib.rs`) follows rustc's MIR where M1 needs the same thing:

- **The module** holds every function, every data type (structs, enums, packets, and the built-in error enums) and every system.
- **A function** is a control-flow graph of basic blocks over numbered locals: `_0` is the return value, `_1 … _n` the parameters. Each block has statements and one terminator.
- **Types are representations** (SPEC 4):
  - range types become their base integer;
  - quantities become `f32` in their base unit;
  - `Duration` and `Instant` become `i64` nanoseconds;
  - `Full<T>` is `T`.
  Each local keeps its source name and type for the dump.
- **Places, operands and rvalues:**
  - A place is a local plus projections (`*`, fields, indices, variant payloads).
  - An operand copies or moves a place, or is a constant. Whether a use copies follows SPEC 9.1, except that references always copy, since passing a `&var` binding reborrows it.
- **Checks are explicit:**
  - Integer `+ - * / % << >>` and negation are `checked` operations that give `(result, failed)`, followed by an `assert` that raises `ArithmeticFault`.
  - Index and slice bounds are asserts that raise `ContractFault`.
  - Float arithmetic is never checked.
- **Durations mixed with floats** are worked out in `f64` seconds, and a `Duration` result rounds to the nearest nanosecond (SPEC 5.3). `Duration ± Duration` and `Instant` arithmetic are checked integer operations.

**Built:**

- **The `aether_air` crate:**
  - `build/mod.rs`: the module context, which maps types, data types and function ids, and the function builder, which handles locals, blocks, scopes and the jumps out of them.
  - `build/expr.rs`: literals and constants, places with auto-dereferencing, operators, casts, struct, tuple and array literals, blocks, `return`, `break` and `continue`, and assignment, including compound assignment.
  - `build/call.rs`: calls to functions and methods. Named arguments are placed by parameter. Receivers are taken by value, `&` or `&var`, as the method says, and arguments are evaluated before the receiver is borrowed (SPEC 9.2).
  - `dump.rs`: the text format. It lists the data types and systems, then each function's locals (with source names and types as comments) and blocks.
- **`aether debug air <file>`** in the driver. `//@ debug: air` works in UI tests.
- **The driver's `checked`** runs the whole check once for `report` and `debug air`.

**Decided:**

- **References copy in AIR.** SPEC 9.1 says `&var T` isn't `Copy`, but passing a `&var` binding reborrows it (SPEC 9.2), so in AIR it's just a pointer copy. The move checker has already enforced the source rules.
- **A narrowing cast** (`n as UInt8` with `n: Size range 0..=10`) is a plain `Cast`: the known interval proved it fits (SPEC 5.1).
- **Integer negation** is `checked sub(0, x)`; `-x` on a float is `neg`.

**Left:** sittings 27 and 28.
