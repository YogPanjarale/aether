# The page's elements

Four `async task`s drive a page through `web.dom` (`@profile(wasm_browser)`). Each one finds its elements with `dom.query`, then waits for events in a loop:

- `counter` counts clicks with `button.next_event(.Click).await` and shows the count with `set_int`;
- `converter` waits for `.Input` on a number field and shows it in °F with `set_number`;
- `recorder` creates list items with `dom.create("li")`, marks warm readings with `set_class`, and `append`s them;
- `clearer` empties the list with `clear`.

A task waits for one event at a time, and events while it isn't waiting are missed. A missing element raises `PanelFault.MissingElement`; `on fault restart` tries again at the next step.

```sh
cargo build-browser            # once, in the repository: the browser runtime
cd examples/web/panel
aether build                   # target/wasm32/debug/panel.wasm and panel.js
python3 -m http.server 8000    # any static file server will do
```

Then open <http://localhost:8000/web/>.
