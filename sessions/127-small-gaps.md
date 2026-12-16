# Sitting 127: gaps the store found

The owner's "next", after sitting 126. That sitting's key-value store worked around several gaps; this closes the small ones.

**Goal:** methods to ask an option or result what it holds, and byte-string literals. Then use both in the store.

## Done

- **Options and results** (SPEC 4):
  - **`is_some`, `is_none`, `is_ok` and `is_err`:** they borrow the value and compare its variant.
  - **`unwrap_or(default)`:** it takes both and gives the `Some` or `Ok` value, or the default. The default waits in a temporary with a drop flag, so it's dropped only if it isn't used.
  - **Tests:** `native/option-methods` runs these on plain values and on lists in a 128-byte heap. Fifty activations ran with no fault, so nothing leaks or is dropped twice, and both sims give the same output.
  - **Errors:** a method a type doesn't have lists the new ones.
- **Byte strings** (SPEC 2.5): `b"GET\r\n"` is a `[UInt8; N]`.
  - **Lexing:** `TokenKind::Bytes` holds ASCII characters, the usual escapes and `\xNN`.
  - **Errors:** a non-ASCII character or `\u{...}` escape, a bad `\x` escape and an unterminated byte string are `E0103`, with helps. Checking clippy's lint showed `\u{...}` was at first dropped silently; it's an error now.
  - **Through the compiler:** `ExprKind::Bytes` is typed as an array of `UInt8`. It evaluates as a constant, is allowed as a task's `state`, and lowers to an array aggregate.
  - **Tests:** `run/byte-strings` (values, a constant, escapes, slices, comparisons, an empty one) and `lex/byte-strings`.
- **The store:** command names are now byte-string constants compared byte by byte, with `is_some` and `is_err` in place of the `match`es. Its build test still passes.
- **Docs:**
  - **SPEC:** 2.5 and 4.
  - **The guide:** a row in `basics/bindings-and-types.md`.
  - **PLAN:** the check-in.

## Decided

- **A byte string is an array value, not a borrow.** It is used as `&b"GET"` where a slice is wanted. It fits constants and copies like any array, and matches how array literals already work.
- **`\u{...}` is refused in byte strings.** A byte string is bytes, so non-ASCII goes in as explicit `\x` escapes.

## Not done

- **`Text` to and from bytes,** and `HashMap.get` giving a borrow. The second needs borrows held in an `Option` (SPEC 9.2), which is the flow-sensitive borrows work in "Deferred until after M3".
- **`map` and `and_then` on options,** which would take closures.
- **Byte strings in patterns.**
- **The editor grammar** colours `b"..."` as a name and a string.
