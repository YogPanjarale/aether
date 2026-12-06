# Async tasks in a web page

Two `async task`s beside an ordinary periodic one (`@profile(wasm_browser)`):

- `source` sends a ping every second;
- `listener` waits for pings with `pings.rx.recv().await`, then awaits the async function `settle`;
- `blinker` waits with `sleep(700 ms).await`.

While a task waits, the page is free: each `.await` that can't finish yet suspends the task, and the runtime polls it again when its message arrives or its time comes.

```sh
cargo build-browser            # once, in the repository: the browser runtime
cd examples/web/beacon
aether build                   # target/wasm32/debug/beacon.wasm and beacon.js
python3 -m http.server 8000    # any static file server will do
```

Then open <http://localhost:8000/web/>. `aether report memory` shows each async task's frame: what it keeps while it waits.
