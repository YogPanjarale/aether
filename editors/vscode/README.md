# Aether for VS Code

Syntax colouring, a file icon, inline errors, hover, go to definition and completion for the Aether programming language (`.ae` files). It also colours `aether` code blocks in Markdown files.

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

## Hover, go to definition and completion

Hovering over a name shows its declaration, its `///` documentation, and for a local, its type. Built-in methods (`len`, `push`, ...) show their signatures, fields their types, and keywords and built-in types a line on what they are. Hovering over another expression shows its type. **Go to Definition** (F12, or Ctrl-click) jumps to where a name is declared.

- **How:** the extension runs `aether query hover` or `aether query definition` with the editor's text, saved or not (SPEC 12.5). It uses the same `aether.path`.
- **Files with errors:** they still get answers, from whatever the compiler could make of them.
- **Standard modules:** `net.tcp` and the others are built into the compiler, so their functions hover but have nowhere to jump to.
- **Completion as you type:** after a `.`, the fields and methods of what's before it, an enum's variants or a module's items. Elsewhere, the variables in scope (nearest first), then the file's functions and types, built-in names and keywords. Each comes with its type or signature and its `///` docs. Ctrl-Space asks for it anywhere.

## Debugging

A debug build of a native program (`aether build` without `--release`) carries debug information (SPEC E.17). gdb shows Aether lines, functions and variables, and VS Code can drive it. The extension lets you set breakpoints in `.ae` files. The debugger itself comes from Microsoft's C/C++ extension (`ms-vscode.cpptools`), with gdb installed in WSL. A `.vscode/launch.json` for `src/main.ae` built into `build/`:

```json
{
  "version": "0.2.0",
  "configurations": [
    {
      "name": "Aether: debug build/main",
      "type": "cppdbg",
      "request": "launch",
      "program": "${workspaceFolder}/build/main",
      "cwd": "${workspaceFolder}",
      "MIMode": "gdb",
      "preLaunchTask": "aether build"
    }
  ]
}
```

and the task it runs first, in `.vscode/tasks.json`:

```json
{
  "version": "2.0.0",
  "tasks": [
    { "label": "aether build", "type": "shell", "command": "aether build src/main.ae" }
  ]
}
```

- **What works in gdb** (checked by a test on every build): breaking at a function or line, stepping, the call stack with Aether names (`main.greet`, `main.Hello.main.body`), and printing numbers, structs, slices (`print *xs.ptr@xs.len`), `Option`, enums and tuples. Shadowed names are resolved by block.
- **How values look:** enums and `Option` print as `{tag = Some, payload = {..., Some = {_0 = 41}}}`, slices as `{ptr, len}`.
- **Not tried yet:** the launch configuration above in VS Code itself, and lldb.

## The file icon

`.ae` files show Ori's visor: a navy pill with two amber eyes. VS Code shows a language's own icon only when the active file icon theme has nothing more specific for the file. The default theme, Seti, falls back to it. If your theme shows a generic icon instead, switch with **Preferences: File Icon Theme**.

## Tests

```sh
npm test
```

- **Grammar tests:** `tests/*.test.ae` check the scope of each token kind. They are generated from readable cases in `tests/gen.py`: edit the cases there and run `python3 tests/gen.py`.
- **Error-conversion tests:** `tests/diagnostics.test.js` checks how compiler JSON becomes editor diagnostics.
- **Extension tests:** `tests/extension.test.js` runs the extension against a stand-in for VS Code and a fake compiler.
