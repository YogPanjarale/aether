# Sitting 13: constant evaluation

**Goal:** every constant in a program has a value. The type checker, the memory report and the schedule analysis all need these: array lengths, capacities, range bounds, `const` items, enum discriminants, task periods and priorities, and attribute values.

**Done when:**

- **The evaluator** (`aether_types/src/consts.rs`) computes constant expressions as SPEC 3.2 defines them:
  - literals (integers, floats, quantities, Booleans), and other constants, in any order;
  - arithmetic, comparison and boolean operators, and `as` between numeric types;
  - `P.WIRE_SIZE` and `P.DATA_SIZE` of a packet.
  - Values are integers, floats, Booleans and quantities. A quantity is kept in its base unit, and a `Duration` can be read as exact nanoseconds.
- **Types follow SPEC 5:**
  - An integer literal takes the type its context expects, and is `Int` otherwise.
  - Operands must have the same type (`E0201`).
  - Quantity rules: same-kind `+`/`-`; `Celsius - Celsius` gives `TempDelta`; `Celsius + Celsius` is `E0203`; scaling by a float.
  - Casts follow SPEC 5.1 (`E0205` for a cast that could lose a value).
- **Errors:**
  - a value that doesn't fit its type (`E0102`), or its range type (`E0802`);
  - division by zero, or anything that isn't a constant expression (`E0131`);
  - a constant that refers to itself (`E0116`, now "a type alias or constant refers to itself");
  - a false `comptime assert` (`E0130`), and a `comptime assert` that isn't `Bool` (`E0201`).
- **Where constants are evaluated:**
  - **`const` items.** A constant without a written type gets its type from its value.
  - **Constants inside types.** Array lengths and capacities are `Size`; range bounds have the range's base type. Their values replace the expressions in every lowered type. A capacity of 0 is `E0102`, and so is a range whose low bound is above its high bound.
  - **Enum discriminants.** They count up from the previous value, and with `@repr(T)` must fit `T` (`E0102`).
  - **Task headers.** `every`, `deadline` and `min_interval` are `Duration` constants, and `priority` is a `UInt8` constant.
  - **Attributes:**
    - `@wcet` is a `Duration`;
    - `@budget` parts are `Bytes`;
    - `@ccsds(apid = …)` must fit in 11 bits (`E0102`).
- **Output:** `aether debug types` shows constant values, enum discriminants and task timing.
- **Tests:** unit tests and UI tests. The demo's `comptime assert Housekeeping.WIRE_SIZE <= 256` evaluates to true (WIRE_SIZE = 16).

## Done

**Built: `compiler/aether_types/src/consts.rs`.**

- **Values:** integers, floats, Booleans, characters, strings, and quantities in their base unit. `Value::as_ns` reads a `Duration` as exact nanoseconds.
- **Types follow SPEC 5:**
  - A literal takes the type its context expects. `5 + X` takes `X`'s type, whichever side the literal is on.
  - Operands must have the same type (`E0201`, with a note that there are no implicit conversions).
- **Quantities:**
  - same-kind `+`/`-`, `q * x`, `q / x`, and `q / q` giving a float;
  - `Celsius - Celsius` gives `TempDelta`, `Celsius ± TempDelta` gives `Celsius`, and `Celsius + Celsius` is `E0203`.
  - Multiplying different quantities is `E0190` for now; the named results come with expression typing.
- **Casts:** a constant's interval is its value (SPEC 5.4), so int to int works when the value fits. Int to float is allowed up to 2^24 or 2^53, and float to int is `E0205` with a help to round.
- **Errors:**
  - a value that doesn't fit its type (`E0102`), or its range type (`E0802`);
  - division by zero, and expressions that aren't constant (`E0131`, with a note on what's allowed);
  - self-reference (`E0116`, whose SPEC description now covers constants);
  - a failed `comptime assert` (`E0130`, with a note giving the two sides);
  - a plain number where a quantity belongs gets "write the unit, as in `5 s`".

**Where constants are evaluated:**

- **`const` items, in any order.** A constant without a written type takes the type of its value.
- **Constants inside types.** Lowering now records each with the type it must have: `Size` for lengths and capacities, and the base type for range bounds. After evaluation the values replace the expressions, so `Vec<UInt8, N>` becomes `Vec<UInt8, 4>`. A capacity of 0 and an empty range are `E0102`.
- **Enum discriminants:**
  - they count up from the previous variant;
  - with `@repr(T)` they must fit `T`;
  - `@repr` needs an integer type;
  - `@repr` with payloads is `E0190`.
- **Task headers:** `every`, `min_interval` and `deadline` are `Duration`, `priority` is `UInt8`, and `@wcet` is a `Duration`.
- **System `@budget`** in bytes.
- **Packets:** `DATA_SIZE` and `WIRE_SIZE`, and `@ccsds` APIDs, which must fit 11 bits.

**Also changed:**

- `Resolution::def_at(file, span)` finds the definition declared at a name. The name table only records uses.
- `aether debug types` shows all the values.
- `check` runs evaluation after lowering, and the E0001 note now points at sitting 14.

**Tests:**

- 10 unit tests in `aether_types/tests/consts.rs`, and a UI test, `tests/ui/types/constants.ae`.
- The demo evaluates as SPEC describes:
  - `Housekeeping` is 8 data bytes and 16 on the wire, with APID 0x042;
  - `Mode` is `@repr(UInt8)` with discriminants 1 and 2;
  - the budget is 8 KiB, 16 KiB and 8 KiB;
  - every task's timing matches its header.
- **A bug the old tests caught:** `tests/ui/lex/all-literals` showed the first version rejected `Char` and `Str` constants, though SPEC 3.2 allows all literals. Fixed, and covered by a test.

**Different from the brief:** none.

**Left for later:**

- **Expression typing (sitting 14):** typing expressions, with local inference, calls, fields and methods.
- **Analyses:** `E0605`, a deadline longer than the period, belongs with the schedule analysis.
- **Device checks:** register offsets and bit fields are still unevaluated; they come with the `E0703` checks.

**Time:** one sitting.
