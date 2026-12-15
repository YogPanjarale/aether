# Sitting 115: function types and closures

The 0.0.x row, sitting 1 of about 10, and the first of three on closures. The owner chose the TODO list in `README.md` after 0.0.1 went to review: closures, then iterator adapters, `thread.scope` and `spawn`, trait objects, and the rest of traits.

**Goal:** the guide's closures work (`docs/src/basics/functions.md`): `|params| body`, function types, functions as values, and closures that borrow what they use and never allocate.

**Done when:**
- function types, function values and closures parse, resolve and type-check;
- calls through values run in the JIT, linked, and in a web page;
- a closure that captures can't be returned or stored, and the errors say why.

## Plan for the three closure sittings

- **115:** syntax, types, AIR and the LLVM backend: everything that makes closures run.
- **116:** the analyses. Captures are borrows in the moves and borrow passes. Effects, the real-time rules and the stack measure follow closures and calls through values. Closures on the board.
- **117:** spare for what 116 doesn't finish, then iterator adapters if it's free.

## Done

- **Syntax:**
  - `TypeKind::Fn` is `fn(A, B) -> R`.
  - `ExprKind::Closure` is `|a, b: Int32| body`, `|| body`, `|x| -> T { ... }`, or an assignment body (`|r| r.n += 1`, as a block of one statement).
  - `||` is a token of its own (`OrOr`) where an operand can't end, so `f(|| 3)` is a closure. After an operand (`a || b`) the lexer still reports "`||` is not an operator".
  - The old "closures are not supported yet" error and its skipping are gone.
  - The printer shows `(closure (x) (+ x 1))` and `fn(Int32) -> Int32`.
- **Resolver:** a closure's parameters are locals in a scope of their own. Its body sees the names around it. `Resolution::names_in` lists the resolved names inside a span.
- **Types:**
  - `Ty::Fn { params, ret }`. `&fn(...)` is `Ty::Ref` of it, and `&var fn` is `E0190`.
  - `fn` values are `Copy`, and not `Eq`, `Hash` or `Debug`.
  - `closure_captures` (in `aether_types`) finds what a closure uses from around it: locals declared outside it (not channels, pools or heaps), and `self`. A closure with captures has type `&fn`; without, `fn`.
  - **Checking a closure:**
    - Its parameter types come from annotations or the expected function type, its result likewise.
    - The body is checked like a function's, with its own `return` type, no loops around it and no `.await`.
    - A parameter count that doesn't match is `E0202`, and the closure's type is then an error, so nothing else is reported about it.
  - **Function values:** a function named as a value is a `fn`. A generic or async function, or a method, is `E0190`, with help to wrap it in a closure.
  - **Calls:**
    - Calls of locals, parenthesised fields and any other expression of function type go through `call_with`. A wrong count is "`f` takes 2 arguments, but 1 was given".
    - `arguments` checks closure arguments after the others, so a generic call decides its closures' parameter types first.
  - **Coercion and inference:** `fn` coerces to `&fn`. `unify`, `resolve` and constant evaluation see inside function types.
  - **Messages:**
    - A closure with captures where a `fn` is expected names the captured variables, and says a parameter that takes any closure is `&fn(...)`.
    - A function where its result was expected gets "call it: `f(...)`".
    - An unknown closure parameter type says to write `|x: Int32|` or pass the closure where a function type is expected.
  - **Storage (`aether_analysis`):** the existing rule against borrows in structs, return values and collections covers `&fn`. Its help now says to use `fn(...)` for a closure.
- **AIR:**
  - `Ty::Fn { params, ret }` holds the code's address and the environment's. `fn` and `&fn` are both this.
  - `Rvalue::Closure { func, env }` makes one. `Callee::Value(operand)` calls one, passing the environment before the arguments.
  - **Closures (`build/closure.rs`):** a closure's body becomes `name.closureN(env, params...)`. The environment is a tuple of `&var` borrows of the captured places, built where the closure is written, exactly as for a `par` body. The body reaches captures through the same `ParEnv` lookup, so closures nest, and work in tasks (`owns`, `state`) and methods (`self`).
  - **Function values:** a function named as a value gets `name.fn(env, params...)`, which ignores the environment and calls it, made once per function.
  - The dump, the validator and the async lowering know all three.
- **LLVM:**
  - `Ty::Fn` is `{ ptr, ptr }`.
  - A call through a value loads both and calls indirectly with the same convention as direct calls: result pointer first, then the environment, then the arguments. It branches on the "raised" flag like any call, so faults raised in a closure unwind through the caller.
  - Debug information names `fn(...)` types.
- **Tests:**
  - **Run:** `tests/ui/run/closures.ae` covers generics over slices with `&fn` parameters, a closure returning a struct, `fn` in a struct field and an array, `self` captured in a method, nested closures adding to a captured `var`, `return` and `raise` in a closure, `||`, and named functions as values.
  - **Check:** `tests/ui/types/closures.ae` and `tests/ui/types/closure-storage.ae`.
  - **Parse:** `tests/ui/parse/closure.ae` is now a passing parse test. The closure case is gone from `outside-m1.ae`, and there's a new `closures` parser test. The checker test for a function used as a value expects the new message.
  - **Browser:** the build program calls `twice(|v| v + k, value)` and `twice(halve, 176)` in Node.
- **Docs:** SPEC F.9; PLAN, with the new row and the check-in.

## Decided

- **A capturing closure is a borrow.** Its type is `&fn(...)`, so the rules that already keep borrows out of return values, structs and collections (SPEC 9.2) keep closures from outliving what they capture, as the guide asks. A closure that captures nothing is a plain `fn`, which can go anywhere.
- **One representation for both.** `fn` and `&fn` are two addresses at run time: the code's, and the environment's (null for a `fn`). Coercing a `fn` to a `&fn` costs nothing, and calls through either are the same.
- **Captures are always borrowed,** never moved or copied into the closure, as the guide says. Whether a capture is read or written is for the borrow pass (116); the environment holds `&var` borrows either way, as `par` bodies do.
- **One environment per closure value,** made on the caller's stack. A closure never allocates.
- **Fields are called with parentheses:** `(h.on_value)(x)`, since `h.on_value(x)` is a method call.

## Not done

- **The analyses don't follow closures yet (116):**
  - the moves and borrow passes don't treat captures as borrows, so moving a variable a live closure uses isn't caught yet;
  - effects only merge a closure's body into the function that writes it;
  - the stack measure doesn't count calls through values.

  Until 116, closures are safe as long as nothing they capture is moved or reassigned while they're live.
- **Not in the language yet:** generic functions as values, closures as `const`s, and `&var fn`.
- **Not tried on the board yet** (116), because the stack measure needs calls through values first.
