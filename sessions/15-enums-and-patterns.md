# Sitting 15: enums, patterns and `match`

Sitting 14 checked function bodies but left enums, patterns, `match`, `if let`, `let … else`, `Option`/`Result` and `?` unknown. This sitting checks them. (The split of sittings 14–19 is in `sessions/14-function-bodies.md`.)

**Goal:** every pattern and every enum value in a function body is type-checked, and a `match` that misses a case is rejected with the missing cases listed.

**Done when:**

- **Enum values:**
  - `Mode.Nominal`, `SensorFault.Implausible(t)`, and the same through a module (`types.Mode.Nominal`).
  - `.Nominal` and `.Implausible(t)` where the type is known from context. Without a known type, `.Nominal` is `E0201`, with help to write the enum's name.
  - `Some(x)`, `None`, `Ok(x)`, `Err(e)` and `Full(x)`.
  - **Errors:**
    - an unknown variant is `E0204`, with the variants listed;
    - the wrong number of payloads is `E0202`;
    - a payload variant used without its values is `E0202`.
  - The SimSat error enums `AdcError` and `UartError` (Appendix B) have their variants.
  - A packet's `WIRE_SIZE` and `DATA_SIZE` in a body are `Size` constants.
- **General inference variables.** `None`, `Ok(x)` and `Err(e)` leave part of their type open until the context decides it. A type nothing decides is `E0201` ("the type of this isn't known"), with help to write it on the binding.
- **Patterns (SPEC 6.4), checked against the value's type:**
  - **Literals and ranges:** integer, Boolean and character literals, and integer and character ranges.
  - **Names:** bindings, `var x`, `_`, and constant patterns (a constant, or `None`).
  - **Variants:** `.V(p, …)`, `Enum.V(p, …)`, `Some(p)`, `Ok(p)`, `Err(p)`, `Full(p)`.
  - **Tuples.**
  - **Structs:** `Name { field, field: p, .. }`. Missing fields without `..` are `E0202`.
  - **Or-patterns and guards.**
  - **Matching on a borrow** (`match &e`, or a `&T` value) matches the value behind it, and its bindings are borrows (`&T`), as SPEC 6.4 says.
- **`match`:**
  - the arms' types agree (`E0201`);
  - the expected type flows into each arm;
  - an arm that is `!` fits anything.
- **Exhaustiveness (`E0207`):**
  - **When it's required:** a `match` must cover every value, and so must the patterns of `let` without `else` and of `for`.
  - **What counts as covering:** enums, `Option`, `Result`, `Bool`, tuples, structs and `Full` can be fully covered. Integers and characters need `_` or a binding (SPEC 6.4), and arms with guards don't count.
  - **The error** lists up to three missing patterns, for example ``patterns `.Safe` and `Some(.Low)` not covered``, with help to add arms or a `_` arm.
  - **Unreachable arms:** an arm that can never match is not reported in M1.
- **`if let`, `while let` and `let … else`:**
  - Their patterns may be refutable.
  - The `else` of `let … else` must not finish normally: it must end with `return`, `break`, `continue` or `raise`. Otherwise it's `E0201`, as SPEC 6.2 says.
- **`?` (SPEC 5.2):**
  - On `Result<T, E>`, in a function that returns `Result<_, E>`, it gives `T`. The error types must be the same, since there are no conversions.
  - On `T?`, in a function that returns an option, it gives `T`.
  - Anything else is `E0201`, and the note says which part is wrong.
- **Still not checked:** method calls (sitting 16), task bodies, `raise` and `or_raise` (sitting 17), and `==` needing `@derive(Eq)` (sitting 18).
- **Tests:**
  - unit tests per rule;
  - a UI test with `E0207`;
  - the demo still has no errors.

## Done

**Built:**

- **`aether_types/src/exhaust.rs`:**
  - Missing patterns are found by specialising the pattern matrix one column at a time (Maranget's usefulness algorithm), on patterns simplified to constructors, wildcards and opaque literals.
  - It's generic over the type representation, and has its own unit tests.
  - When a column uses no constructor at all, the witness is `_` rather than a list of every variant.
- **`aether_types/src/check/pat.rs`:**
  - patterns and enum values;
  - `match` and its exhaustiveness;
  - `let … else`;
  - `?`.

  The body checker moved into `check/mod.rs` to make room.
- **`VarKind::Any`:** an open inference variable for the unknown parts of `None`, `Ok(x)` and `Err(e)`. If nothing decides it, it's `E0201` "the type of this isn't known", at the expression that made it.

**Rules implemented:** everything listed in the brief.

- **Enum values:**
  - `Mode.Nominal`, and `SensorFault.Implausible(t)`, which the parser reads as a method call on the enum's name;
  - `.V` and `.V(x)` from context, with `E0201` and a help when there's no context;
  - `Some`, `None`, `Ok`, `Err` and `Full`, with the expected type flowing into their values;
  - `E0204` for unknown variants, with the variants listed;
  - `E0202` for wrong payload counts, and for a payload variant used bare;
  - `AdcError` and `UartError`;
  - `P.WIRE_SIZE` in bodies.
- **Patterns:**
  - every form in SPEC 6.4, with the value's type flowing in;
  - mismatches are `E0201` "the value is `Mode`, but this pattern is `{integer}`";
  - matching behind `&T` or `&var T` binds `&T` or `&var T`.
- **`match`:**
  - arm types agree, or each arm is checked against the expected type;
  - `!` arms fit;
  - guards are `Bool`.
- **`E0207`:** follows the guide's format ("`match` does not cover every value of `Mode`", with the missing patterns as the label and an "add an arm" help), and also covers `let` without `else` and `for`.
- **`let … else`:** an `else` that can finish is `E0201`, with help.
- **`?`:** on `Result` and options, with the three mistakes reported separately: different error types, a function that doesn't return one, and a value that isn't one.

**Decisions:**

- **Recorded in SPEC:**
  - **5.2:** the `?` rule.
  - **6.4:** characters, like integers, need a `_` arm; guarded arms don't count; `let` without `else` and `for` need patterns that always match.
- **Not reported in M1:** unreachable arms.
- **Not supported yet:** quantity and string patterns are `E0190`.

**Tests:**

- **`aether_types/tests/check.rs`:** seven new tests, one per area:
  - enum values;
  - options and results;
  - `?`;
  - patterns and `match`;
  - exhaustiveness (enums, nested options, integers, tuples, guards, `let`);
  - `if let` and `let … else`;
  - the SimSat error enums.
- **`exhaust.rs`:** three unit tests.
- **New UI test:** `tests/ui/types/patterns.ae`.
- **Demo and guide:**
  - The demo still has no errors.
  - All 190 guide code blocks ran without panics.
  - No new type errors on them.

**Different from the brief:** none.

**Left for later:**

- **Sitting 16:** methods and associated functions. Calls such as `x.len()` and `Ring.new()` are still unknown.
- **Sitting 17:** task bodies, `raise` and `or_raise`.
- **Sitting 18:** `@derive(Eq)` for `==`.

**Time:** one sitting.
