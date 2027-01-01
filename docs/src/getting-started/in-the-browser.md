# Try it in the browser

Most of this guide describes the language as designed, and its examples are illustrative. This page is different: every program on it is a real Aether program, compiled by today's compiler to WebAssembly and running in this page. Below each one is its complete source, taken from `examples/web/` in the repository when the guide was built.

They're programs for web pages (`@profile(wasm_browser)`), the second milestone of the compiler. A program for a page is a `system` of tasks, just like a satellite's, but its tasks run on the browser's event loop instead of a real-time scheduler.

:::note Running the demos
The demos need the guide served over HTTP; browsers don't load WebAssembly modules from `file://`. If you built the guide yourself, run `npx serve book` or `python3 -m http.server -d book` in `docs/`. If a demo says it isn't built, the guide was built without the Aether compiler: see `docs/README.md`.
:::

## A clock: tasks and channels

Two tasks in one system. `count` runs every second, keeps a counter in `state`, and logs it; every fifth second it sends a `Tick` on a channel. `report` is released by that channel and logs what it got. The log lines show the time since the program started.

<iframe class="live-frame" src="../live/clock/index.html" title="The clock demo" height="250" loading="lazy"></iframe>

```aether examples/web/clock/src/main.ae
{{#include ../../../examples/web/clock/src/main.ae}}
```

Things to notice:

- `task count every 1 s` is periodic; `task report on ticks.rx` runs when a message arrives.
- The channel says how big it is and what happens when it's full (`drop_oldest`), so sending never waits.
- `"{seconds} s"` formats a value into a log line; `{uptime:?}` uses its debug form.

## A beacon: async tasks

`listener` and `blinker` are async tasks. `.await` pauses a task until something happens (a message arrives, or time passes) and gives the page back meanwhile. The compiler turns each async task into a state machine; there are no threads.

<iframe class="live-frame" src="../live/beacon/index.html" title="The beacon demo" height="250" loading="lazy"></iframe>

```aether examples/web/beacon/src/main.ae
{{#include ../../../examples/web/beacon/src/main.ae}}
```

- `pings.rx.recv().await` waits for the next message; `sleep(700 ms).await` waits for time.
- `async fn settle` is an async function: it can `.await`, and its callers `.await` it.
- In a page, a loop that never waits would freeze the browser, so the compiler rejects one (`E0504`). These loops all await.

## A panel: the page's elements

The `web.dom` module, written in Aether, gives a program handles to the page's elements. Each task here waits for an event with `next_event(...).await` and updates the page.

<iframe class="live-frame" src="../live/panel/index.html" title="The panel demo" height="250" loading="lazy"></iframe>

```aether examples/web/panel/src/main.ae
{{#include ../../../examples/web/panel/src/main.ae}}
```

- `dom.query("#ping")` gives an `Element?`: there may be no such element. `.or_raise(PanelFault.MissingElement)` turns "none" into a fault.
- `on fault restart` on each task says what happens then: the task starts again.
- `c == c` is false only for NaN, which `value_number()` gives when the input isn't a number.

## A gauge: JavaScript and Aether calling each other

`extern "js"` declares functions written in JavaScript (here in `gauge.js`, beside the program), and `@export(js)` makes an Aether function callable from the page. Press the button to call `mean` and `fahrenheit` from JavaScript; clear the readings first to see `mean` divide by zero, which raises a fault in Aether that reaches JavaScript as an `AetherFault` error.

<iframe class="live-frame" src="../live/gauge/index.html" title="The gauge demo" height="210" loading="lazy"></iframe>

```aether examples/web/gauge/src/main.ae
{{#include ../../../examples/web/gauge/src/main.ae}}
```

```js examples/web/gauge/src/gauge.js
{{#include ../../../examples/web/gauge/src/gauge.js}}
```

- `uses io` on a JavaScript function says it does I/O. That is a note to the reader for now: the compiler doesn't yet make callers declare `io`, as it does for effects such as `alloc`.
- Numbers, `Bool`, `Str` and slices of numbers cross the boundary; the generated loader converts them.

## Corridors: a game

A first-person maze. Find the green beacon. Click the view, then use the arrow keys or WASD (or the buttons). Each frame, a task casts one ray per screen column through the map, finds the first wall, and draws a strip whose height shrinks with distance. Aether does all of that, trigonometry included; `screen.js` only draws the strips on a canvas and reports the keys held.

<iframe class="live-frame" src="../live/corridors/index.html" title="The Corridors game" height="540" loading="lazy"></iframe>

```aether examples/web/corridors/src/main.ae
{{#include ../../../examples/web/corridors/src/main.ae}}
```

- The map is an array constant, `WALLS`, one binary literal per row: `1` is wall. Its index is a range type, `Size range 0..16`, so the compiler knows every lookup is in bounds and adds no check.
- `angle.cos()` and `angle.sin()` give the ray's direction. In a web page they are the browser's own `Math.cos` and `Math.sin`, so they add almost nothing to the download.
- `while hit == 0 bound 40` is a loop with a bound: the compiler knows it ends, so the frame can't freeze the page.
- `x.floor() as Int32` turns a float into an integer explicitly; Aether never converts between them silently.

## A ground-station dashboard

The satellite program from [the onboard computer example](../example/onboard-computer.md) sends a housekeeping packet each second. This page decodes those packets with `Housekeeping.decode`, using the very same `packet` definition as the satellite: its `aether.toml` depends on the satellite's project, and `import obc.telemetry.{Housekeeping}` reads the satellite's own file. `decode` checks the length, the header, the CRC and the mode before the page sees any field.

Here it replays packets recorded from the simulator during an eclipse: watch the battery sag and the fault count climb, and note that packet 5 never arrives, because the link drops. One deliberately damaged copy of a packet is also sent, and counted as rejected. With the compiler installed, run `aether sim --for 600s --bridge 8090` in `examples/obc` and choose "Connect to a local simulator" to see it live.

Live, the page can also command the satellite. A second task waits for the Send button and encodes the satellite's own telecommand, `SetMode`, which the simulator sends up the satellite's uplink. The satellite's `uplink` task decodes it and logs `command: mode Safe`, which the simulator also sends to the page, and the next housekeeping packet reports the new mode. In safe mode the satellite saves power and sends a packet every 5 s instead of every second. The recording can't obey commands, so the button is off until you connect to a simulator; it does replay the satellite's log, where the low-battery faults pile up once the eclipse starts.

<iframe class="live-frame" src="../live/dashboard/index.html" title="The dashboard demo" height="370" loading="lazy"></iframe>

```aether examples/web/dashboard/src/main.ae
{{#include ../../../examples/web/dashboard/src/main.ae}}
```

```aether examples/obc/src/telemetry.ae (shared with the satellite)
{{#include ../../../examples/obc/src/telemetry.ae}}
```

```aether examples/obc/src/commands.ae (shared with the satellite)
{{#include ../../../examples/obc/src/commands.ae}}
```

## Build them yourself

With the compiler built (see `QUICKSTART.md` in the repository):

```sh
cargo build-browser                 # once, in runtime/aether_rt: the browser runtime
cd examples/web/corridors
aether build                        # target/wasm32/debug/corridors.wasm and corridors.js
aether report size                  # what the page downloads, and where the bytes go
python3 -m http.server 8000         # then open http://localhost:8000/web/
```

Each example's `README.md` says more. `SPEC.md`, Appendix D, is the exact description of what the compiler does for web pages today.
