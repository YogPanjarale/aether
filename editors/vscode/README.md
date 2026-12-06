# Aether for VS Code

Syntax colouring, a file icon and inline errors for the Aether programming language (`.ae` files). It also colours `aether` code blocks in Markdown files.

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

## Inline errors

When you open or save an `.ae` file, the extension runs `aether check --message-format json` on it. The errors show as squiggles and in the Problems panel.

- **What you see:** the squiggle marks the error's main label. Notes and help are added to the message, and other labels (such as "first defined here") appear as related locations. Errors in imported files appear on those files.
- **When it runs:** only on the file as saved, so the squiggles update when you save, not while you type.
- **Finding the compiler:** set **`aether.path`** to the compiler if `aether` isn't on your `PATH`. For a build from this repository that's `~/.cache/aether-target/debug/aether`.
- **WSL:** the compiler is a Linux binary, so open the folder in VS Code through the WSL remote (**WSL: Open Folder in WSL**). The extension then runs inside WSL, next to the compiler.
- **Turning it off:** use `aether.checkOnSave`. **Aether: Check File** runs a check by hand.
- **Program-level messages aren't shown:** a diagnostic without a source location has nowhere to go, so it isn't displayed. (Older compilers sent "type checking is not implemented yet" (`E0001`) this way; since sitting 25, `aether check` runs every check and no longer does.)

## The file icon

`.ae` files show Ori's visor: a navy pill with two amber eyes. VS Code shows a language's own icon only when the active file icon theme has nothing more specific for the file. The default theme, Seti, falls back to it. If your theme shows a generic icon instead, switch with **Preferences: File Icon Theme**.

## Tests

```sh
npm test
```

- **Grammar tests:** `tests/*.test.ae` check the scope of each token kind. They are generated from readable cases in `tests/gen.py`: edit the cases there and run `python3 tests/gen.py`.
- **Error-conversion tests:** `tests/diagnostics.test.js` checks how compiler JSON becomes editor diagnostics.
- **Extension tests:** `tests/extension.test.js` runs the extension against a stand-in for VS Code and a fake compiler.
