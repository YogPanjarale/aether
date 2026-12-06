# Calling JavaScript, and being called

A web page and an Aether program, each calling the other (`@profile(wasm_browser)`):

- the `sensor` task calls `draw` and `warn`, declared in an `extern "js"` block and written in `src/gauge.js`;
- the page calls `fahrenheit` and `mean`, marked `@export(js)`.

Numbers, `Bool` and `Str` cross, and so do slices of numbers given to Aether. `Int64` and `UInt64` are `bigint` in JavaScript. A fault in an exported function comes back as a thrown `Error` named `AetherFault`: try the button with no readings.

```sh
cargo build-browser            # once, in the repository: the browser runtime
cd examples/web/gauge
aether build                   # target/wasm32/debug/: gauge.wasm, its loader gauge.js, gauge.d.ts and js/gauge.js
python3 -m http.server 8000    # any static file server will do
```

Then open <http://localhost:8000/web/>. `aether build` copies `src/gauge.js` to `js/gauge.js` beside the loader, which imports it from there.
