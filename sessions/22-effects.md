# Sitting 22: effects and fault handlers

Fourth sitting of the analysis row (split in `sessions/19-moves.md`).

**Goal:** the compiler knows what every function does (SPEC 8.1): `hw`, `block` or `block(t)`, and `raise(F)`. Signatures must say so, and tasks that can raise faults must handle them (SPEC 8.3).

**Done when:**

- **Effect summaries:** every function body has one, inferred from its operations and the functions it calls.
  - SimSat peripheral methods are `hw`; `Adc.read` is also `block(50 us)`.
  - `send` on a `block` channel blocks without a bound.
  - `raise` and `or_raise` raise their fault's type.
  - Bounded blocking adds up: sequences add, branches take the longer, a loop with a known bound multiplies, and a loop without one makes the blocking unbounded.
- **`E0401`:** a public function, or any function with a `uses` clause, whose body does more than its signature declares. This includes a `block(t)` smaller than the inferred bound. The guide's form: "inferred: `uses …`" at the name, and a help with the full signature.
- **The `uses` clause is checked:**
  - unknown effects;
  - wrong arguments;
  - `raise(X)` where `X` isn't a `@fault` enum;
  - effects that aren't in M1.
- **`E0901`:** a task that can raise a fault, through its body or anything it calls, needs `on fault`. The error lists each fault and where it's raised.
- **Tests:**
  - unit tests;
  - the demo has no errors (its declared `block(50 us)` and `block(100 us)` match what is inferred).

## Done

**Built:**

- **`aether_analysis/src/effects.rs`:** the summaries, `E0401`, the checks on `uses` clauses, and `E0901`. Sitting 23's `E0402` and `E0504` are in the same file.
  - A summary holds `hw`, the blocking (none, bounded in nanoseconds, or unbounded with where it comes from), the faults raised with their places, and the first loop without a bound.
  - Summaries are memoised per function, and a recursive cycle adds nothing more.
  - At a call, the callee's declared `block(t)` stands for its body's bound, and a declared `block` with no bound makes the call unbounded. Its `hw` and faults come from its body, which `E0401` has already checked against the declaration.
  - Known loop bounds come from:
    - constant ranges (literals or `const` names);
    - arrays, `Vec` and `Ring` (their capacity);
    - `drain()` (the channel's capacity);
    - `while … bound N`.
  - Clause errors:
    - an unknown effect is `E0111`, with a help listing M1's effects;
    - wrong arguments are `E0202`;
    - `raise(T)` with a type that isn't a fault is `E0201`;
    - `alloc`, `io`, `net` and `await` are `E0190`.
- **`E0401`** adds a note with both bounds when the declared `block(t)` is too small. Its help gives the full signature with the clause, or "change the clause to `uses …`" when there's already a clause.
- **`E0901`** has the guide's form for one fault: "fault `F.A` raised by `t` has no handler", with the label "may raise F.A (file:line)". For several faults it says "faults raised by `t` have no handler", with a note for each.
- **`aether_types`:**
  - `Types::calls` records the user function each method-style call resolves to.
  - The constant evaluator stores each `block(t)` duration in `uses` (`Values::blocks`), and reports a bad duration where it's written.
- **Tests:** `aether_analysis/tests/effects.rs` (five tests).

**Decided (the owner may want to look):**

- **Recursion adds nothing more.** A recursive cycle contributes no extra blocking. A recursive function's blocking bound is therefore too low, but M1 code has no recursion; flagging it as unbounded could come with the stack analysis.
- **`alloc(p)` isn't tracked.** Functions can't see pools in M1, so they can't take from one. The memory analysis (sitting 24) counts pools directly.

**Left:** sitting 23, the real-time rules (`E0402`, `E0504`). They use the same summaries.
