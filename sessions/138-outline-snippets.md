# Sitting 138: outline and snippets

The owner asked for tooling, after speed. The extension had errors, hover, go to definition and completion. Sitting 130 left snippets, and the editor had no outline of a file.

**Done when:** VS Code shows an outline of an `.ae` file (the Outline view, breadcrumbs and Go to Symbol), and offers snippets that are valid Aether, with tests for both.

## Done

- **`aether query symbols <file> [--stdin]`** (SPEC 12.5, `compiler/aether/src/query/symbols.rs`):
  - **What it gives:** the file's outline as a tree of `{"name", "kind", "detail", "range", "selection", "children"}`. A range covers the declaration, its attributes included; the selection covers the name.
  - **The tree:**
    - items;
    - fields and variants;
    - the methods of `extend` and `impl` blocks (named `extend Reading`, `impl Shape for Square`) and of traits;
    - a system's channels, pools, heaps, executor and tasks;
    - devices' registers, and boards' peripherals.
  - **Detail:** a function's parameters and result, a member's type as written, or a task's release.
  - **Broken files:** it only parses, so a file with type errors, or one cut off part-way, still has an outline.
  - It takes no offset, so it has its own arm in `main.rs`, ahead of the other queries.
- **The extension (0.5.0):**
  - A document symbol provider maps the compiler's kinds to VS Code's: tasks are events, systems modules, channels variables.
  - The query plumbing was split so a query without an offset can use it.
  - 27 snippets in `snippets/aether.json`: functions, items, `extend` and `impl`, native, real-time and web systems, three kinds of task, system members, common statements, and a log line. The README lists them.
- **Tests:**
  - `aether/tests/query.rs`: `symbols_outline_the_file`, on a file with types and methods, a system, and a broken file.
  - `tests/extension.test.js`: the outline maps a fake compiler's tree into symbols.
  - `aether_syntax/tests/snippets.rs`: fills every snippet's blanks with their defaults, and checks the result parses at the top of a file, in a function or in a system. It caught two defaults that are keywords (`field` in the struct snippet, `channel` in the channel task's), renamed `value` and `inbox`.
  - Results: full suite 580 passed; the extension's 11 tests pass; fmt and clippy are clean; `npm run package` builds `aether.vsix` 0.5.0.

## Left

- **A formatter** (`aether fmt`): it needs a printer that keeps comments and blank lines. The biggest piece of tooling left, for a sitting of its own.
- **Find all references and rename:** the resolver records what each name refers to, but not the other way round yet.
- **Signature help** while typing a call's arguments.
