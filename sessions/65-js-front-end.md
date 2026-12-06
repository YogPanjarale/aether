# Sitting 65: `extern "js"` and `@export(js)` in the front end

**Goal:** the compiler accepts JavaScript functions, as the guide writes them ("Calling JavaScript", "Calling Aether from JavaScript"), and rejects what can't cross.

**Done when:** `aether check` accepts `extern "js"` blocks with `@js(module = ...)` and `@export(js)` functions in a web page, and says why for types that can't cross and for JavaScript outside a web page.

## Done

- **Parser:** `extern "js" { fn ... }` becomes one function item per signature, marked `extern_js`, with the block's attributes and no body. A body or `self` is `E0101`; `extern "C"` is `E0190`. `parse_sig` is shared with `parse_fn`.
- **Attributes:** `@js(module = "./x.js")` goes on the block, `@export(js)` on a function; malformed or misplaced is `E0115`.
- **Checks (`aether_types/src/check/js.rs`):**
  - what crosses: numbers, `Bool`, `Str`, `()` results, and slices of numbers as parameters;
  - `E1201` for `&var`, `Owned`, returned slices, quantities and `Size`; `E0190` for types that will cross later and for `Str` returned from JavaScript;
  - `E1202`, once, for JavaScript in a program whose system isn't for a web page;
  - an export on a method is `E0115`, two with one name `E0113`, an async one `E0190`.
- **Web modules:** a program with no system that uses JavaScript functions has profile `wasm-browser`.
- **Effects:** `uses io` is accepted on `extern "js"` functions, and only there.
- **AIR:** `FnKind::ExternJs` functions have no blocks; `Module.js_imports` (with the module path, relative to where the compiler runs) and `Module.js_exports`. The validator checks both.

**Decided:**
- The block's attributes are copied to each function, so the rest of the compiler sees ordinary function items.
- Effects on an `extern "js"` function are optional. The guide says they must be stated; with no effect report entry for them yet (68), requiring a clause would only add noise.
