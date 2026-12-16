# Sitting 128: hover and go to definition

The owner: "i don't get the autofill or definitions on hover in vscode", then "today we will work on dev ex". The extension had colouring, file icons and errors on save, and no way to ask the compiler about a position. This adds that, starting with hover and go to definition; completion is next.

**Done when:** hovering over a name in VS Code shows what it is, and F12 jumps to its declaration, on unsaved text and in files with errors, with tests on both sides.

## Done

- **`aether query hover|definition <file> <offset> [--stdin]`** (SPEC 12.5): one line of JSON for byte `offset`, or `null`.
  - **Unsaved text:** with `--stdin`, the entry file's text comes from the editor rather than the disk.
  - **Errors don't stop it:** loading, resolving and type checking each run as far as they get, and the answer uses what they found. A later stage that panics on a broken program is caught and left out, with the panic message silenced.
- **What hover shows:**
  - **Items:** their declaration in an `aether` block. For a function that's the signature without the body; a long declaration is cut to its first line. Methods name their type or trait. Then the item's `///` lines, read from the source above it, since the parser drops them.
  - **Locals:** `let`, `var`, `parameter` and the rest, with the type.
  - **Other names:** built-in names and modules.
  - **Method calls:** the method, found through the checker's record of calls, because a method's name isn't a resolved name.
  - **Any other expression:** the type of the innermost one.
- **Go to definition:** items, methods, locals and `Self`, in the program's files. Standard modules are compiled in, so they give `null`.
- **`Resolution::name_at`:** the innermost resolved name at an offset. `aether_diag::json_str` is public now.
- **The extension** (0.3.0): hover and definition providers. They send the editor's text on stdin, with the offset in UTF-8 bytes, and cancel the query when VS Code does. `aether.vsix` is rebuilt.
- **Tests:**
  - **`compiler/aether/tests/query.rs`:**
    - signatures, owners, docs, struct declarations, locals and parameters with types, and whitespace giving `null`;
    - definitions of a method, a local and a struct;
    - answers in a file with type errors and in one with a syntax error;
    - the on-disk file is out of date, so the tests show the text on stdin is used.
  - **The extension's tests:** the fake compiler echoes what it's asked. That checks the byte offset for a line with `é`, the unsaved text, and the ranges and paths that come back.
- **Docs:** SPEC 12.5, the extension's README, and the PLAN check-in.

## Decided

- **A command per question, not a language server.** The extension already runs `aether check` per save. Running `aether query` per hover needs no server library or download, and each query is a fresh check of the file, which takes milliseconds for programs of this size. A long-running server would be the next step if files grow large.
- **Docs from the source text.** The parser skips `///` lines, so hover reads them back from above the item.

## Not done

- **Completion** as you type: names in scope, and fields and methods after `.`. That needs the parser to keep enough of a half-typed line to type its receiver. It's the next sitting.
- **Hover on a field name** shows the expression's type, not the field's declaration. Built-in methods show their result type, not a signature.
- **Going to a standard module's source.**
- **Columns are in characters,** and VS Code counts UTF-16 units, so they differ after characters outside the Basic Multilingual Plane.
