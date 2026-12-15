# Sitting 119: default method bodies

The 0.0.x row, sitting 5 of about 9.

**Goal:** a trait's method can have a body, which implementations that leave the method out get.

**Done when:**
- a default runs for each type that takes it, and calls the type's overrides;
- default bodies are checked like generic functions;
- an `impl` may leave defaulted methods out;
- `cargo test` passes.

## Done

- **Syntax:** `FnDecl.has_body` says whether a body was written. A trait's method may now have one, where it was `E0190` before. `extern` functions have none.
- **Types:**
  - **`Self: Trait`:** a trait's method has `Self` (its parameter 0) bounded by the trait (`lower::bounds`), so `self.area()` and `Self.sides()` in a default resolve through the bound.
  - **Body:** the default is checked with `self` as `Self` (or `&Self`), and `Self` in an expression names it (`named_type`).
  - **Fields:** a field of `Self` is `E0204`, with a help to declare a method.
- **`impl` blocks (`traits.rs`):** a method with a default isn't reported missing. An override is compared with the trait's signature as before.
- **Calls:** method lookup on a struct or enum falls back to the defaults of the traits it implements. The call is then a call of the trait's method with `Self` as the receiver's type, as through a bound.
- **AIR:**
  - **Instances:** for a call whose type doesn't override the method, the trait's method is built as an instance for that type (`Self` replaced). Its name is `module.Trait.method`, with the type arguments.
  - **Overrides:** calls in the body go through the same dispatch, so they reach the type's overrides.
- **Analyses:**
  - **Moves:** checked on default bodies.
  - **Effects:** a default body is walked on its own, since a trait method's summary is what it declares. It must keep to that even when private. That's a new kind of `E0401`, "default method `twice` performs effects not declared in its signature", with a note on why.
- **Tests:**
  - **Run:** `run/default-methods` covers defaults taken by a struct and a generic struct, overrides, a default calling a default that calls an override, `Self.sides()`, and calls through a bound.
  - **Errors:** `types/default-methods` (a field of `Self`, a wrong type, a method without a default left out) and `effects/default-methods`.
  - **Parser:** the parser test prints a default body.
- **Docs:**
  - **SPEC:** F.5 now covers default bodies;
  - **The guide (`basics/traits-and-generics.md`):** an example;
  - **`README.md`:** the TODO line;
  - **PLAN:** the check-in.

## Decided

- **Check once, build per type.** The body is checked once as generic code over `Self: Trait`, not for each type. So a default can't use a type's fields or its `extend` methods, only the trait's methods, as in Rust.
- **Declared effects bind the default,** because a call through a bound counts the trait's `uses` and never looks at the body.

## Not done

- **`@derivable` traits:** the guide's derives through reflection over fields (`extending/operators-literals-derives.md`) are still design only.
- **Super-traits:** there are none, so a default can't call a method of another trait.
