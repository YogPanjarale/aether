# Sitting 117: iterators

The 0.0.x row, sitting 3 of about 10, and the last of three on closures and iterators.

**Goal:** the iterator chains the guide shows work: `readings.iter().map(|r| r.temp).max()`, `faults.iter().filter(|f| f.is_critical()).count()`, `collect_bounded()`.

**Done when:**
- chains over collections and ranges run, built as plain loops;
- a chain can't outlive what it borrows, and a closure in a chain can't change the collection;
- they build for the board and the browser;
- `cargo test` passes.

## Done

- **Syntax:** a range in parentheses parses (`(0..n).map(...)`); before, `( )` only took expressions.
- **Types (`aether_types/src/check/iter.rs`, new):**
  - **The type:** `Ty::Iter(T)`, shown as `Iter<T>`. `xs.iter()` gives one on arrays, slices, `Vec`, `Ring`, `List` and `HashMap` (`(key, value)` pairs), and a range in a method's receiver is one.
  - **Elements:** copies of `Copy` elements, shared borrows of others. Predicates get the element in the same way.
  - **Adapters:** `map`, `filter`, `take_while`, `take`, `skip` and `enumerate`.
  - **Consumers:**
    - `count`;
    - `sum`: numbers, quantities or `T: Numeric`, otherwise `E0201` with a help to `map`;
    - `min` and `max`: `Ord`, giving an `Option`;
    - `any`, `all`, `find`, `position`, `fold` and `for_each`;
    - `collect_bounded`: `Result<Vec<T, N>, Full<T>>`, `N` decided by where it goes, with its own message when nothing does.
  - **Other errors:** another method is `E0204`, listing these. Closure arguments are typed from the element, so `|x| x > 3` needs no annotation.
  - **Where an iterator can be:** only as a method's receiver or a `for` loop's iterator. A flag set just before checking those two is taken by `expr_with`, and an `Iter` checked without it is `E0190` ("an iterator can't be kept or passed on yet"), with a help.
  - **Fix:** `resolve` didn't look inside `Vec`, `Ring` and `Pool`. A capacity decided by inference (here through `?`) stayed a variable, and was built as 0. Found by the guide's `collect_bounded()?` example, which collected nothing.
- **Borrows (`moves.rs`):**
  - **How long:** `xs.iter()` borrows `xs` (shared), and the borrows taken by `.iter()` and each adapter, including their closures' captures, stay live until the consumer's call ends, or the `for` loop's.
  - **What that catches:** a closure that changes the collection, or a variable another closure in the chain uses, is `E0302`.
  - **The label:** new `Lasts::Chain`: "lasts until the iterator is used up", with a note that the chain runs as one loop.
- **AIR (`aether_air/src/build/iter.rs`, new):**
  - **The loop:** a chain is one loop over its source. `for_loop`'s collection and range loops became `index_loop` and `range_loop_with`, which take the per-element code as a callback.
  - **Before the loop:** the source, then each adapter's argument, in the order written. Closures are made once.
  - **Each element:** goes through the stages. `filter` and `skip` move on to the next element, `take_while` and a full `take` leave the loop, and `take` and `enumerate` count in a block that runs after the rest of the chain, which is also where `continue` goes. `take(0)` skips the loop.
  - **Consumers:** they keep their result in a temporary and write it at the end, since a closure may read the destination. `collect_bounded` pushes with `vec_push` and stops at the first `Err`.
  - **Leaving the loop early** drops what the element's scope holds (`exit_to`).
- **Tests:**
  - **Run:** `tests/ui/run/iterators.ae` covers every adapter and consumer, `for` with `break` and `continue` over `enumerate`, non-`Copy` elements, a `Vec` and a slice, a generic `total<T: Numeric>`, `collect_bounded` that fits and that's full, and `collect_bounded()?`. Each value was checked by hand.
  - **Types:** `tests/ui/types/iterators.ae` covers a kept iterator, `sum` and `min` on structs, an unknown method, a closure with two parameters, and an unknown capacity.
  - **Moves:** `tests/ui/moves/iterators.ae` has three conflicts.
  - **Board and browser:** `boards/generics.ae` uses `(0..4).filter(...).any(...)`, and `browser/generics.ae` logs a sum, asserted in `build.rs` from Node.
  - **Check test:** the "its methods are" assertion now includes `iter`.
- **Docs:**
  - **SPEC:** new F.10.
  - **The guide:** `memory/collections.md` drops "fully inlined", which LLVM usually does but nothing guarantees, explains copies and borrows, and marks `collect` without `_bounded` as not built. The box in `basics/functions.md` only covers `modify` now.
  - **`README.md`:** iterator chains are under what works, and off the TODO list.
  - **PLAN:** the check-in.

## Decided

- **A chain is compiled, not a library.** An iterator holding closures would be a struct holding borrows, which M1's storage rules don't allow. The chain is known whole where it's written, so it becomes a loop, and an iterator can't be kept.
- **Copies for `Copy` elements, borrows otherwise.** `&Int32` doesn't do arithmetic or comparisons, so `xs.iter().filter(|x| x > 3)` would need `*x` everywhere if `iter()` always gave borrows. Field access reads through a borrow, so `|r| r.temp` works for both.
- **The closures are called through their values,** as any closure, rather than inlined into the loop by the compiler. That keeps `return` in a closure meaning the closure, and reuses the analyses of F.9. LLVM can make the calls direct.
- **Effects stay as for any closure** (bounded blocking becomes unbounded), though a chain over a collection has a known length. Counting a closure's blocking times the source's length is possible later.

## Not done

- **Not built:**
  - `collect()` without `_bounded`;
  - `zip`, `chain`, `rev`, `flat_map`, `skip_while`, `last`, `mean`;
  - mutable iteration;
  - an iterator trait for user types.
- **Leaks:** an element that needs dropping, made by `map` and then skipped by `filter` (or left when `take` stops), is dropped only if its scope's drop flags cover it. It's untested with owning types such as `List`.
