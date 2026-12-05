# Sitting 6: items

**Goal:** the parser reads whole files. This sitting adds the items of SPEC 3.1–3.7 and 3.11, and `aether check` parses files instead of stopping at their first token.

**Done when:**

- **AST:** `ast::File` holds imports and items. Items carry attributes, `pub` and a span. They cover:
  - imports, `const`, `comptime assert`, `type` aliases (including range types);
  - `struct` with `pub` fields;
  - `enum` with payloads and `= value`;
  - `fn`, with `self`/`&self`/`&var self`, a return type and `uses` effects;
  - `extend`;
  - attributes with positional and `name = value` arguments.
- **Parser:**
  - `parse_file` handles the grammar in SPEC 3.
  - Newline rule 4 (SPEC 2.6): item headers may span lines up to their `{`, attributes included.
  - Fields and variants are separated by newlines or `;`.
  - `device`, `board`, `packet` and `system` are recognised and skipped with `E0001` "not implemented yet", naming the sitting that adds them.
  - `trait`, `impl`, generic parameters on functions, and other reserved item keywords give `E0190`.
  - Error recovery at item level resumes at the next line that starts an item.
- **`aether check`** lexes and parses. With errors, it prints them. Without, it reports `E0001` "name resolution is not implemented yet": nothing after parsing exists, so accepting the file would claim a check that never ran.
- **Tests:** parser tests per item kind; the demo's `types.ae` and `sensors.ae` parse except for the open keyword question; UI tests for item errors; the fuzz test extended to item-level tokens.

## Done

**Built:**

- **AST:** `File`, `Import`, `Attribute`, `Item` (attributes, `pub`, span), and `ItemKind`:
  - `Const`, `ComptimeAssert`, `TypeAlias`, `Struct` (fields with `pub`), `Enum` (payloads, `= value`);
  - `Fn` (`self`/`&self`/`&var self`, parameters, return type, `uses` effects including `block(50 us)` and `raise(F)`);
  - `Extend`, and `Error`.
- **Parser:** moved to `parser/mod.rs`, with items in `parser/items.rs`.
  - `parse_file` handles the SPEC 3 grammar, and newline rule 4: headers span lines up to `{`, and attributes may sit on their own lines.
  - Attribute argument names may be keywords (`@budget(pool = 16 KiB, static = 8 KiB)`), since the `=` makes them unambiguous. That settles that part of the keyword question.
  - Fields and variants are separated by newlines or `;`. A `,` there gets its own message.
  - `device`, `board` and `packet` (sitting 7) and `system` (sitting 8) give `E0001`, naming the sitting, and are skipped.
  - `trait`, `impl`, `static`, user units, generic parameters, `requires`/`ensures`, `*` imports, `import … as` and variants with named fields give `E0190`.
  - Recovery: a broken item resumes at the next line that starts an item in column 1. Inside `extend` it stays within the braces. A broken parameter list stops at the body's `{`.
  - A reserved keyword where a name belongs gets the help "`mode` is a reserved keyword and can't be used as a name".
- **Fewer knock-on errors:**
  - The lexer leaves a `TokenKind::Error` placeholder where it rejects a literal, and the parser accepts it silently.
  - Block comments are skipped whole.
  - `merge_errors` drops parser errors on lines that already have a lexer error.
  - The lex UI tests show only their own errors.
- **`aether check`** parses. A file that parses cleanly gets `E0001` "name resolution is not implemented yet" rather than being accepted unchecked. `aether debug parse <file>` prints the item AST, and the runner accepts `//@ debug: parse`.
- **Tests:**
  - 13 item tests: each item kind, multi-line headers, `extend`, keyword attribute arguments, 15 error headlines, keyword help, recovery at the top level and inside `extend`, the demo's `types.ae` and `sensors.ae`, and a 20,000-case fuzz test.
  - 1 lexer test for the placeholder token.
  - 4 UI tests in `tests/ui/parse/`, recorded and read through.

**Still open:** `mode` as a parameter, field and struct-shorthand name in `telemetry.ae`, the keyword question from sitting 5. Attribute arguments are settled.

**Left for later:** `device`, `board`, `packet` (sitting 7); `system`, tasks and channels (sitting 8).

**Time:** one sitting.
