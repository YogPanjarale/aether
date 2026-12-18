# Sitting 139: a formatter

Tooling, after sitting 138's outline. The editor could check, hover, jump, complete and outline, but not lay a file out.

**Done when:** `aether fmt` lays files out in one style without changing what they mean, `--check` works for CI, and VS Code's Format Document uses it.

## Done

- **The approach** (`compiler/aether_syntax/src/format.rs`, SPEC 12.6):
  - The formatter works on the file's lines and tokens, not on a syntax tree. The parser sees only tokens and line breaks, so a layout that keeps both can't change what a program means. Comments, which aren't in the tree, are no trouble this way.
  - Strings can't span lines (SPEC 2.5), so every token sits on one line, and indentation and spacing can be decided a line at a time.
  - **Indentation:** brackets, lines that carry on (SPEC 2.6), and multi-line item headers (a task's `priority` and `state` lines).
  - **Spacing:** set per pair of tokens. Where a token has two uses (`-`, `<`, `*`, `@`), the space is kept as written.
  - **Blank lines and comments:** a run of blank lines becomes one. Trailing comments keep their columns, so lined-up comments stay lined up.
  - **A safety net:** the result is lexed again and must have the same tokens and comments; otherwise the file is left alone. Files with syntax errors are never touched.
- **`aether fmt [--check] <file|folder>...`** and **`aether fmt --stdin`** (`compiler/aether/src/fmt.rs`).
- **VS Code 0.6.0:** Format Document, and format on save through `editor.formatOnSave`.
- **Bugs found by running it over the repository's 280 parseable files:**
  - `board = SimSat.take()` was taken for a board item's header;
  - a line ending in a type's `>` was taken as carrying on;
  - `= .Just(4)` lost its space;
  - `reg SR @ 0x00` lost its spaces;
  - trailing comments lined up on purpose were pulled in.
  All are fixed. With them fixed, every example and test file was already formatted, except one stray blank line at the end of `tests/ui/types/closure-storage.ae`.
- **Tests:**
  - `aether_syntax/tests/format.rs`: every repository file formats, and formatting again changes nothing; messy input for indentation, spacing, blank lines, headers and comments; files with errors.
  - `aether/tests/fmt.rs`: rewriting, `--check` and refusal, and that `examples/` stays formatted.
  - The extension's Format Document test.

## Left

- **Wrapping long lines.** The formatter never joins or splits lines, by design. Wrapping would need the syntax tree, and it's the next step if it's wanted.
- **Spacing inside `( )` that runs over lines** follows the same rules as anywhere else. Lining arguments up with the open bracket isn't done.
