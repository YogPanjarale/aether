# Sitting 110: constant parameters

The language-features row, sitting 5 of about 9. After sitting 109 the owner trimmed the row to constant parameters (this sitting) and traits and bounds (111–114). Function types, closures, iterator adapters and `thread.scope` moved to "Deferred until after M3" in PLAN.

**Goal:** `fn sum<const N: Size>(xs: [Int32; N])` and `struct Buf<T, const N: Size>`, with `N` inferred at uses and each value built separately.

**Done when:**
- constant parameters work on functions, structs, enums and `extend` blocks;
- `N` is inferred from array lengths or the type wanted, and works as a value, a length and a type argument;
- mistakes are reported, and the code runs in the JIT and linked.

## Done

- **AST and parser:** an item's `<...>` holds `GenericParam`s, a name with an optional type, so `generics` is `Vec<GenericParam>` on functions, structs, enums and `extend`. `const N` without a type is `E0101`. The old "constant parameters are not supported yet" is gone.
- **Resolver:** a constant parameter is a local of the new kind `LocalKind::ConstParam { index }`, numbered with the type parameters. It's a value. It's also accepted where a type path goes, so it can be a generic type's argument. Lowering checks that it's used as a constant.
- **Types:**
  - **`Const::Param { index, name }`** is `N` in a type, and **`Const::Var`** is its variable at a call. `Ty::Value(Const)` is a constant among a generic item's arguments. `Ty::subst` and `Const::subst` replace them, through array, `Vec`, `Ring` and `Pool` lengths.
  - **Lowering:**
    - `N` alone in a constant position becomes `Const::Param`. `Buf<Bool, 2>` and `Buf<T, N>` are checked against the type's parameter kinds (`E0202` for a type where a constant goes, and the other way).
    - Each constant parameter's declared type is lowered into `Types::locals`, and must be an integer type (`E0201`).
    - `extend` blocks must write constant parameters as the type declares them (`extend Buf<T, const N: Size>`).
  - **Constant evaluation** now also fills in constants inside generic types' arguments. `Buf<Bool, 2>` wasn't evaluated before, and failed to match `[Bool; 2]`. `N + 1` in a type is `E0131`, saying that a constant parameter can only stand alone for now.
  - **The checker:**
    - `unify_const` unifies lengths where either side may be a parameter's variable, and `resolve_const` follows it. `[0; N]` has length `N`.
    - An undecided constant parameter reports "the constant parameter `N` of `zeros` isn't known here". `FnSig::consts` says which parameters are constants.
- **AIR:** `N` as a value is the instance's constant, and lengths with `Const::Param` take the instance's value. That includes `[0; N]`, whose length now comes from the instance's type.
- **Tests:**
  - **Run:** `tests/ui/run/const-params.ae` covers `sum` over two lengths, `zeros` from the type wanted, a type and a constant parameter together, a generic struct with a constant parameter and its method, and `Buf<Bool, 2>`. It runs in the JIT and linked.
  - **Check:** `tests/ui/types/const-params.ae` (signatures), `tests/ui/types/const-param-calls.ae` (calls and bodies) and `tests/ui/types/const-param-arithmetic.ae`.
  - **Parser:** `aether_syntax/tests/items.rs` checks the missing type. `tests/ui/resolve/generics.stderr` was re-blessed for "the parameter `T` is defined more than once", which now covers both kinds.
- **Docs:** SPEC F.1, F.3 and a new F.4. PLAN's trimmed row, the deferred closures, and the check-in.

## Decided

- **Constant parameters ride on type variables:** `Ty::Value` among the arguments, and `Const::Var` naming a type variable. Instances, substitution and inference from sittings 106–108 then work for them unchanged.
- **The kind is written in `extend`** (`const N: Size`), as Rust's `impl<const N: usize>` does. The parameter is declared by the block, so the block says what it is.
- **No arithmetic in types yet.** `[T; N + 1]` needs evaluation per instance and unification of expressions. Nothing so far needs it.

## Not done

- **Arithmetic on constant parameters in types** (`E0131`).
- **Built-in capacities:** constant parameters as `Vec<T, N>` or `Ring<T, N>` capacities. The lowering of built-in generic types still wants a constant expression.
- **A misleading first error:** with `extend Buf<T, N>` (missing `const`), a use of `N` as a value inside reports "`N` is a type parameter, not a value" before the header error. Fixing the header fixes both.
