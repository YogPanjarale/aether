# Sitting 4: lexer

**Goal:** turn source text into tokens, as specified in `SPEC.md` section 2, with good errors and recovery. This is the first stage of the real front end.

**Done when:**

- A new crate, `compiler/aether_syntax`, provides:
  - `SourceFile` and `Span`, with mapping from byte offsets to line and column;
  - the M1 unit table, shared later with the type checker;
  - `lex(&SourceFile) -> (Vec<Token>, Vec<Diagnostic>)`.
- **Tokens** cover identifiers, every reserved keyword, integers (decimal, hex, binary, with `_`), floats, quantity literals with the unit table, strings and characters with escapes, punctuation, newlines, doc comments and end of file.
- **Errors**, with recovery: `E0101` (unexpected character, `&&`/`||`/`!`, block comments, non-ASCII identifiers), `E0102` (invalid number, escape or character literal), `E0103` (unterminated string or character) and `E0190` (tagged literals).
- `aether check` lexes the file and reports lexical errors. With no errors, it stops at the first token with `E0001` ("parsing is not implemented yet").
- Unit tests cover every token kind. UI tests cover every lexical error. All of `examples/obc/src/*.ae` lexes without errors.

Out of scope: newline significance (the parser's job, SPEC 2.6) and the parser itself (sittings 5–10).

## Done

**Built:**

- **`compiler/aether_syntax`:**
  - `SourceFile` (line index, byte to line/column with character columns, labels cut at line ends) and `Span`.
  - `units` (the SPEC 2.4 table and `lookup`).
  - `token` (75 reserved keywords from one macro, `Number`, `TokenKind`, `describe()` for parser messages).
  - `lexer` (the SPEC 2.3–2.6 rules).
- **Lexer behaviour:**
  - Quantity literals allow spaces or tabs before the unit, never a newline. `m/s` and `km/s` are only units without spaces.
  - Line breaks collapse into one `Newline` token.
  - `///` gives doc-comment tokens.
  - `>>` stays one token; the parser splits it when it closes two generic lists.
  - A leading byte-order mark is skipped.
- **Errors, with recovery:**
  - `E0101`: stray characters, with help for `°`; `&&`/`||`/`!`, with help pointing to `and`/`or`/`not`; block comments; non-ASCII identifiers.
  - `E0102`: numbers too large, misplaced `_`, bad hex or binary, unknown or invalid escapes, empty or multi-character character literals.
  - `E0103`: unterminated strings and characters.
  - `E0190`: tagged literals.
- **`aether check`:** lexes, prints all lexical errors, and otherwise stops at the first token with `E0001` "parsing is not implemented yet".
- **Tests:**
  - 17 lexer tests, covering every token kind, unit edge cases, every error headline, rendering, recovery, spans, the demo program, and a 20,000-case fuzz that checks there are no panics, that spans fall on character boundaries and that every error renders.
  - 9 new UI tests in `tests/ui/lex/`, recorded with `BLESS=1` and reviewed by eye.

**Changed in the spec:** SPEC 2.4 said an unknown word after a number is `E0102`. That would reject legal one-line headers such as `priority 3 owns adc`. Now the word becomes its own token and the parser reports any problem. SPEC 2.6 also notes that newlines collapse.

**Left for later:**

- Newline significance (SPEC 2.6) belongs to the parser.
- Lexer errors make `check` stop before parsing. Once the parser exists, it can run on the recovered tokens to report more at once.

**Time:** one sitting.
