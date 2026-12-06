# A clock in a web page

The first Aether program for the browser (`@profile(wasm_browser)`): two tasks on the page's event loop, talking through a channel.

```sh
cargo build-browser            # once, in the repository: the browser runtime
cd examples/web/clock
aether build                   # target/wasm32/debug/clock.wasm and clock.js
python3 -m http.server 8000    # any static file server will do
```

Then open <http://localhost:8000/web/> and the log lines appear in the page. `clock.js` is the loader `aether build` writes: `start()` fetches `clock.wasm`, starts the program and runs its tasks from `setTimeout`.
