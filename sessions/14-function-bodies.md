# Sitting 14: typing function bodies, with units

The plan gives sittings 12–19 to the type checker. Sitting 12 built the types and signatures, and sitting 13 the constants. The remaining work is split like this:

| Sitting | Work |
| --- | --- |
| **14** | **Function bodies: expressions, statements, units, calls, structs** |
| 15 | Enums and patterns: variants, `match` with exhaustiveness (`E0207`), `if let`, `let … else`, `Option`/`Result`, `?` |
| 16 | Methods and associated functions: user `extend`, `Vec`/`Ring`, SimSat peripherals, `Volt.from_counts`, `value_in`, `round`, `try_from`; known intervals for range types |
| 17 | Systems and tasks: task bodies, `owns` and `state`, channels, pools and `Owned`, `log` formats, `clock`, `fault_log`, `raise` and `or_raise` |
| 18 | The demo type-checks; `E0206`, `E0304`, `@derive(Eq)` for `==`, and error polish |
| 19 | Buffer |

**Goal:** every function and method body is type-checked, so the third demo rejection ("adding Celsius to Volts") fires.

**Done when:**

- **A new checker** (`aether_types/src/check.rs`) runs after constant evaluation. It gives every expression a type and every local binding a type, so later sittings (moves, borrows, AIR) can look them up.
- **Written types inside bodies** (`let x: T`, `as T`) are lowered with the item types. Constants inside bodies (`[0; N]`, `while … bound N`) are evaluated with the other constants.
- **Inference (SPEC 5.1):**
  - The expected type flows into expressions, so a literal takes the type its context wants.
  - A local without a written type takes its initializer's type. If that is an unconstrained number literal, its type is decided by the local's first use (`var n = 0` then `n += x` with `x: UInt8`), and is `Int` or `Float` if nothing decides it.
- **Expressions:**
  - **Values:** literals, names (locals, parameters, constants), `self`, blocks and their values, tuples, arrays and `[x; N]`, parentheses.
  - **Operators (SPEC 5.2):** with no implicit conversions (`E0201`).
    - `and`/`or`/`not` on `Bool`.
    - Bitwise and shift operators on integers.
    - Ordering on numbers and same-kind quantities.
    - Range types count as their base type in arithmetic.
  - **Quantities (SPEC 5.3):**
    - same-kind `+`/`-`;
    - scaling by a float;
    - named products and quotients (`Volt * Ampere` is `Watt`, `Meter / Duration` is `MeterPerSecond`, `1.0 / Hertz` is `Duration`);
    - a quantity divided by the same kind is a `Float`;
    - affine temperatures;
    - `Instant ± Duration` and `Instant - Instant`;
    - `E0203` for everything else, pointing at the operator, with each operand labelled with its type. The expected outputs in `tests/ui/m1/e0203-*` are met, so their `known-bug` lines go.
    - Constant evaluation uses the same rules.
  - **Casts (SPEC 5.1):** widening only (`E0205`), with float-to-int pointing at `round()`.
  - **Calls to functions:**
    - positional arguments, then named ones;
    - `E0202` for too many or too few arguments, an unknown name, or a name given twice;
    - arguments checked against parameter types.
  - **Structs:**
    - struct literals with field shorthand; a missing, unknown or repeated field is `E0202`;
    - field access, where an unknown field is `E0204`, and so is a private field from another module.
    - Fields read through `&T`, `&var T` and `Owned<T>` work automatically.
  - **Indexing and slicing (SPEC 5.5):** arrays, slices and borrows of them, with `Size` indices.
  - **Borrows and dereference.** `&var x` of a `let` binding is `E0305`.
- **Statements and control flow (SPEC 6):**
  - `let`/`var` with a written type, and patterns: a name, `_`, `var x` and tuples.
  - Assignment and compound assignment:
    - the target must be a `var` binding, a field or element of one, or something reached through `&var` (otherwise `E0305`);
    - `+=` follows the same rules as `+`.
  - `if`/`else` (a `Bool` condition, and branches of one type when used as a value).
  - `while`, `while … bound N`, `loop` with `break value`, `continue`, and `return` against the function's return type.
  - `for` over integer ranges, arrays, and borrowed arrays and slices.
  - A block's final value against the function's return type, with `!` fitting anything.
- **Not yet, quietly typed as unknown** (with no errors, so nothing is reported twice when they arrive):
  - method calls, enum variants and `match`;
  - `?`, `raise` and `if let`;
  - task bodies.
- **Output:** `aether debug types` lists each function's locals with their types.
- **`check`:** E0001 stays for programs with no errors, and its note says which parts aren't checked yet.
- **Tests:**
  - unit tests per rule;
  - UI tests for the errors;
  - the two m1 units programs pass;
  - the demo has no errors.

## Done

**Built:**

- **`aether_types/src/check.rs`, the body checker:**
  - Checks every function and `extend` method body.
  - Records each expression's type (`Types::exprs`) and each local binding's type (`Types::locals`) for later stages.
  - `aether_types::analyse` runs lowering, constant evaluation and checking; the driver and `debug types` use it.
