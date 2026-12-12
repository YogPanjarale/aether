# Sitting 111: traits and `impl`

The language-features row, sitting 6 of about 9. It's the first of four on traits and bounds:
- **111:** traits and `impl`;
- **112:** bounds;
- **113:** the built-in derives as traits;
- **114:** associated types and wrap-up.

**Goal:** `trait Shape { fn area(&self) -> Int32 }` and `impl Shape for Square { ... }`, with every `impl` checked against its trait and calls going straight to the implementation.

**Done when:**
- traits and `impl` parse, resolve, check and run, for plain and generic types, with the trait in another module;
- every mismatch between an `impl` and its trait is reported with the trait's declaration;
- programs with traits build for the browser and the board.

## Done

- **AST and parser:**
  - `ItemKind::Trait { name, items }`. A trait's methods are signatures that end at the line, kept as `FnDecl`s with empty bodies.
  - `impl Trait for Type<A, B> { ... }` is `ItemKind::Extend` with `trait_: Some(..)`, so everything that handles `extend` methods handles it.
  - `E0190` for default bodies, associated types and `trait S<T>`. `E0101` for `impl<T>`, a missing `for`, and items other than functions.
  - `trait` and `impl` are no longer "not in M1".
- **Resolver:**
  - **New kinds:** `DefKind::Trait`, and `DefKind::TraitMethod { trait_ }` for each signature, listed in `methods` under the trait. The loops that build bodies ignore them.
  - **`impl` blocks:** resolved to their trait and recorded in `Resolution::impls`.
    - An unknown trait, a non-trait, or the same trait twice for a type is reported. A repeated block's methods aren't re-reported.
    - Method names are checked across all of a type's `extend` and `impl` blocks. Before this, two `extend` blocks could both define a method, and calls took the first.
    - An `impl`'s methods are as visible as the trait.
    - `impl` on a built-in type says so.
  - **`Self`:** inside a trait it resolves to the trait, and becomes the hidden type parameter 0 of its methods (`generic_params` adds it, like an `extend` block's parameters).
- **Types:** `traits::check_impls` runs after constant evaluation, so lengths in signatures compare as values. For each `impl` it reports `E0211`:
  - a missing method (help: its signature);
  - an extra one (help: move it to `extend`);
  - a different `self`, `async`, own parameters, parameter count, parameter type or return type, comparing against the trait's signature with `Self` replaced by the type and its own parameters by the method's;
  - more effects than the trait declares, including `raise` fault types.
- **The checker:** `Shape.area()` through a trait is `E0204`, with a help depending on whether the method takes `self`. A trait used as a value is `E0201`.
- **Found on the way:** a struct, enum, packet or alias name used as a value (`let t = Square`) was accepted silently. It's now `E0201` ("`Square` is a type, not a value"), and no test or example relied on the old behaviour.
- **Tests:**
  - **Run:** `tests/ui/run/traits.ae` with `auxiliary/shapes.ae` covers:
    - a trait from another module implemented for a struct and a generic struct;
    - `&var self` and by-value methods, `Self`, an associated function and an empty trait;
    - a constant parameter on a trait method, and `impl` beside `extend`.
    It runs in the JIT and linked.
  - **Check:** `tests/ui/types/impls.ae` (mismatches) and `tests/ui/resolve/traits.ae` (names).
  - **Parser:** `traits_and_impls` and new cases in `error_messages` in `aether_syntax/tests/items.rs`.
  - **Builds:** `tests/ui/browser/generics.ae` and `tests/ui/boards/generics.ae` now call trait methods, so the Node and RP2040 build test covers traits.
- **Docs and tools:**
  - SPEC F.5, the `E0211` row, and the M1 table's line.
  - `aether explain E0211` and the guide's diagnostics index.
  - The VS Code grammar colours a name after `trait` and `impl`.

## Decided

- **`impl` reuses `extend`.** The methods are ordinary methods of the type, so calls, generic types, instances, effects and the backend needed nothing new, and dispatch is static by construction.
- **`Self` is a hidden parameter 0 of a trait's methods.** Comparing an `impl` is then substitution, and bounds (112) can use the same signatures with `Self` as `T`.
- **The trait's name comes from the module's scope.** `impl shapes.Shape for X` isn't accepted: import the trait.
- **An `impl` goes in the type's module, like `extend`.** That's the simplest rule against two modules implementing the same trait for the same type.

## Not done

- **Calls through a trait**, bounds, the derives as traits, and associated types come in sittings 112–114.
- **Durations in `block(...)`** aren't compared between an `impl` and its trait, only the effect's name.
- **`dyn Trait`, default method bodies and generic traits** are rejected with `E0190`.
