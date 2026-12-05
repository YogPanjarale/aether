# Sitting 11: name resolution, and the pace check

**Goal:** `aether check` loads a whole program (the entry file plus everything it imports) and decides what every name means. Misspelled names, missing modules, private items and duplicate definitions get clear errors. The type checker (sittings 12–19) starts from the result instead of from raw names.

**Done when:**

- **Loading (SPEC 1, 3.1):**
  - `import a.b` loads `a/b.ae` relative to the entry file's directory.
  - Each file is parsed once, and import cycles are fine.
  - `boards.SimSat` is built in (Appendix B). A user file with a standard module's name is `E0112`.
  - A missing module is `E0112`, pointing at the import.
  - Diagnostics name each file as SPEC 12.1 says: the entry path's directory joined with the import path.
- **Module scope:**
  - Items can refer to each other in any order.
  - Two items, or an item and an import, with the same name is `E0113`, with a secondary label on the first.
  - `import m.{A, B}` binds items; a missing item is `E0112`, and a private one `E0114`.
  - `m.item` through a module import is checked the same way.
- **The prelude:** built-in types, quantity types, `Option`/`Some`/`None`/`Result`/`Ok`/`Err`/`Full`, `Vec`, `Ring`, `Channel`, `Pool`, `Owned`, `log`, `clock` and `fault_log`.
- **Local scopes:**
  - Parameters, `self` (methods only), and `let`/`var` with shadowing.
  - Patterns: a name that's a prelude variant or a constant is a constant pattern, otherwise a binding.
  - `if let`, `while let`, `match` arms and guards, `for`, and `let … else`, where the `else` block can't see the bindings.
- **Systems (SPEC 7):**
  - The channels and pools of a system, and in a task its `owns` and `state` names.
  - `board` only in `owns` and `board =`; elsewhere it's `E0190`, as SPEC 7.1 says.
  - `on ch.rx` names a channel of the system.
  - Duplicate tasks, channels, pools, `owns` and `state` are `E0113`.
- **Names in `log` format strings:** `{path}` resolves its first segment, with the label inside the string.
- **Also resolved:**
  - Types in every position; a name that isn't a type there is `E0111`.
  - `uses raise(F)`.
  - `extend T`, where `T` must be a struct or enum of the same module (`E0190` otherwise); duplicate methods are `E0113`.
- **Left to the type checker:**
  - Fields, methods, enum variants after a type (`Mode.Nominal`), and `.Variant`.
  - Associated functions (`Ring.new()`).
  - Attribute arguments, effect names other than `raise`, and channel overflow policies.
- **Output:** a table from each name's span to what it means, for the type checker. `aether debug resolve <file>` prints it, and UI tests use it with `//@ debug: resolve`.
- **`aether check`:** reports parse errors from every file, then resolution errors. A program without errors gets `E0001` "type checking is not implemented yet".
- **Tests:**
  - **Unit tests:** one per rule above.
  - **UI tests:** passing and failing programs, including multi-file ones. Their imported files live in `auxiliary/` directories, which the runner skips.
  - **The demo:** resolves with no errors.
  - **The syntax-error count:** the plan asks for 20+ syntax-error tests; confirm the count.
- **Pace check (PLAN check-ins):** compare sittings used with sittings planned, and apply the cuts only if M1 is behind.

## Done

**Built: a new crate, `compiler/aether_resolve`.**

- **`program.rs` (loading):**
  - Follows imports breadth-first from the entry file. Each file is loaded once, keyed by path, so import cycles are fine.
  - `boards.SimSat` is a built-in module.
  - Error cases, all `E0112`: unknown standard modules, user files that take a standard module's name (`boards/SimSat.ae`), and missing files.
  - Files are read through a `FileSystem` trait (`RealFs`, or `MemoryFs` for tests).
  - Imported files are named `entry-dir/path.ae` in diagnostics, as SPEC 12.1 says.
