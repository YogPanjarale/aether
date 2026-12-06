# Sitting 66: calling JavaScript from WebAssembly

**Goal:** a task calls an `extern "js"` function and the JavaScript runs.

**Done when:** a program with `extern "js"` functions builds, and in Node its JavaScript module is called with the right values.

## Done

- **The JS ABI (`aether_llvm/src/js.rs`):** small integers and `Bool` as `i32`, 64-bit integers as `i64` (`bigint`), floats as themselves, and `Str` and slices as a pointer and a length.
- **Imports:** each `extern "js"` function gets an LLVM body that converts its arguments and calls the WebAssembly import `js` / its qualified name. It never raises.
- **Loader:** generated from the module now (`js::loader`, replacing `link::loader`).
  - It imports each `@js` module and supplies a wrapper per import that turns values into JavaScript ones: `>>> 0` for `UInt32`, `BigInt.asUintN` for `UInt64`, strings decoded from UTF-8, slices as typed-array views.
  - A function without `@js(module)` is looked up in `start({ js })`, then on `globalThis`.
- **Build:** each `@js` module is copied to `js/<file>` beside the loader. The first try copied it beside the loader and overwrote the loader when both were called `gauge.js`. Two modules with one file name are an error.

**Decided:** the import is named after the function's qualified name, so two modules' functions with the same name don't collide.
