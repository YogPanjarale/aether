# Sitting 69: `web.dom`

**Goal:** a program in a web page finds elements, sets their text and builds new ones (PLAN's "minimal DOM layer").

**Done when:** `import web.dom` works in a web page, and an example changes the page's elements in Node.

## Done

- **Standard sources:** `aether_resolve` can ship modules written in Aether (`STANDARD_SOURCES`, embedded with `include_str!`). `web` is a standard root, and `web.dom` (`std/web/dom.ae`) is the first such module. Diagnostics in it name `<std>/web/dom.ae`.
- **`web.dom`:**
  - an `Element` handle;
  - `query`, `create` and `body`;
  - on an element: `set_text`, `set_int`, `set_number`, `set_attr`, `set_class`, `append`, `remove`, `clear` and `value_number`.

  It's written with an `extern "js"` block whose functions the loader supplies itself, a table of elements named by handle.
- **`or_raise` on options:** `dom.query("#x").or_raise(F.X)`, as in the guide, needed `or_raise` on `T?`. It's added in the checker, effects and AIR.
- **Outside a web page:** `import web.dom` is `E1202`, at the import rather than inside the module.

**Decided:**
- `set_text` takes a `Str`; numbers use `set_int` and `set_number`. The guide passes a number to `set_text`, but Aether has no conversion to text yet.
- Writing the module in Aether keeps the compiler's special cases to the one awaitable in sitting 70, and tests the JavaScript boundary on real use.
