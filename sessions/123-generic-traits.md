# Sitting 123: generic traits

The 0.0.x row, sitting 9 of about 9: the last item on the TODO list apart from `Slot`.

**Goal:** traits with type parameters, `trait Convert<T>`, implemented with arguments and used through bounds.

**Done when:**
- `impl Convert<Int64> for Raw` and a generic `impl` run;
- bounds with written and inferred arguments run;
- a default body that uses the trait's parameter runs;
- wrong argument counts, mismatched signatures and unmet bounds are errors;
- `cargo test` passes.

## Done

- **Syntax:**
  - **`TraitRef { name, args }`:** a trait named with its type arguments, used for bounds (in `<...>` and `where`). `impl Convert<Int64> for Raw` keeps its arguments in `Extend::trait_args`.
  - **Traits:** `ItemKind::Trait` has `generics`, so `trait S<T>` is no longer a parse error.
  - **Arguments:** a trait's arguments must be types (`E0202`). `dyn Convert<Int32>` is `E0190`, with a help to use a bound.
  - **`>>`:** `<C: Convert<Int64>>` ends with `>>`, which `parse_generics` now splits as type arguments already did.
  - **Printing:** the printer shows the new forms.
- **Resolver:**
  - **Scope:** a trait's parameters are in scope in its methods, as hidden parameters 1.., after `Self`. Bounds and constant parameters on them are `E0190`.
  - **Arguments:** bound and `impl` arguments are resolved as types.
  - **Order:** type parameters are now declared before their bounds are resolved, so `<T, C: Convert<T>>` and `<C: Convert<T>, T>` both work.
  - **Two `impl`s:** a second `impl` of a generic trait for a type is still `E0113`, now with a note that it's a current limit.
- **Types:**
  - **Bounds:** `Bound::Trait(DefId, Vec<Ty>)` carries the arguments. A trait method's `Self` bound has the trait's own parameters, so default bodies can use them.
  - **Argument counts:** `E0202` after `impl` and in bounds, with a help showing the form. Built-in traits take none.
  - **Signatures:** a trait method's signature starts with `Self` and the trait's parameters, and `FnSig::trait_` records the trait. `Types::impl_args` holds each `impl`'s arguments, keyed by trait and type.
  - **`impl` checking:** it substitutes the arguments for the trait's parameters, so a wrong return type says "returns `Int32` here, but `Int64` in `Convert`".
  - **`implements`:** it compares arguments. `E0212` names the trait with them (`Convert<Int64>`), and so does its help.
  - **Calls:** `instantiate` takes a trait method's arguments from the receiver's `impl` or bound (`trait_args_of`). A bound's arguments that are other type parameters are decided by the type's `impl`, through the projections used for associated types (`Projection::arg`).
- **AIR:** a call through a bound skips the trait's arguments when it maps to the implementation's own type parameters.
- **Tests:**
  - **Run:** `run/generic-traits`.
    - **Impls:** two types implement `Convert` with different arguments, a generic `impl` uses the block's parameter, and a two-parameter `Mix` is implemented.
    - **Bounds:** a written `Convert<Int64>` and an inferred `C: Convert<T>`.
    - **Defaults:** a default body using `T`, and an override of it.
  - **Errors:** `types/generic-traits` (`E0211`, `E0201`, `E0212`), `types/generic-trait-args` (`E0202`), `types/generic-trait-dyn` (`E0190`), `resolve/generic-traits` (`E0190`, `E0113` with its note).
  - **Parser:** `generic_traits` in `aether_syntax/tests/items.rs`, and two new error cases.
- **Docs:**
  - **SPEC:** new F.14, with F.5's and F.8's "not yet" pointing to it.
  - **The guide:** a "Generic traits" section in `basics/traits-and-generics.md`, with a TODO box for what's left.
  - **`README.md`:** generic traits moved from the TODO list to the features.
  - **PLAN:** the check-in.

## Decided

- **One `impl` per type for now.** Methods are found on a type by name, so `Convert<Celsius>` and `Convert<Kelvin>` on one type would need choosing an `impl` by the expected type. That's a larger change to method lookup, left for later. The common case, each type converting to one thing, works.
- **Arguments a bound leaves open come from the `impl`.** `first<T, C: Convert<T>>(&raw)` decides `T` from `Raw`'s `impl`, through the same mechanism as associated types, so no annotation is needed.

## Not done

- **Several `impl`s of one generic trait** for a type (`E0113`).
- **Trait objects of generic traits** (`&dyn Convert<Int64>`, `E0190`).
- **Bounds and constant parameters** on a trait's parameters (`E0190`).
- **What's left of the 0.0.x row:** `Slot<dyn Sensor, 64>` (README TODO) and the second planned `thread.scope` sitting.
