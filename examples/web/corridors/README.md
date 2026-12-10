# Corridors

A small first-person maze game: find the green beacon in a dark station. The game is an Aether program for a web page; it's on the guide's "Try it in the browser" page too.

- **Ray casting, in Aether.** A periodic task, `frame`, runs about 30 times a second. It moves the player (sliding along walls), then casts one ray per screen column through the map, a grid stepped cell by cell, and draws a strip whose height shrinks with the distance to the wall it hit. The map is a `match` on the row with one binary literal per row.
- **JavaScript does only what Aether can't yet.** `src/screen.js`, declared with `extern "js"`, draws the strips on a canvas, reports which keys are held, and lends `sin` and `cos`.
- **The page can't freeze:** the ray's loop is `while … bound 40`, so the compiler knows each frame ends.

```sh
cargo build-browser            # once, in the repository: the browser runtime
cd examples/web/corridors
aether build                   # target/wasm32/debug/corridors.wasm and corridors.js
aether report size             # about 20 KiB after gzip as a release build
python3 -m http.server 8000    # the page; any static file server will do
```

Then open <http://localhost:8000/web/>. Arrow keys or WASD move; the buttons work on touch screens.
