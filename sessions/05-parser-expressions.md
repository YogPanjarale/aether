# Sitting 5: AST and expression parser

**Goal:** the start of the parser (sittings 5–10). This sitting defines the AST and parses expressions, statements and blocks, with SPEC 2.6 newline handling and error recovery.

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
