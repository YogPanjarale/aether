# Sitting 85: `Text` and formatting into it

M3's native row, sitting 3 of 6 (the split is in `sessions/83-native-heaps.md`). It also covers `list[i]`, which moved here from sitting 84.

**Goal:** a native program can build text in a heap and use it:

```aether
var line: Text<in main> = Text.new()
line.write("order {id}: {qty} x {price}")
line.push_str(", paid")
log.info("{line}")
```

**Done when:**
- a run test shows text built with `write`, `push_str` and `push`, printed in log lines and in other text, cleared and freed, under both `exhausted` policies;
- `list[i]` reads and writes elements, with a bounds check;
- check tests cover the mistakes.

**Design (decided here):**
- **The type:** `Text<in h>` is UTF-8 bytes in heap `h`, laid out like `List<UInt8, in h>`. It moves, is never `Copy`, and frees its buffer when dropped.
- **Growing:** `write("...")` takes a format string like `log`'s (SPEC 9.4) and appends it. `push_str(s: Str)` and `push(c: Char)` are the same operation with one placeholder.
  - With `exhausted = raise`, a write that can't grow raises `MemoryFault.Exhausted`.
  - With `exhausted = error`, it returns `Result<(), OutOfMemory<()>>`.
  - Either way the text is left as it was: a write is all or nothing.
  - All three produce `alloc(h)`.
- **Other methods:** `len()` (bytes) and `clear()`.
- **Printing:** `{t}` prints a text, in `log` and in `write`.
- **The runtime:** it already formats a log line piece by piece. Between `aether_rt_text_begin(text, heap)` and `aether_rt_text_end()`, the same piece functions append to the text instead of the line.
- **Not in this sitting:**
  - **In web pages:** using text with `web.dom` and `net.ws` (heaps in `wasm_browser` are sitting 87).
  - **Comparing and slicing:** comparing text with `==` and taking a `Str` from it, which needs borrowed strings.

## Done

- **`Text<in h>`** (SPEC E.5):
  - **Methods:**
    - `Text.new()`, also as a task's `state` initialiser;
    - `write("...")` with `log`'s placeholders;
    - `push_str(s)`;
    - `push(c)`;
    - `len()` in bytes;
    - `clear()`.
  - **Printing:** `{t}` in `log` and in `write`.
  - **Growing:** all three ways of growing produce `alloc(h)`.
    - With `exhausted = raise`, a failed write raises `MemoryFault.Exhausted`.
    - With `exhausted = error`, it returns `Result<(), OutOfMemory<()>>`.
    - A write is all or nothing.
  - **Freeing:** a text frees its buffer when dropped. The run test shows the state's text freed by `restart`.
- **How writes work:**
  - **AIR:** `text_write` / `text_try_write` carry the format's pieces like `log`. `push_str` and `push` are a write with one placeholder.
  - **Backend:** it shares `log`'s piece code (`Fx::pieces`), between `aether_rt_text_begin(text, heap)` and `aether_rt_text_end()`.
  - **Runtime:** the piece functions now go through `fmt::out()`, which is the log line or the text write in progress. A write collects its bytes apart from the text and appends them with one grow, so `t.write("{t}")` is safe and a failed write changes nothing.
- **`list[i]`** (SPEC E.4): reads, assignments, `+=` and method calls on an element. Each is lowered as a length check (`ContractFault`), then `list_at`, then a deref; no new AIR projection was needed.
  - Moving an element out is `E0306`, now worded "out of a list element".
  - Slicing a list is `E0190`.
- **Fixed on the way:**
  - **Moved values in placeholders:** a moved value named in a `log` placeholder wasn't reported. With `Text` that would have read a freed buffer. The move checker now treats placeholders as reads, through a shared parser, `aether_types::format::placeholders`.
  - **Wrong help for non-`Debug` types:** `{x}` on such a type suggested `{x:?}`. The help now suggests `{x:?}` only for `Debug` types, and otherwise `@derive(Debug)` for structs and enums. One recorded UI output and one unit test changed.
- **The M2 demo's recording:** the browser module is 6 bytes smaller after the formatting change (19.9 → 19.8 KiB gzip), so `examples/web/demo.expected` was re-recorded. No doc quotes those numbers.
- **Tests:**
  - **New UI tests in `tests/ui/native/`:**
    - `text` (run);
    - `text-types`;
    - `text-mistakes`;
    - `text-moves`;
    - `index-mistakes`.
  - **Also new:** `tests/ui/air/text`, and a unit test for placeholder spans.
  - **Totals:** 407 tests pass. fmt and clippy are clean for the host, wasm32 and the RP2040.

## Decided

- **Formatting reuses `log`'s pieces** instead of a second formatter, so `{x}` means the same in both.
- **The resolver can't know types,** so the string literal of any `value.write("...")` is a format string. A user's own `write(s: Str)` method with braces in a literal would have its placeholders resolved as names. That's written in SPEC E.5; revisit if it ever bites.
- **A text's capacity grows by doubling from 8 bytes,** or straight to what a write needs.

## Not done

- **Text in web pages** (`web.dom`, `net.ws`): it waits for heaps in `wasm_browser` (sitting 87).
- **Comparing and slicing:** `==` on text, and `as_str()`. Both need borrowed strings: `Str` values are literals in M1, so a `Str` taken from a text could outlive it.
- **`{list:?}`** and `Debug` for lists and text.
