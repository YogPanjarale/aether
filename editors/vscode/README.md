# Aether for VS Code

Syntax colouring and a file icon for the Aether programming language (`.ae` files). It also colours `aether` code blocks in Markdown files.

This version has no language server: errors in the editor come in a later version (sitting 12 of `PLAN.md`).

## What gets coloured

- All 75 reserved keywords, in three groups: control flow (`if`, `match`, `while`, ...), declarations (`fn`, `struct`, `system`, `task`, ...), and operator words (`and`, `or`, `not`, `as`).
- Quantity literals, with the number and the unit coloured separately: `100 ms`, `3.3 V`, `7.66 km/s`.
- The contextual words of task headers (`every`, `deadline`, `priority`, `min_interval`, `on fault restart`), of devices (`read`, `write`, `read_write`, `write_only`), of packets (`per`) and of range types (`UInt8 range 0..19`). They are coloured only in those positions, so a variable called `every` stays a variable.
- Attributes (`@wcet`), strings with escapes and `{interpolation}`, characters, `//` and `///` comments.
- Type names, constants, `.Variant` shorthand, and function names where they're declared and called.

The grammar is `syntaxes/aether.tmLanguage.json`. The guide's website colours its code with the same file, so the editor and the site agree. A Rust test (`compiler/aether_syntax/tests/editor_grammar.rs`) checks that the grammar's keywords and units match the compiler's.

## Install

```sh
cd editors/vscode
npm install
npm run package                        # writes aether.vsix
code --install-extension aether.vsix
```

From WSL, run the last command in a terminal where `code` opens your Windows VS Code, or use **Extensions: Install from VSIX...** in the command palette.

## The file icon

`.ae` files show Ori's visor: a navy pill with two amber eyes. VS Code shows a language's own icon only when the active file icon theme has nothing more specific for the file. The default theme, Seti, falls back to it. If your theme shows a generic icon instead, switch with **Preferences: File Icon Theme**.

## Tests

```sh
npm test
```

The tests in `tests/*.test.ae` check the scope of each token kind. They are generated from readable cases in `tests/gen.py`: edit the cases there and run `python3 tests/gen.py`.
