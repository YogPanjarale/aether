# Sitting 108: generic structs and enums

The language-features row, sitting 3 of about 13; generic types, 1 of 2 (the split is in `sessions/106-generics.md`).

**Goal:** `struct Pair<A, B>` and `enum Shape<T>`, usable everywhere a struct or enum is: literals, patterns, generic functions, channels, task state, derives and reports.

**Done when:**
- generic structs and enums check, build and run, each set of type arguments with its own layout;
- their arguments are inferred where they're used without them;
- mistakes are reported where they are, and methods on them are rejected until sitting 109.

## Done

- **Parser:** `struct Name<T, ...>` and `enum Name<T, ...>`, through sitting 106's `parse_generics`. The AST's `Struct` and `Enum` items have `generics`, and `aether debug parse` prints them. Packets still reject them.
- **Resolver:** a struct's or enum's type parameters are declared in a scope around its fields or payloads, with the helper `type_params` that functions now share.
- **Types:**
  - **The type itself:** `Ty::Adt(DefId)` is now `Ty::Adt(DefId, Vec<Ty>)`, the arguments in the order of the type parameters. Fields and payloads keep `Ty::Param`, and every place that reads them substitutes: field access, struct literals, struct patterns, enum payloads and `layout`. `unify` and `resolve` look into the arguments. `display` shows `Pair<Int32, Str>`.
  - **Written types:** `lower::adt_use` checks the arguments. Too few, too many, a value or a named argument is `E0202`. `lower::type_params` gives any definition's type parameters from the AST.
  - **Inference:** `Cx::fresh_args` gives a bare generic type (`Pair { ... }`, `Shape.Circle(x)`, a pattern) an open variable per parameter. `Cx::adopt` takes the arguments of the type wanted instead, when there is one, so a wrong value is reported at the value. An undecided parameter reports "the type parameter `T` of `Shape` isn't known here", with a hint for types and another for functions.
  - **Derives:** a derive on a generic type is checked with its parameters assumed to support the trait. A use supports it when its arguments do too.
  - **Methods** of a generic type are `E0190` for now.
- **Moves:** a derived `Copy` that an argument rules out says so: "`Cell` is `Copy` only when its type arguments are, and `Pair<Int32, Int32>` is not".
- **AIR:** generic definitions aren't declared up front. `Cx::ty` declares an instance the first time it meets one (`adt_instance`), with field types substituted and its own `Copy`. Inside a generic function's instance, the arguments go through that function's substitution first. Nesting deeper than 32 instances stops, so a type that keeps growing can't loop.
- **Backend:** debug printing shows `Cell { value: 7 }`, without the arguments. DWARF names keep them (`Cell<UInt8>`).
- **Bug fixed:** `==` between two generic values compared their types before unifying the inferred arguments (`Cell<?1>` against `Cell<?2>`), so `a == b` failed. Both sides are now unified and resolved first.
- **Tests:**
  - **Run:** `tests/ui/run/generic-types.ae` covers generic functions over generic types, patterns, `==`, a generic message in a channel and generic task state. It runs in the JIT and linked.
  - **Check:** `tests/ui/types/generic-type-arguments.ae` (written types), `tests/ui/types/generic-types.ae` (bodies, and the method rejection), `tests/ui/moves/generic-types.ae` (derived `Copy`), and more cases in `tests/ui/resolve/generics.ae`.
  - **Browser:** a generic struct in `tests/ui/browser/generics.ae`, which the build test runs in Node.
- **Docs:** SPEC section 4's note and a new F.2. PLAN check-in.

## Decided

- **Arguments on `Ty::Adt`**, rather than a new variant for instances. Changing its shape made the compiler list every place that handles a struct or enum (about 35), so none was missed.
- **Instances declared on demand in AIR,** rather than collected beforehand. A type is only declared when something uses it, which is also how function instances work since sitting 106.
- **Derives hold per use,** like Rust's derives with implied bounds. Until traits exist there's no other way to say "`Copy` when `T` is".

## Not done

- **Methods on generic types** (`extend Pair` with `Self` as `Pair<A, B>`): sitting 109.
- **Recursive types:** a struct or enum that contains itself isn't rejected by `aether check`. That's true of plain types too, before this sitting. Generic ones stop at 32 levels in AIR rather than loop. A proper check (`E0117` or similar) is worth a small sitting.
- **Generic packets** stay rejected: a packet's wire layout is fixed by its declaration.
