# Sitting 114: associated types

The language-features row, sitting 9 of 9, and the last of four on traits.

**Goal:** the guide's `trait Sensor { type Output ... }` works: `type Output = Celsius` in each `impl`, `Self.Output` in signatures, and `fn log_all<S>(...) where S: Sensor, S.Output: Debug`. Then close the row.

**Done when:**
- associated types parse, resolve and are checked in `impl` blocks;
- `T.Output` works in generic functions and `extend` blocks, with `where` bounds;
- calls decide them, and instances run, in the simulator and in the browser.

## Done

- **Syntax:**
  - `ItemKind::AssocType` is `type Output` in a trait. An `impl` block accepts `type Output = Celsius` (a `TypeAlias` item); `extend` still doesn't (`E0101`).
  - `WherePred::assoc` holds `Output` in `where T.Output: Debug`.
  - Bounds and defaults on a trait's `type` are `E0190`, with helps.
  - The printer shows `(type Output)` and `(where T.Output Debug)`.
- **Resolver:**
  - `Resolution::trait_types` lists each trait's associated types. Each `impl`'s `type Output = ...` is a type alias definition, a member of the block, listed in `Resolution::impl_types` by trait and type.
  - **Hidden parameters:** each function gets one hidden type parameter per associated type of its type parameters' traits (including its `extend` block's and, in a trait, `Self`'s). They come after its written ones, and are recorded in `Resolution::assoc_params`.
  - **Paths:**
    - `T.Output` and `Self.Output` in types resolve to that hidden parameter, or in an `impl`, to the block's alias.
    - Anything else is `E0111`, with a help: bound the parameter, name it in the `impl`, or (in `extend`) that it only works in traits and `impl`s.
  - **`where T.Output: Debug`** is resolved after the associated types are known.
  - **Duplicates** (a type declared or named twice) are `E0113`.
  - **Fix:** removed a stray doc comment line on `impl_trait`.
- **Types:**
  - `FnSig::assoc` lists the hidden parameters. `generics` names them `T.Output` (`lower::fn_generics`), and `bounds` holds `where T.Output: ...`. An `impl` alias lowers like any type alias (`alias` now reads block members).
  - **At each call,** the checker records a projection: `S.Output` is the hidden variable, once `S` is known. Projections are settled after each call and in `finish`:
    - for a struct or enum, from its `impl` (`traits::project`, which substitutes a generic `impl`'s arguments);
    - for the caller's own type parameter, its own hidden parameter.
  - **`check_impls`** compares methods with `Self.Output` replaced by the block's type. A missing or extra associated type is `E0211`.
  - **Messages:** a missing bound on `S.Item` says to add `where S.Item: Ord` (in the checker and the moves pass), since `<S.Item: Ord>` isn't valid syntax.
- **AIR:** instances carry the hidden arguments like any others (`first<Counter, Int32>`). The trait-method redirect drops the trait method's hidden arguments, and works out the implementation's own from `traits::project`.
- **Tests:**
  - **Run:** `tests/ui/run/assoc-types.ae`, with the trait from `auxiliary/sources.ae`. It covers:
    - `S.Item` in results and tuples;
    - `where S.Item: Copy`, `Ord` and `Debug`;
    - a generic `impl` (`type Item = T`);
    - `Result<Self.Output, E>` over slices of sensors;
    - an `extend` block returning `T.Item`.
  - **Check:** `tests/ui/resolve/assoc-types.ae`, `tests/ui/types/assoc-types.ae` and `tests/ui/moves/assoc-types.ae`.
  - **Parser:** the new `associated_types` test, and updated `error_messages` cases.
  - **Browser:** the build program calls `label_of<N: Named>() -> N.Label`, and runs in Node.
- **Docs:**
  - SPEC: a new F.8, with F.1, F.5 and F.6 updated.
  - PLAN: the row is marked done, and what's left of traits is under "Deferred until after M3".

## Decided

- **An associated type is a hidden type parameter.** Inside the function it's a `Ty::Param` like any other, with bounds from `where`. Each call fills it in from its type argument's `impl`. So it needs no new kind of type, no normalisation in AIR or the backends, and each instance is an ordinary instance.
- **Every associated type of a parameter's traits gets one**, used or not. That's simpler than tracking uses, and a parameter's traits seldom declare many.
- **Two traits on one parameter declaring the same name:** the first trait's type wins for now. A way to say which one is meant can wait until someone needs it.
- **Bounds go in `where`, not in the trait.** `type Output: Debug` would have to be checked in every `impl` and assumed in every use; `where` covers the uses.

## Not done

- **Not in the language yet:**
  - bounds and defaults on a trait's associated types (`E0190`);
  - generic traits;
  - `T.Output.Inner`.
- **Two traits on one parameter** declaring the same associated type: the first wins, with no error.
- **Noticed, not changed:** `{c:?}` on a quantity prints the number without its unit (`20`, where `{c}` prints `20 °C`), in non-generic code too.
- **The row is done in its 9 sittings (106–114).** Function types and closures, iterator adapters and the rest of traits are under "Deferred until after M3". The next row is the owner's choice.
