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

## Fixed after the owner tried it

- **Private members:** `listener.` offered `net.tcp`'s private fields `fd` and `key`. Another module's private fields and `extend` methods are now left out, with a test.
- **Services and built-in types:** `log.` gave nothing, because services and built-in types have no methods table. The services' functions are now a table, `SERVICE_FUNCTIONS`, shared with the checker's "its functions are"; built-in types' functions (`Vec.new`, `UInt8.clamp`) are listed by `type_functions`. Both are tested.
- **A sweep of the owner's "list such possible issues, test them and fix":** a probe of 41 cases (`self.`, `Self.`, chains, built-in types' values, tasks' channels, pools, peripherals and state, trait objects and bounds, struct literals, scopes of `for`, `match`, `if let` and closures, shadowing, mid-word, non-ASCII, `web.dom`, comments and strings). It found nine that didn't work, now fixed and tested:
  - **Traits:** a trait's default methods on a type that implements it (`twice` on a `Square`), and a type parameter's bounds' methods (`t.` with `T: Shape`).
  - **Struct literals:** a field's name gives the fields not written yet, with or without a partial name.
  - **Tasks:** a channel gives `tx` and `rx`; `board.` in `owns` gives the board's peripherals, from the checker's board table, now shared through `Builtins`.
  - **Iterators:** `names.iter().` gives `map`, `filter`, ... `collect_bounded`, from the checker's own list. An iterator can't be kept, so the field form leaves it untyped; an empty answer after `.` is retried with the name as a method call.
  - **`default`:** offered on a type with `@derive(Default)` or `impl Default`.
  - **Locals' types:** when an expression's type wasn't recorded, a local's own type is used.
- **The owner's report:** "`listener.` only gives words that match". The compiler and the installed extension both give `port`, `accept` and `close` there, checked by running the installed extension's provider against the compiler. VS Code was most likely still running 0.3.0, which has no completion, so it fell back to words from the file. A reload loads 0.4.0.

## Not done

- **Snippets,** such as arguments filled in for a function.
- **Types of locals in broken code:** after a syntax error such as an unclosed call, locals may be listed without their types.

With this, the dev-tooling work the owner asked for (hover, go to definition, completion) is done. Benchmarks against C and Rust for the README are next, as the owner asked.