- **`aether_types/src/ops.rs`, operator typing:**
  - Holds the operator rules of SPEC 5.2 and the quantity dimensions of SPEC 5.3.
  - Builds the operator diagnostics: the primary label on the operator, and each operand labelled with its type.
  - Constant evaluation now uses the same rules, so constants and bodies give identical errors.
- **`aether_syntax/src/visit.rs`:** a small AST visitor. Lowering uses it to lower the types written inside bodies (`let x: T`, `as T`) and to record body constants (`[x; N]`, `while … bound N`) for evaluation.
- **`Ty::Var`:** the inference variable for number literals. A local's literal type is decided by its first use (`var n = 0` then `n += x`), and defaults to `Int` or `Float` otherwise. A literal that waited is checked against its final type, so `var n = 300` used as a `UInt8` is still `E0102`.

**Rules implemented:** everything listed in the brief.

- **Inference:** literals with fit checks, including `-128` for `Int8`.
- **Operators:**
  - all operators, with no implicit conversions;
  - quantities with named products and quotients, `Instant` arithmetic and affine temperatures;
  - an unnamed product (`Volt * Duration`) is `E0190`, naming its unit `s·V`.
- **Casts:** a widening cast is allowed when the source's known interval fits; float to int points at `round()`.
- **Calls:**
  - positional and named arguments;
  - `E0202` for missing, unknown, repeated or extra arguments, with the parameter list in a note.
- **Structs:**
  - literals with shorthand;
  - `E0202` for missing, unknown or repeated fields;
  - field access through `&`, `&var` and `Owned`;
  - `E0204` for unknown fields, listing the real ones.
- **Mutability (`E0305`):**
  - assigning to a `let` binding or a parameter, with a "declare it with `var`" help and a label on the declaration;
  - assigning through a `&` borrow;
  - `&var` of a `let`.
- **Control flow:**
  - `if`/`else` branch types;
  - `break` with a value only in `loop`;
  - `return` against the return type;
  - a body that ends without its value;
  - `for` over ranges, arrays and borrowed arrays, slices, `Vec` and `Ring`.
- **Range types:**
  - constants and literals are checked against the bounds (`E0802`, "19 is outside `UInt8 range 0..19`");
  - a plain integer that might not fit is `E0802`, with help to use `try_from` or `clamp`;
  - a range type converts freely to its base.
- **Indexing and slicing:** indices must be `Size`; `a[lo..hi]` is `[T]`, so `&a[0..n]` is `&[T]`; `&[T; N]` and `&var [T; N]` pass as `&[T]`.

**Decisions:**

- **SPEC 14 wording:**
  - A private field from another module is `E0114`, now "Item or field is private".
  - Struct-literal field mistakes are `E0202`, whose description now covers struct fields.
- **Unit functions:** the final value of a function returning `()` is not checked against `()`. An unused value is `E0206` in sitting 18, which reports it once, with the right advice.
- **Branches in statement position:** an `if`/`else` used as a statement may have branches of different types.
- **Diagnostic polish:**
  - `Celsius + Celsius` inside `(a + b) / d` gets the "average through the difference" help. Elsewhere the help is "subtract them to get a `TempDelta`, or add a `TempDelta` to one".
  - "Has no unit" notes differ for a literal (`1.0` has no unit; write one, as in `1.0 V`) and a variable (scale a float: `(raw as Float) * 1.0 V`).
- **Repeated constant errors:** a bad constant in an alias used twice is now reported once (`Subst` remembers what it reported).

**Tests:**

- **Unit tests:** 13 in `aether_types/tests/check.rs`, one or more per rule. They include the demo through `RealFs`, which has no errors.
- **New UI test:** `tests/ui/types/bodies.ae`, with seven body errors.
- **The m1 units programs:** both `tests/ui/m1/e0203-*` produce their hand-written output exactly, and their `known-bug` lines are gone. The renderer tests in `aether_diag/tests/m1_examples.rs` had their line numbers updated to match.
- **Existing expectations updated:**
  - **`types/constants.stderr`:** the operator label moved onto the operator.
  - **`aether_types/tests/consts.rs`:** the quantity messages are shared with bodies now.
  - **`check/not-implemented.stderr`:** the new E0001 note.
- **Guide blocks:** all 190 `aether` code blocks in the guide ran through `check` with no panics. The only type errors are two correct rejections of non-M1 code: `@repr(UInt1)`, and a float range type.

**Different from the brief:** none.

**Left for later:**

- **Sitting 15:** enums, patterns, `match`, `if let`, `let … else`, `Option`, `Result` and `?`.
- **Sitting 16:**
  - methods and associated functions;
  - built-in collections and peripherals;
  - known intervals of arithmetic (`a + 1` with `a` in a range) and of `len()`; only literals, constants and range-typed values have exact intervals now.
- **Sitting 17:** task bodies.
- **Sitting 18:** `E0206`.

**Time:** one sitting.
