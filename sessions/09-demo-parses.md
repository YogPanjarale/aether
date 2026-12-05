# Sitting 9: the demo parses

**Goal:** the end of the parser's milestone row in `PLAN.md` ("the demo parses; 20+ syntax-error tests pass"). Settle the `mode` keyword question, make all of `examples/obc` parse, and review error quality.

**Done when:**

- **Keyword question settled.** The owner chose to rename the demo's `mode` to `op_mode`. Keywords stay reserved and are never names. The spec's packet example changes to match.
- **The demo parses:** every file in `examples/obc/src` parses without errors, checked by a test, so a parser change that breaks the demo fails `cargo test`.
- **Error review:** run the parser over every `aether` code block in the guide. The guide is larger than M1, so many blocks are expected to fail with `E0190`. The point is to find crashes, hangs, misleading messages and error cascades, and fix those that affect M1 code.
- **20+ syntax-error UI tests** (already met; counted in the Done section).

## Done

**Keyword question:** the owner chose to rename. The demo's `mode` packet field, parameter and struct shorthand in `telemetry.ae` are now `op_mode`, and so is SPEC 3.10's packet example. SPEC 13 records it as a difference from the guide. Reserved keywords are never names, except for attribute argument names (sitting 6) and `board` as a value (sitting 8).

**The demo parses:** all four files in `examples/obc/src` parse with no errors, and `aether check` reaches "name resolution is not implemented yet" on each. `tests/demo.rs` checks every `.ae` file in the demo, and replaces the partial check from sitting 6.

**Error review:** every `aether` block in the guide (238 blocks) went through `aether debug parse`, or `parse-stmts` for fragments. No crashes and no hangs. Most errors were expected: `...` elisions, statement fragments, and features outside M1. Fixes for what would mislead an M1 user:

- Explicit type arguments (`size_of<Reading>()`) said "comparison operators cannot be chained". They now give `E0190` "explicit type arguments are not supported yet".
- A chain of comparisons is reported once, however long it is.
- A closure inside a call (`status.with(|s| s.dropped += 1)`) caused a knock-on error. The closure is now skipped after its `E0190`, and the rest of the line parses.
- `.await` said "expected a field or method name". It now gives `E0190`.
- `async fn` at the top of a file gives `E0190`. A `task` outside a `system` says so.
- `if x = 1 {` gave two errors. A missing `{` now resumes at a `{` later on the same line, and the error gets the help "to compare, use `==`".
- Lexer and parser errors are now merged in source order, as SPEC 12.1 rule 6 requires. Sitting 6 had printed lexer errors first.

**Syntax-error tests:** 21 failing-case UI test files (`tests/ui/lex`, `tests/ui/parse`), with 40-odd errors between them. That's on top of the error tables in the parser unit tests. The milestone's "20+" is met.

**Found, not changed:** the guide uses `mode` as a name in about 15 places (`tour.md`, `basics/structs-and-enums.md`, `basics/pattern-matching.md`, `hardware/packets.md`, `hardware/protocols.md`, `contracts/schemas.md`, and both example chapters), while its own keyword list reserves it. The owner's choice applies to the demo; the guide needs the same rename, but that wasn't asked for.

**Left for later:** name resolution (sitting 11); editor support (sitting 10).

**Time:** one sitting.
