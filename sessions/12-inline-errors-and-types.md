# Sitting 12: inline errors in VS Code, then the type layer

The plan gives sittings 12–19 to inline errors (half a sitting) and the type checker. This sitting does the inline errors, then the foundation the type checker stands on.

## Part 1: inline errors

**Goal:** saving an `.ae` file in VS Code shows its errors as squiggles and in the Problems panel, exactly as `aether check` reports them.

**Done when:**

- **`aether check --message-format json <file>`** prints one JSON object per diagnostic on stdout, one per line, with the same exit codes. Each object holds severity, code, message, file, labels (line, column, width, text, primary), notes and help. SPEC 11 and 12 describe it.
- **The extension gets a small runtime** (`src/extension.js`, no dependencies):
  - runs the check when an `.ae` file is opened or saved, on the file as saved;
  - turns each diagnostic into a VS Code diagnostic on its file, so errors in imported files show on those files;
  - the primary label is the squiggle, secondary labels become related information, and notes and help are appended to the message;
  - stale diagnostics are cleared;
  - `E0001` ("not implemented yet") is not shown, since it isn't about the code.
- **Settings and command:**
  - `aether.path` gives the compiler's path (default `aether`), and `aether.checkOnSave` can turn checking off.
  - A command, **Aether: Check File**.
  - If the compiler can't be found, one warning names the setting.
- **Tests:**
  - The conversion from JSON to editor diagnostics is a plain module, tested with `node --test`, without VS Code.
  - A Rust test checks the JSON output.
- **Owner check-in:** install the new `.vsix`, set `aether.path`, and save a file with a mistake.

## Part 2: the type layer

**Goal:** a `Ty` representation and the lowering of every written type into it, so sittings 13–19 can check expressions against real types.

**Done when:**

- **A new crate, `aether_types`, with `Ty`:**
  - the integers, floats, `Bool`, `Char`, `Str`, `Size` and `Instant`;
  - the quantities of SPEC 5.3;
  - arrays and slices, borrows, tuples and `()`;
  - `Option`, `Result`, `Full`, `Vec`, `Ring`, `Channel` (with capacity and overflow policy), `Pool` and `Owned`;
  - range types, SimSat peripherals, user structs, enums and packets;
  - the never type and an error type.
- **Lowering:** every written type in a program becomes a `Ty`. That covers:
  - function signatures, and struct fields and enum payloads;
  - constants with a written type, and packet fields with wire types;
  - system channels and pools, task `state`, and register types.
  - Aliases are expanded.
- **Errors:**
  - `E0202` for the wrong number of type arguments, or an unknown or duplicate named argument (`Channel<T, capacty = 4>`).
  - `E0201` for `range` on a type that isn't an integer.
  - An alias that refers to itself gets a new code, `E0116`, added to SPEC 14.
- **`aether debug types <file>`** prints every item's signature, and UI tests use it with `//@ debug: types`.
- **Not yet:** constant evaluation (array lengths, capacities and range bounds stay expressions until sitting 13), and expression typing.

## Done

### Part 1: inline errors

- **JSON output:** `aether check --message-format json <file>` prints each diagnostic as one JSON line on stdout (`Diagnostic::to_json` in `aether_diag`), with no 20-error cap. The format is in SPEC 11 and 12.1.
  - `--message-format=json` also works, and `human` is the default.
  - An unknown format is a usage error (exit 2).
- **The extension's runtime** (`src/extension.js` and `src/diagnostics.js`, no dependencies, version 0.2.0):
  - **When it runs:** on open, on save, and from the **Aether: Check File** command.
  - **What it shows:**
    - each primary label becomes a squiggle;
    - other labels become related information, and notes and help are added to the message;
    - errors in imported files are shown on those files.
  - **Housekeeping:** stale results are dropped and old diagnostics cleared.
  - **What it hides:** `E0001`, since it isn't about the code.
  - **Columns:** converted from characters to VS Code's UTF-16 units.
  - **Settings:** `aether.path` and `aether.checkOnSave`. A missing compiler gives one warning that names the setting.
- **Tests:**
  - 2 Rust tests for the JSON form;
  - 4 Node tests for the conversion;
  - 3 Node tests that run `extension.js` against a stand-in `vscode` module and a fake compiler: an error appears and clears, a missing compiler warns once, and other languages are ignored.
  - `npm test` runs the grammar tests and then these.
- **Not tested here:** the extension inside real VS Code. That needs a ~100 MB test download, so it's left to the owner check-in.

### Part 2: the type layer

- **A new crate, `compiler/aether_types`:**
  - `Ty` covers every type in SPEC 4 and 5. `Int` is `Int32` and `Float` is `Float32`.
  - Constants inside types (lengths, capacities, range bounds) are `Const::Value` for integer literals. Anything else is `Const::Expr`, keeping its source text until constant evaluation in sitting 13.
- **`lower::collect`:**
  - **What it lowers:** every written type in item signatures. That covers constants, aliases, struct fields, enum payloads, functions and methods, packet fields and wire types, registers, board peripherals, channels, pools and task `state`.
  - **Aliases:** expanded, with cycle detection, which is the new `E0116` (added to SPEC 14).
  - **Errors:**
    - `E0202` for the built-in generic types' arguments: the count, a type where a capacity belongs, a value where a type belongs, unknown or repeated named arguments, a missing `capacity`/`overflow`, and an unknown overflow policy.
    - `E0202` when a non-generic type is given arguments.
    - `E0201` for `range` on a type that isn't an integer.
- **Resolver fix:** a lone constant name as a generic argument (`Vec<T, N>`) is no longer "not a type".
- **Driver:**
  - `check` runs lowering after resolution.
  - The E0001 note now says expression checking starts in sitting 13.
  - `aether debug types <file>` prints signatures, and the UI runner accepts `//@ debug: types`.
- **Tests:**
  - 8 unit tests in `aether_types/tests/lower.rs`;
  - 2 UI tests in `tests/ui/types/` (signatures, and type errors).
  - The demo and the m1 programs lower without errors.

**Different from the brief:** none.

**Left for sitting 13:** constant evaluation (lengths, capacities, range bounds, `const` values), then typing expressions.

**Owner check-in (pending):**
1. Install the new `aether.vsix` and set `aether.path` (`~/.cache/aether-target/debug/aether` for a debug build).
2. Open the repository through the WSL remote.
3. Save an `.ae` file with a misspelled name: a squiggle should appear with the help text.

**Time:** one sitting.
