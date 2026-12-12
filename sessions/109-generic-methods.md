# Sitting 109: methods on generic types

The language-features row, sitting 4 of about 13; generic types, 2 of 2 (the split is in `sessions/106-generics.md`).

**Goal:** `extend` blocks for generic structs and enums, which sitting 108 rejected.

**Done when:**
- methods, associated functions, `Self`, async methods and methods with their own type parameters work on generic types;
- they're built per set of type arguments and run in the JIT and linked;
- mistakes in the `extend` header are reported.

## Done

- **Syntax:** `extend Pair<A, B> { ... }`. The AST's `Extend` has `generics`, which the printer shows.
- **Resolver:** the block's type parameters are declared in a scope around its functions, with indices 0..n. A function's own continue from n (`type_params` takes an offset). A function's own parameter that reuses a block name is `E0113`.
- **Types:**
  - **Combined parameters:** `lower::type_params` gives a method its block's parameters followed by its own, and `FnSig::outer` says how many are the block's.
  - **`Self`** in the block lowers to `Pair<A, B>`. `lower::self_args` finds the enclosing `extend` by span, so the names are the ones written there.
  - **Header check:** an `extend` that names a different number of parameters than its type has is `E0202`, with the form to write.
  - **Calls:** `Cx::instantiate` takes the type a method is called on and unifies the block's variables with its arguments. A wrong use of a method's result is reported against the receiver's types. An associated function infers them from its arguments or the type wanted.
  - **Bodies:** a method's `self` is `Pair<A, B>` with the block's parameters. Sitting 108's rejection of methods on generic types is removed.
- **AIR:** a method's `self` parameter is `Pair<A, B>` in terms of the block's parameters, which the instance's substitution replaces. Methods of generic types are generic functions from sitting 106's point of view: built per instance, async ones included.
- **Tests:**
  - **Run:** `tests/ui/run/generic-methods.ae` covers associated functions, `self`, `&var self`, a method with its own `<C>`, a method called inside a generic function, `Self { ... }`, `Self.Variant`, and an async method. It runs in the JIT and linked.
  - **Check:** `tests/ui/types/generic-extend.ae` (header counts), `tests/ui/types/generic-types.ae` (methods' results checked against the receiver's types, in place of the old rejection), and `tests/ui/resolve/generics.ae` (a reused block name).
- **Docs:** SPEC F.2's "not yet" and a new F.3. PLAN check-in, closing generic types.

## Decided

- **`extend Pair<A, B>` names the parameters,** as Rust's `impl<A, B> Pair<A, B>` does, but without repeating them. A bare `extend Pair` for a generic type would leave the methods with no way to name `A`. The names are the block's own, so `extend Pair<X, Y>` works too.
- **The block's parameters come first in a method's list,** so `Pair.with<UInt8, Str, Float32>` reads as the type's arguments, then the method's.

## Not done

- **`Self` in patterns** (`Self.Low(x) =>`) is rejected by the parser for every type, generic or not; `.Low(x)` works. Small, and left as it was.
- **Recursive types** stay as sitting 108 left them.
