# Sitting 113: built-in bounds

The language-features row, sitting 8 of about 9, and the third of four on traits.

**Goal:** the language's own traits work as bounds: `fn largest<T: Ord + Copy>(xs: &[T]) -> T`, `fn sum<T: Numeric>(...)`, `fn count<T: Eq>(...)`, `fn show<T: Debug>(...)`, replacing the "a type parameter promises nothing" errors.

**Done when:**
- `Copy`, `Eq`, `Debug` and `Hash` bounds give their uses inside the body;
- `Ord` and `Numeric` exist, giving comparisons and arithmetic;
- calls check type arguments against them;
- instances run correctly, in the simulator and in the browser.

## Done

- **Types:**
  - `attrs::Trait` has `Ord` and `Numeric` besides the four derives. `Trait::bound` reads a bound's name, and `Trait::implies` says `Numeric` gives `Copy`, `Eq`, `Ord` and `Debug` too.
  - `FnSig::bounds` holds `Bound::Trait(DefId)` or `Bound::Builtin(Trait)`. Lowering takes a bound name the resolver left alone as a built-in one.
  - `supports_in` is `supports` with the function's bounds: a `Ty::Param` supports what its bounds give. `Ord` holds for numbers, quantities, `Char`, `Instant` and range types, and `Numeric` for integers and floats.
  - **In the checker:**
    - `require` and `implements` use them, so `==`, `{x:?}`, `get` and `HashMap` keys work on bounded parameters, and `E0212` checks built-in bounds at calls.
    - `<`, `<=`, `>`, `>=` between two `T`s need `Ord`. `+`, `-`, `*`, `/` and `%` need `Numeric`, and give a `T`.
  - **Messages:**
    - each error on a type parameter's missing trait has a help naming the bound to add, `&T` included;
    - `x + 1` says a literal isn't a `T`, and `-x` on a `Numeric` notes that unsigned integers are `Numeric`;
    - `E0212`'s help says which `@derive` to add, or which types are `Ord` or `Numeric`.
- **Resolver:**
  - `Copy`, `Eq`, `Ord`, `Debug`, `Hash` and `Numeric` are accepted as bounds when the module has no item of that name.
  - The other built-in traits are still `E0190`, with the list of the ones that work.
  - `impl Eq for Point` and the like are `E0190`, with help to derive the trait.
- **Moves:** the pass gets each function's bounds, so `T: Copy` values copy. Its errors on a `T` suggest `T: Copy`.
- **Backend fix:** `==` and `!=` on two references compared the addresses. They now compare the values, through the type's equality function. Fields that are references compare the same way. This was wrong before this sitting, in non-generic code too.
- **Tests:**
  - **Run:**
    - `tests/ui/run/builtin-bounds.ae`: `largest` on integers and characters, `max` on floats and durations, `sum` and `mean` (`where T: Numeric`, including `UInt8`), `count` with `==` on references, `twice` with `Copy`, and `{x:?}` on a generic struct holding a `T: Debug`;
    - `tests/ui/native/hash-bound.ae`: a `HashMap` with `K: Hash + Eq` keys.
    - Overflow in `sum<UInt8>` was checked by hand: it's an `ArithmeticFault`.
  - **Check:** `tests/ui/types/builtin-bounds.ae`. `tests/ui/resolve/bounds.ae` now covers `Default` and `impl Eq`/`impl Ord`.
  - **Browser:** the build program calls `larger<T: Ord>` and `same<T: Eq>` on strings, and runs in Node.
  - **Re-blessed:** `types/generics.stderr` and `moves/generics.stderr`, whose helps now name the bounds.
- **Docs:** SPEC has a new F.7. F.1, F.5, F.6 and 5.2 (`==` on references) are updated.

## Decided

- **The built-in traits stay built in.** They aren't items in the resolver, and a module's own item of the same name wins. They can't be implemented with `impl`: `Copy`, `Eq`, `Debug` and `Hash` come from `@derive`, and `Ord` and `Numeric` come from what a type is.
- **`Numeric` is integers and floats, and implies `Copy`, `Eq`, `Ord` and `Debug`.** Quantities are left out because `T * T` giving `T` is wrong for units (`Meters * Meters`). Negation is left out because unsigned integers are `Numeric`.
- **Literals don't become `T`.** A zero or a count is passed in as a `T`. Turning `0` into any `T` would need literal conversion per instance, which can wait.
- **No new error codes:** the built-in traits reuse `E0201`, `E0212` and `E0190`.

## Not done

- **`Default` as a bound** (`T.default()`) needs `@derive(Default)`, which isn't in the language yet. It stays `E0190`.
- **Quantities** aren't `Numeric`; `Ord` covers comparing them.
- **Conversions** into `T` (`x as T`) aren't supported.
- **Associated types** (`type Output`, `S.Output: Debug`) come in sitting 114, with the row's wrap-up.