- **`resolve.rs` (four passes):**
  1. Collect each module's items.
  2. Bind imports, with `E0112`/`E0114` for missing and private items.
  3. Attach `extend` methods to their type, which must be a struct or enum of the same module (`E0190` otherwise).
  4. Walk every item with a stack of local scopes.
  - The result, `Resolution`, maps every name's span to a `Res`: a module-level definition, a module, a prelude name, a local, `self`, `Self`, `board`, or `Error` for a failed import.
  - It also records local declarations, each module's items and namespace, and each type's methods.
- **`builtins.rs`:** the prelude (SPEC 3.1: built-in and quantity types, `Some`/`None`/`Ok`/`Err`/`Full`, collections, `log`/`clock`/`fault_log`), and SimSat's members (Appendix B).
- **`dump.rs`:** the listing printed by `aether debug resolve`.

**Rules implemented:**

- **Errors:**
  - `E0111` for unknown names, with "a similar name exists" help. It uses an edit distance where a swap counts as one edit, case is ignored, and names under three characters get no suggestion.
  - `E0111` for names that aren't types where a type is needed.
  - `E0113` for duplicates, with "first defined here" on the other site. It covers items and imports, parameters, fields, variants, methods, tasks, channels and pools, `owns` and `state`, and bindings in one pattern.
- **Scopes:**
  - Shadowing.
  - `if let`, `while let`, `match` arms and guards, and `for`.
  - `let … else`, whose `else` block can't see the bindings.
  - Or-patterns share bindings.
- **Patterns:** a name that's a constant or a prelude variant matches that value; anything else binds.
- **Systems:**
  - Channels and pools are visible to all tasks; `owns` and `state` only to their own task.
  - `board` is allowed only in `board =` and `owns`. It's `E0190` in a task body and `E0111` outside a system.
  - `on ch.rx` must name a channel, not a pool.
- **Also resolved:** names in `log` format strings (`{count}`, with the label inside the string), `uses raise(F)`, `Self` in `extend`, and `self` only in methods.
- **Left for the type checker, as planned:** fields, methods, enum variants after a type, `.Variant`, associated functions, attribute arguments, other effects, and channel overflow policies.

**Driver:**

- `aether check` now loads and resolves the whole program.
- Errors from every file are printed, each against its own file's source, in load order.
- After 20 errors it prints `error: too many errors; stopping after 20` (SPEC 12.1 rule 7, not implemented until now).
- Parse errors stop before resolution; failed imports don't, and names from them stay quiet.
- A clean program gets `E0001` "type checking is not implemented yet".
- There's a new command, `aether debug resolve <file>`.

**Tests:**

- **Unit tests:** 21 in `aether_resolve/tests/resolve.rs`, one or more per rule, including the real demo through `RealFs`.
- **UI tests:** 6 in `tests/ui/resolve/`: a passing two-module program with its full listing, unresolved names, import errors (one inside an imported file), duplicates, system names, and the 20-error cap. Their imported modules live in `tests/ui/resolve/auxiliary/`, which the runner now skips.
- **Changed expectations:** `check/not-implemented` and `lex/all-literals` (the E0001 message).
- **Demo and m1 programs:** the demo and all ten `tests/ui/m1` programs resolve with no errors.
- **Guide blocks:** all 238 ran through `debug resolve` with no panics.
- **Syntax-error tests:**
  - 11 failing parse UI files with 27 rendered errors;
  - 9 failing lexer UI files with 14;
  - the parser's error-message unit tables.

  That passes the plan's 20+.

**Decisions (recorded in SPEC):**

- **3:** a module has one namespace for its items and imports.
- **6.4:** the constant-pattern rule.
- **12.1:** files are ordered by load order.

**Left for later:**

- **Or-patterns:** names bound in only some alternatives aren't reported yet. With an or-pattern, repeated names are treated as shared.
- **Resolution keys:** resolutions are keyed by span rather than by node ids. That works because every name has its own span. If the type checker needs ids, they can be added to the AST then.
- **Attribute arguments:** `@repr(UInt8)` and others are not resolved yet.

**Pace check:** sittings 1–11 took 10 sessions, so M1 is one sitting ahead. No cuts. Recorded in `PLAN.md`.

**Time:** one sitting.
