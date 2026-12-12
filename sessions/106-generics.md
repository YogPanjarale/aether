# Sitting 106: generic functions

The language-features row, sitting 1 of about 14. The owner chose language features after the JIT row: the guide's generics, traits and closures, which M1 left out ("Not in M1. Use `for` loops").

**Goal:** user-written generic functions, `fn pick<T>(left: Bool, a: T, b: T) -> T`, checked once and built once per set of type arguments.

**Done when:**
- a generic function's type parameters are inferred at each call, from the arguments and the type wanted;
- each set of type arguments gets its own function in AIR, and it runs the same in the JIT and linked;
- what isn't supported yet is rejected with a clear error;
- UI tests cover running, type errors, resolution and moves.

## The row

About 14 sittings, in this order, since each one uses the one before:

| Sittings | Work |
| --- | --- |
| 3 (106–108) | Generic functions: the core (106), then what they still lack (below) |
| 2 | Generic structs and enums: `struct Pair<A, B>`, `enum Tree<T>` without recursion, their layouts per instance |
| 1 | Constant parameters: `fn sum<const N: Size>(xs: [Int32; N])` |
| 4 | Traits and bounds: `trait`, `impl Trait for T`, `<T: Eq>`, the built-in derives as traits, static dispatch only |
| 3 | Function types and closures: `fn(Int32) -> Int32` values, closures that capture by borrow, then by move |
| 1 | Iterator adapters over slices (`map`, `filter`, `sum`) on top of closures |

Then `thread.scope` and `spawn`, left in sitting 97 until closures exist.

## Done

- **Parser:** `fn name<T, U>(...)`. `<const N: Size>` is `E0190` ("constant parameters are not supported yet"), and so is `<T: Eq>` ("bounds on type parameters are not supported yet"). A function in an `extern` block can't be generic (`E0101`). The AST's `FnDecl` has `generics`, and `aether debug parse` prints them.
- **Resolver:** type parameters are locals of a new kind, `LocalKind::TypeParam { index }`, declared in the function's scope before its parameters. So they're found in its signature and body and nowhere else. Two with one name are `E0113`; one used as a value is `E0111` ("`T` is a type parameter, not a value").
- **Types:** `Ty::Param { index, name }`, with `Ty::subst` and `has_params`. `FnSig` has `generics`.
  - **At a call** (`f(...)` and `module.f(...)`), each type parameter becomes a new open variable, as for `None`'s `T`. The call's variables are recorded in `Types::instances` by the call's span, and resolved when the body is finished.
  - **A parameter nothing decides** is `E0201` ("the type parameter `T` of `none` isn't known here").
  - **Literals:** an integer or float literal now decides an open variable as a number (and a decided variable passes its type on), so `pick(false, 3, 4)` with `let n: UInt8` works.
  - **Inside the body,** a `T` supports none of the derivable traits. It moves, `==` and arithmetic are `E0201` with a note that bounds come with traits, and `{x}` can't format it.
  - **Generic methods, generic async functions and generic `@export` functions** are `E0190`.
- **AIR:** monomorphisation.
  - A generic function isn't built where it's declared.
  - A call asks `Cx::instance(def, type arguments)` for its function: the first time, it reserves one named like `util.pick<UInt8>` and queues it.
  - The queue is built after the systems, each instance with its arguments as `Cx::subst`, which `Cx::ty` applies to `Ty::Param`. Calls inside an instance substitute their own arguments through it, so `both<Str>` calling `wrap<(Str, Int32)>` works.
  - `Fb::wanted` (array-to-slice coercion at calls) takes the instance's parameter types.
  - Drops are decided on AIR types, so a `T` that's a `List` is dropped (checked in `aether debug air`).
- **Tests:**
  - `tests/ui/run/generics.ae`, which runs in the JIT and linked;
  - `tests/ui/types/generics.ae`, `tests/ui/resolve/generics.ae` and `tests/ui/moves/generics.ae`;
  - the parser's tests and `tests/ui/parse/item-errors` now check the bound error instead of the old blanket one.
- **Also fixed:** `the_batcher_runs_and_stops_on_sigint` failed once in the full suite. It interrupted the program after a fixed 250 ms, and under load the second batch hadn't been printed yet. It now waits for both batches' lines before sending SIGINT.
- **Docs:** SPEC 3.6's grammar and its "Not in M1" list, section 13's table, and a new Appendix F, "Language features after M3", with F.1 for generic functions. PLAN has the row and the check-in.

## Decided

- **Monomorphisation, not boxing or dictionaries.** Each instance has its own layouts, so stack sizes and memory budgets stay exact, and the backend needs nothing new.
- **Type parameters as resolver locals,** rather than a new kind of definition: the scope machinery already does shadowing and "only inside this function".
- **No explicit type arguments (`f<Int32>(x)`).** `<` after a name is already a comparison, and the parser says so. A binding's type does the same job. The guide's turbofish can come later if inference falls short.
- **No bounds until traits.** A `T` promises nothing, so a generic body can only move, borrow, store and return its values. That's enough for containers and plumbing, and the errors point at traits.

## Not done

- **Not tried:** a generic function used from a web page or the RP2040 board. Nothing there is specific to a profile, but no test covers it.
- **Recursion through a generic function** is still `E0503`, like any recursion.
- **Stack sizes and `report memory`:** instances are separate functions in AIR and object code, so the stack measurement sees them, but no test looks at a generic function's entry in a report.
- **Left for sittings 107–108:** generic functions in `extend` blocks (methods), `async` generic functions, and checking how the VS Code grammar highlights `<T>`. Then generic structs and enums.
