# Sitting 5: AST and expression parser

**Goal:** the start of the parser (sittings 5–9, finished in 11; sitting 10 is editor support). This sitting defines the AST and parses expressions, statements and blocks, with SPEC 2.6 newline handling and error recovery.

**Done when:**

- **AST:** `aether_syntax::ast` holds the AST for expressions, statements, blocks, patterns and types (SPEC 3–6). Every node carries a `Span`.
- **Parser:** a recursive-descent parser for expressions and statements.
  - It follows the precedence table in SPEC 5.2, including non-associative comparison (`a < b < c` is `E0101`).
  - It covers quantity literals, calls with named arguments, method calls, fields, indexing, slicing, `?`, `as`, borrows (`&`, `&var`), struct literals (not allowed in `if`/`while`/`match` heads), array literals and `[x; N]`.
  - Statements: `if`/`else if`/`else`, `if let`, `match` with arms separated by newlines, `for`, `while … bound N`, `loop`, `break value`, `continue`, `return`, `raise`, `let`/`var` with patterns and `let … else`, assignments and compound assignments.
- **Newlines:** the rules in SPEC 2.6. Newlines are ignored inside `()` and `[]`, after a token that can't end a statement, and before `else`.
- **Errors:** the parser reports `E0101` as "expected X, found Y" using `TokenKind::describe`. It recovers at the next newline or `}` so that each mistake gives one error. A word after a number that doesn't parse gets help listing the M1 units.
- **Tests:**
  - A debug printer for the AST, with snapshot-style unit tests on representative expressions, especially precedence and newline handling.
  - UI tests for parse errors.
  - A no-panic fuzz test over token streams.
- **Not yet:** items. A file is parsed as one sequence of statements for testing, with `aether check` still stopping with `E0001` after a clean parse. Items come in sitting 6.

## Done

**Built:**

- **`aether_syntax::ast`:** types, expressions, statements, blocks and patterns, every node with a span and an `Error` variant for parts that failed to parse. Names are not resolved: `a.b` is always a field access, and `None` in a pattern is an identifier pattern.
- **`aether_syntax::parser`:** recursive descent, with precedence climbing for the SPEC 5.2 table.
  - Expressions: every literal, quantities, `.Variant`, fields, calls with named arguments, method calls, indexing and slicing ranges, `?`, `as`, prefix operators, borrows (`&`, `&var`), struct literals (refused in `if`, `while`, `match` and `for` heads, as in SPEC 6.3), arrays, `[x; N]`, tuples, blocks, `if`/`else if`/`else`, `if let`, `match` with guards, `for`, `while … bound N`, `loop`, `break value`, `continue`, `return`, `raise`.
  - Statements: `let`/`var` with patterns and types, `let … else`, assignment and compound assignment, expression statements, `;` as a separator.
  - Patterns: literals (including negative numbers), ranges, `_`, `x`, `var x`, `.V(p)`, `Enum.V(p)`, `Some(p)`, tuples, struct patterns with `..`, and `|`.
  - Types: paths, generic arguments (types, constants and `name = value`), `>>` split into two `>`, `[T; N]`, `[T]`, `&T`, `&var T`, tuples, `T?`, and `T range a..b`.
- **Newlines (SPEC 2.6):** the token cursor keeps a stack of brackets. Newlines matter in `{ }` and match bodies, and are skipped inside `( )`, `[ ]`, `< >` and struct literals, after a token that can't end a statement (any binary operator, including `>`, `=`, `,`, `.`, …), and before `else`. Rule 4 (item headers) comes with items.
- **Errors (`E0101`):**
  - "expected X, found Y", using `TokenKind::describe`.
  - Chained comparisons, with help on how to write them.
  - A word after a number on the same line gets help listing the M1 units (`let m = 5 kg`).
  - A missing `)` / `]` / `}` on a later line also points at the opening bracket.
  - Closures (`|x|`) and macros (`#name`) give `E0190`.
  - Recovery skips to the next newline, `;` or closing `}`, and errors on one token are never repeated. Every list loop is guarded so no input can make the parser loop.
- **`aether_syntax::print`:** an S-expression printer (`a + b * c` → `(+ a (* b c))`).
- **`aether debug parse-stmts <file>`** and a `//@ debug: parse-stmts` directive in the UI runner, so the parser can be tested on files before items exist. `aether check` is unchanged: real files are made of items, which arrive in sitting 6.
- **Tests:**
  - 14 parser tests: precedence, literals, statements, control flow, match and patterns, types, newline rules, error headlines, the unit help, rendering, recovery, spans, and a 20,000-case token-soup fuzz (no panics or hangs, every error renders).
  - 6 UI tests in `tests/ui/parse/`, recorded with `BLESS=1` and read through.

**Question for the owner:** `mode` and `pool` are reserved keywords (SPEC 2.2), but the demo uses them as names. `mode` is a packet field and a parameter in `telemetry.ae`, and `pool` and `static` are argument names in `@budget(...)` in `main.ae`. The parser rejects them today. The choices are:

1. Rename them in the demo (for example `op_mode`).
2. Allow any keyword as a name after `.`, as a field, parameter or argument name, and in struct shorthand. This is more work and makes the rules harder to state.
3. Stop reserving the keywords M1 doesn't use (`mode`, `pool`, …). This weakens the promise that later versions won't break M1 programs.

The demo has to parse by sitting 9, so this needs an answer before then. Attribute argument names (`pool =`) can reasonably accept keywords whichever option is chosen, since the `=` makes them unambiguous.

**Left for later:**

- Items (sitting 6), and newline rule 4 for item headers.
- `aether check` still stops with `E0001` after lexing.

**Time:** one sitting.
