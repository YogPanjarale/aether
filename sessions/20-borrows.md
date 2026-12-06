# Sitting 20: lexical borrows

Second sitting of the analysis row (split in `sessions/19-moves.md`).

**Goal:** borrows follow SPEC 9.2. At any point a value has one `&var` borrow or any number of `&` borrows, and borrows last lexically.

**Done when:**

- **How long a borrow lasts:**
  - A borrow passed directly as an argument lasts for the call.
  - One bound with `let` lasts until the end of its block.
  - The borrow in a `for`, `match`, `if let` or `while let` head lasts for the whole construct.
  - Any other borrow lasts for its statement.
- **`E0302`, in the guide's form:**
  - borrowing exclusively while borrowed;
  - borrowing, or using, while borrowed exclusively;
  - assigning or moving while borrowed.
  - The secondary label at the live borrow says how long it lasts.
- **Places:** borrows of different fields don't conflict. Places reach through `&`, `*`, `Owned<T>` and indexing, so `&var self.xs` and `self.n` are separate.
- **Receivers:** a `&var self` method borrows its receiver exclusively for the call, after its arguments. A `&self` method reads it.
- **Not in M1 (`E0190`):** returning a borrow, or keeping one in a struct, enum, tuple, collection or other container.
- **Tests:**
  - unit tests per rule;
  - a UI test;
  - the demo has no errors.

## Done

**Built:**

- **`aether_analysis/src/moves/borrows.rs`:** the live-borrow stack, inside the moves walker. One walk in evaluation order checks both moves and borrows.
  - Each place-shaped expression is checked once against the stack, by its full path. Its bases are checked only for moves.
  - Conflicts are reported once per borrow and access.
  - Messages: "cannot borrow `x` exclusively while it is borrowed", "cannot borrow `x` while it is borrowed exclusively", "cannot use `x` while it is borrowed exclusively", "cannot assign to `x` while it is borrowed", "cannot move `x` while it is borrowed".
  - The secondary label is "shared/exclusive borrow starts here, lasts for the call / until the end of the block / for the whole loop / …".
  - Help or notes depend on how long the borrow lasts:
    - a loop gets the guide's "collect what to change during the loop";
    - a `let` borrow gets a note that M1 borrows are lexical, and a help to use an inner block.
- **`aether_analysis/src/storage.rs`:** `E0190` for a borrow that's returned, or kept in a struct, enum, packet, tuple, array, `Option`, `Result`, collection, channel, pool or task `state`.
  - It checks lowered types, so `type R = &S` can't hide one.
  - Bindings are checked by their inferred type, so `let t = (a, b)` with borrows is caught.
- **`aether_types`:**
  - `Types::mutates` records `&var self` calls.
  - **Bug fix:** a `None` pattern behind a borrow (`match &o { ..., None => ... }`) was rejected, because the deref skipped every name pattern. Now it skips only real bindings. A test was added in `check.rs`.
- **The driver:** the `E0001` note now says borrows are checked.
- **Tests:**
  - `aether_analysis/tests/borrows.rs` (five tests);
  - the shared helper moved to `tests/common/mod.rs`;
  - UI test `tests/ui/moves/borrows.ae`;
  - UI totals: 46 passed, 7 ignored.
- **Checked:**
  - the demo has no errors (`hk.encode(&var frame.bytes)` assigned to `frame.len` is fine: the call's borrow ends before the assignment);
  - no guide block panics or gets `E0302`.
- **Docs:**
  - SPEC 9.2: how long borrows last, what conflicts, the `E0302` form, receivers, and the widened `E0190` list;
  - DEVELOPING.md and CLAUDE.md crate lists;
  - PLAN check-in.

**Decided (the owner may want to look):**

- **Using a value at all while it has a live `&var` borrow is `E0302`.** That includes reading a `Copy` field. This follows "one `&var` borrow" in SPEC.
- **`Option<&T>` and other containers of borrows are `E0190`.** SPEC listed only structs, tuples and collections. Allowing `Option<&T>` would need borrows to flow through values, which lexical M1 borrows don't track.
- **Assigning a borrow to an existing `var`** (`r = &y`) keeps the borrow until the end of the block where the assignment is, not where `r` lives. It's rare in M1 code; flow-sensitive borrows (after M3) replace this.

**Left:** peripheral `owns` (`E0702`), and `board` as the first system item, are next, in sitting 21.
