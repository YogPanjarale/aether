# Sitting 130: completion as you type

The owner: "sure come to completion as type". Sittings 128 and 129 gave hover and go to definition; this adds VS Code's suggestion list.

**Done when:** typing `reading.` lists its fields and methods, typing elsewhere lists the names in scope, both on half-typed code, with tests on both sides.

## Done

- **`aether query complete <file> <offset> [--stdin]`** (SPEC 12.5) prints a list of `{"label", "kind", "detail", "docs", "group"}`. It's in `compiler/aether/src/query/complete.rs`.
  - **After `.`:**
    - a value's fields, its methods and its built-in methods, with types and signatures and the fields' `///` docs;
    - an enum's variants (with their payloads) and a type's functions without `self`;
    - a module's items (`tcp.`), only the `pub` ones from another module.
  - **Elsewhere:** locals in scope, nearest first, then the module's items and imports, built-in names and keywords, each with its type or signature and docs.
  - **Which locals are in scope:** the resolver records no scopes, so it's worked out from the AST. A local is offered if it's declared before the cursor, and every item, task, block, `for`, `match`, `if`, `while` or closure that holds its declaration also holds the cursor. A later local hides an earlier one with the same name, and a `let` doesn't see its own names.
  - **Half-typed code:** when the cursor isn't on a word, `__aether_complete` is put there first, so `reading.` becomes a field access the checker types, and `let y =` has a value. The placeholder never appears in the list.
  - **Nothing in comments or literals:** `//` comments, strings and character literals get an empty list.
- **`Builtins::names`:** the list of a type's built-in methods moved next to their signatures, shared by the checker's "its methods are" help and completion.
- **The extension** (0.4.0): a completion provider, triggered by `.` as well as by typing a word. It maps the kinds to VS Code's and sorts by group, then name.
- **Speed:** a query on the 277-line store example takes about 24 ms with the debug build, so running one per keystroke is fine at this size.
- **Tests:**
  - **Four Rust tests in `compiler/aether/tests/query.rs`:**
    - struct fields and methods after `r.`;
    - built-in `push` with its signature;
    - fields through a reference, with docs;
    - variants and a type's function after `Mode.`;
    - scope order, the `let`'s own name, locals of other functions, and comments.
  - **The extension:** a test of the provider's items, kinds, docs and sort order.
- **Docs:** SPEC 12.5, the extension's README and the PLAN check-in.

## Not done

- **Field names in a struct literal** (`Part { ` lists the names in scope, not `at` and `len`).
- **Methods from a type parameter's bounds** (`x.` where `x: T` and `T: Shape`).
- **Functions on built-in types** (`UInt8.`, `Vec.`).
- **Snippets,** such as arguments filled in for a function.
- **Types of locals in broken code:** after a syntax error such as an unclosed call, locals may be listed without their types.

With this, the dev-tooling work the owner asked for (hover, go to definition, completion) is done. Benchmarks against C and Rust for the README are next, as the owner asked.
