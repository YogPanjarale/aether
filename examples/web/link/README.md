# A live reading over a WebSocket

One `async task`, `telemetry`, connects with `ws.connect(url).await` (`net.ws`), shows each reading the server sends with `web.dom`, and when the connection closes or can't be made, waits a second and tries again.

- `socket.recv(&var buf).await` waits for the next message and copies it into `buf`: `Binary(n)`, `Text(n)`, `TooBig(n)` (longer than `buf`, dropped) or `Closed`.
- `socket.send_text(...)` and `send_binary(...)` don't wait; they return `Err(ws.Error.Closed)` on a closed socket.

`server.mjs` is a small WebSocket server in Node, with no packages: it streams a simulated temperature, two bytes every half second.

```sh
cargo build-browser            # once, in the repository: the browser runtime
cd examples/web/link
aether build                   # target/wasm32/debug/link.wasm and link.js
node server.mjs &              # the WebSocket server, on port 8090
python3 -m http.server 8000    # the page; any static file server will do
```

Then open <http://localhost:8000/web/>. Stop the server and start it again: the page says "disconnected", then "no server", and reconnects.
