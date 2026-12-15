# Sitting 125: the rest of traits

Chosen by the owner after the 0.0.x row: "do rest of trait and come to smaller deferred items". The rest of traits in "Deferred until after M3" was bounds on associated types and quantities as `Numeric`. SPEC F.7 also listed `Default` for collections.

**Goal:**
- bounds and defaults on associated types (`type Output: Debug = Int32`);
- `Default` for collections;
- a decision on quantities as `Numeric`.

## Done

- **Syntax:**
  - **`ItemKind::AssocType`:** it has `bounds` and a `default`, and the parser reads `type Output: Debug + Copy = Int32`.
  - **Old errors removed:** the two `E0190`s ("bounds on an associated type", "default associated types") are gone.
  - **Tests:** a printer test, `associated_type_bounds_and_defaults`, replaces the two error cases.
- **Resolver:** the bounds and default are resolved in the trait's scope, with `Self` as the trait.
- **Types:**
  - **`Types::assoc`:** `AssocDecl { bounds, default }`, keyed by trait and name. It is lowered before the signatures, in terms of the trait's parameters (`Self` is 0).
  - **Hidden parameters:** every `T.Output` in a function takes on the declared bounds, with `T` for `Self` and `T`'s bound arguments for the trait's parameters. So `{v:?}` and copies need no `where` clause.
  - **`impl` checking:** each associated type is checked against the bounds, using a new free `traits::meets`. A failure is `E0212` at the block's `type Output = ...`, or at the trait's name for a default, with a help saying which.
  - **Defaults:** a type the block leaves out takes the default. `traits::project` falls back to it, so calls decide `T.Unit` from it, with `Self` substituted.
  - **`Bound::subst`:** new.
  - **`Default`:** `Vec`, `Ring`, `List`, `Text` and `HashMap` have it, and `default_into` builds the empty collection.
- **Tests:**
  - **`run/assoc-bounds`:** a `Debug + Copy` bound used without `where`, a default taken and one overridden, and a `Self` default decided per call.
  - **`types/assoc-bounds`:** `E0212` for a named type and for a default, and `Ord` not given by a `Debug` bound.
  - **`resolve/assoc-defaults`:** `Self.Unit` in an `impl` that takes the default.
  - **`native/default-collections`:** a struct with all five collections derives `Default`, and the list grows afterwards from `main`. Both sims give the same output.
- **Docs:**
  - **SPEC:** F.8 and F.7.
  - **The guide:** a paragraph in `basics/traits-and-generics.md`.
  - **PLAN:** the check-in.

## Decided

- **Quantities as `Numeric`: not done, a question for the owner.**
  - `Numeric` promises `*`, `/` and `%` between two `T`s giving a `T`. For quantities that's false: `Meter * Meter` is an area, and `Meter / Meter` is a plain number.
  - Temperatures don't even add, because they are affine: `Celsius + Celsius` is an error.
  - Making quantities `Numeric` would type generic code wrongly. The honest way is a separate trait for what quantities do support, such as `+` and `-` between two `T`s and scaling by a number, which is a design choice.
  - The guide's row ("implemented by numbers and quantities") and its `average` example (`/ xs.len() as T`) don't fit quantities as written.
- **A default is checked where it's taken.** A trait's default that doesn't meet its own bounds is reported at each `impl` that takes it, rather than at the trait, because it could depend on `Self`.
- **No `@default` variant.** `impl Default for Mode` already gives an enum its default. The attribute would need attributes on variants in the parser, which is more than it's worth now.

## Not done

- Quantities as `Numeric` (above).
- A `@default` variant for enums.
- `Self.Output` in an `impl` that takes the default, and `Counter.Output` for a named type.
- Several `impl`s of one generic trait per type, and `dyn` of generic traits (from sitting 123).
