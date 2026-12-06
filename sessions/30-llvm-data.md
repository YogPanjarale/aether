# Sitting 30: data types

Second sitting of the LLVM row (split in `sessions/29-llvm-functions.md`).

**Goal:** every AIR type and place compiles, with the sizes SPEC 4 gives, so the memory report and the compiled code agree.

**Done when:**

- **Data types compile:** tuples, structs, packets, arrays, enums, `Option`, `Result`, strings, slices, references, `Owned<T>`, `Vec` and `Ring`, laid out as SPEC 4 says.
- **Places and aggregates compile:** fields, indices, variant payloads, dereferencing, and building each kind of value.
- **`==` works** on records, enums and strings.

## Done

**Layouts** (`ty.rs`, documented in the crate):

- **Records:** tuples, structs and packets are LLVM structs with natural alignment, which gives SPEC 4's sizes.
- **Enums,** `Option` and `Result` are `{ tag, [n x iA] }`. The array is as large as the largest payload and aligned as the most aligned one, so it starts at the payload's alignment, as SPEC 4 says. Each variant's payload is a struct of its fields, laid out like a tuple.
- **The tag** holds the discriminant (`Mode.Nominal = 5` is stored as 5). `Variant` maps it back to an index, with a comparison per variant when discriminants aren't indices.
- **`Vec<T, N>`** is `{ [N x T], i64 len }`, and **`Ring<T, N>`** is `{ [N x T], i32 head, i32 len }`. Both come to SPEC 4's `N × size(T) + 8`, rounded up to their alignment.
- **`Str` and `&[T]`** are `{ ptr, i64 }`. Peripherals are `i64` handles. `Owned<T>` is a pointer to the pool slot.

**Built:**

- **Places:** dereferencing (a `&[T]` gives the slice's pointer and length), fields, fields of a variant's payload, and indexing arrays and slices.
- **Rvalues:**
  - aggregates of every kind, `[x; n]`, `Variant` and `Len`;
  - references, including to slices;
  - subslices, which make a `{ ptr, len }`.
- **Copies** of aggregates use `memmove`, since `x = x.inner` overlaps.
- **Equality:** `==` and `!=` on values that aren't scalars call a function made once per type (`glue.rs`).
  - Records compare field by field.
  - Enums compare tags, then the payload of that variant only, so unused payload bytes don't count.
  - Strings compare lengths, then bytes.
  - Arrays and `Vec` compare element by element.
- **Pure built-ins,** compiled inline:
  - `T.clamp(x)`, which saturates;
  - `T.try_from(x)`, giving `Ok` or `Err(RangeError.OutOfRange)`;
  - `Volt.from_counts(raw, full_scale, bits)`, which is `raw / (2^bits − 1) × full_scale`.
  Both bounds checks are made in 128 bits, so every source and target type works.
- **String literals** are private constants, shared when equal.

**Tests** (`aether_llvm/tests/run.rs`, programs in `tests/programs/`): the Rust side passes and reads `#[repr(C)]` mirrors of the layouts, so a layout that differs from SPEC 4 fails a test. Covered:

- structs, enums with payloads, `@repr` enums with explicit discriminants, `Option` and tuple results;
- arrays, slices from Rust and from subslicing;
- equality of structs, enums and strings;
- `&var` updates through a reference, `let … else`, `?`, `while let`;
- durations, string results, `Char` comparison, `clamp`.

**Found and fixed in AIR lowering:**

- **`for x in &xs[a..b]`** crashed lowering, because a subslice isn't a place. It is now borrowed once into a temporary.

**Decided (the owner may want to look):**

- **`d * 2` on a `Duration`** multiplies by a float (SPEC 5.3), so it rounds and saturates at the largest `Duration` instead of raising `ArithmeticFault`. SPEC says such results round, but not what happens when they overflow. Integer `Duration ± Duration` does raise.

**Left:** built-in operations on `Vec` and `Ring` (sitting 32) must use these layouts.
