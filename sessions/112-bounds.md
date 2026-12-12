# Sitting 112: bounds

The language-features row, sitting 7 of about 9, and the second of four on traits.

**Goal:** `fn total<T: Shape>(xs: &[T])` calls `x.area()` on its values; each call's type argument must implement `Shape`; and each instance calls its type's implementation.

**Done when:**
- bounds parse after a parameter and in `where`;
- a bounded parameter has its traits' methods and associated functions;
- calls are checked against the bounds;
- instances call the right implementation, including in the browser.

## Done

- **Syntax:**
  - `GenericParam::bounds` holds `T: Shape + Named`. `FnDecl::where_` holds `where T: Shape, U: Named` (`WherePred`), parsed after the effects.
  - `where T.Output: Debug` is `E0190` (associated types). The printer shows both.
- **Resolver:**
  - **Bound names** resolve as traits through the module's scope, with the usual unknown-name and not-a-trait errors.
  - **Built-in traits:** a bound naming one (`Eq`, `Copy`, `Debug`, ...) is `E0190` until the derives become traits (113).
  - **`where`:** the parameter must be a type parameter of the function or its `extend` block (`E0111`).
  - **Where bounds aren't allowed:** on a struct's, an enum's or a trait method's parameters they're `E0190`.
  - **`T.make()`:** a type parameter is accepted as the receiver of a call, for associated functions.
- **Types:**
  - `FnSig::bounds` lists each parameter's traits, from both places.
  - **In the checker:**
    - **Lookup:** `user_method` on `Ty::Param` searches its bounds' trait methods, and `named_type` gives `T` as a type.
    - **`Self`:** `instantiate` binds a trait method's `Self` (its parameter 0) to the receiver.
    - **Call checks:** calls with bounds are queued and checked in `finish` once inferred. A type argument that doesn't implement a bound is `E0212`, with a help: write the `impl`, add the bound, or pass another type.
    - **Missing methods:** a method or function a parameter's bounds don't give is `E0204`, with a help naming the traits that declare it.
- **AIR:** a call to a trait method is redirected in each instance to `Self`'s implementation, found by name among the type's methods. Its type arguments are the type's followed by the method's own.
- **Effects:** the effects pass sees trait methods. A call through a bound has the trait's declared `hw`, `raise`, `block` and `alloc`, so a public generic function must declare them (`E0401`).
- **Tests:**
  - **Run:** `tests/ui/run/bounds.ae` covers:
    - a bound on a slice's element and in `where`;
    - two bounds, and a bounded function calling another;
    - a bounded `extend`;
    - methods by reference, `&var` and value;
    - `T.make()`, and a trait method's own constant parameter.
  - **Check:** `tests/ui/types/bounds.ae`, `tests/ui/resolve/bounds.ae` and `tests/ui/effects/trait-bounds.ae`.
  - **Parser:** `bounds_and_where` and new `error_messages` cases.
  - **Browser:** the build program calls through a bound, run in Node.
- **Docs:**
  - SPEC: a new F.6 and the `E0212` row, plus updates to F.1 and F.5.
  - `aether explain E0212` and the diagnostics index.

## Decided

- **Calls through bounds are resolved per instance** in AIR, from the `Self` the instance knows. No new AIR or backend features, and no dispatch at run time.
- **A trait method's effects are its declaration.** An implementation can't use more (`E0211`), so the declaration is a safe summary for any of them.
- **Bounds go on functions and `extend` blocks, not on structs.** They're checked where code needs them, which keeps struct types simple. A trait method's own parameters can't have bounds yet, because comparing an `impl` would then need bound comparison.

## Not done

- **Built-in traits as bounds** (`T: Eq`, `T: Copy`, `T: Debug`) come in sitting 113.
- **Associated types** (`type Output`, `T.Output: Debug`) come in sitting 114.
- **Calls through a trait's name** (`Shape.area(x)`) stay `E0204`.
