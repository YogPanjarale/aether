# Sitting 120: `Default`

The 0.0.x row, sitting 6 of about 9.

**Goal:** the guide's `Default` trait.
- `T.default()` in generic code;
- `@derive(Default)` on structs;
- `impl Default for T` for a type's own values.

**Done when:**
- a derived default, an `impl`'s, and a number's all run through `T.default()`;
- what doesn't have `Default` is an error with a help;
- `cargo test` passes.

## Done

- **Resolver:**
  - **Bound:** `Default` is a built-in bound now, where it was `E0190` before.
  - **`impl Default for X`:** recorded in `Resolution::default_impls`. Its methods are the type's, as in `extend`, and as visible as the type. Two of them for one type is `E0113`. A module that declares its own `Default` trait keeps it.
- **Types (`attrs.rs`):**
  - **The trait:** `Trait::Default` is a derive and a bound.
  - **What has it:**
    - numbers and quantities;
    - `Bool`, `Char` and `Option`;
    - tuples and arrays of types that have it;
    - structs that derive it or `impl` it;
    - bounded parameters.
  - **Derives:** an enum deriving it is `E0304`, with a help to write the `impl`. The note listing derivable traits says "types can derive ..." instead of "M1 can derive ...".
- **`impl Default` blocks (`traits.rs`):**
  - **Shape:** just `fn default() -> X`. A different signature, another method, an associated type or a missing `default` is `E0211`.
  - **Effects:** `default` can't have any (`E0211`), since `T.default()` in generic code has nowhere to declare them.
- **Checker:**
  - **Calls:** `X.default()` with no user method checks `Default`, and gives an `X`. Without it, it's `E0201`, with a help to derive it, write the `impl` (for a struct) or add the bound (for a parameter).
  - **Bounds:** `E0212` at a call names the derive too.
- **AIR (`default_into`):**
  - **Values:** a constant zero, `false`, `'\0'` or `None`.
  - **Tuples, arrays and structs:** each part, or each field for a derived struct, then the aggregate.
  - **An `impl`:** a call of its instance.
  - **Generic code:** done per instance, from the expression's type after substitution.
  - **Fix:** a type parameter used as a receiver (`T` in `T.default()`) no longer counts as a value (`is_value`). Before, such calls went nowhere.
- **Tests:**
  - **Run:** `run/default` covers a struct deriving it with a nested `impl`, an array, an option and a tuple; generic `T.default()` for an `impl`, a number and a derive; and `fill` over an array.
  - **Errors:** `types/default` covers an enum derive, a field without it, a wrong signature, effects, an extra method, an empty `impl`, an unbounded `T.default()`, a call on a type without it, and an `E0212`.
  - **Updated:** `resolve/bounds` now uses `Clone` as the not-yet bound, and the derive note in `aether_types/tests/check.rs` changed.
- **Docs:**
  - **SPEC:** F.7 has the table row and a `Default` section;
  - **The guide (`basics/traits-and-generics.md`):** an example that runs;
  - **`README.md`:** the TODO now lists only generic traits under traits;
  - **PLAN:** the check-in.

## Decided

- **Built-in, not a trait written in Aether.** Numbers, tuples and arrays need it, and user traits can't be implemented for built-in types. `impl Default` is the exception that lets a struct choose its values.
- **No effects in `default`.** `T.default()` is resolved per instance, and generic code can't declare what an `impl` might do.
- **Enums don't derive it.** Rust's `#[default]` on a variant would be the way; until then the `impl` says which variant.

## Not done

- **Types without `Default`:** `Vec`, `Ring` and `Text`, which would need a capacity or heap known from the type.
- **Enums:** `@default` on a variant.
