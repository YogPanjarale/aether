# Web pages

::: objectives
- build a program for a web page, and run it in a page or in Node;
- know what changes in the `wasm_browser` profile, and why;
- call JavaScript from Aether, and export Aether functions to JavaScript;
- use the page's elements with `web.dom`, and a server with `net.ws`;
- measure what a page downloads with `aether report size`;
- follow the dashboard, which shows the satellite's telemetry in a page.
:::

## A page's program

`@profile(wasm_browser)` makes a program for a web page. `aether build` writes three files: a WebAssembly module, a JavaScript *loader* that starts it, and TypeScript types for the loader. Tasks run on the browser's event loop:

@run 10/clock.ae

The page's own script calls the loader's `start()`. This course runs pages in Node instead of a browser, with a small script that loads the module, starts it, and stops it after a time:

@code 10/run-page.mjs

@fig page-runtime What `aether build` makes for a page, and how the loader runs it: `aether_step` runs released tasks and says when to call again.

The times are real milliseconds from the page's start, so they vary.

## What changes in a page

A page has no deadlines. Tasks run one at a time on the browser's event loop, whenever the page gets to them, so nothing can promise when. `priority`, `deadline` and `@wcet` are refused:

@run 10/web-priority.ae

A page has no hardware, so boards can't be imported. The help suggests sharing the portable code instead, which the dashboard does:

@run 10/web-board.ae

A loop that never waits would freeze the page:

@run 10/web-loop.ae

Async tasks work as in a native program (chapter 9), and leave the page free while they wait:

@run 10/web-async.ae

`settle(300 ms)` took 318 ms: a page's timers fire when the browser (here Node) gets to them.

Heaps, `List`, `Text` and `HashMap` work in a page as in a native program, with the browser runtime's own allocator.

## JavaScript

`extern "js"` declares JavaScript functions Aether can call. `@export(js)` makes an Aether function callable from JavaScript, as an export of the loader:

@code 10/js-calls.ae

The build writes the loader's types; the two exports are at the end:

@code 10/js-calls.mjs

@out 10/js-calls

`draw` was provided in `start({ js: { draw } })`. `mean` of an empty array divides by zero; in JavaScript the fault is an exception, `AetherFault`, whose message names it.

### What can cross

Numbers, `Bool`s and strings cross, and arrays of numbers as typed arrays. A quantity can't, since JavaScript would see a bare number and lose the unit:

@run 10/js-quantity.ae

@fig boundary The types that can cross between Aether and JavaScript.

JavaScript runs only in a page:

@run 10/js-realtime.ae

::: planned More of the boundary
Structs, enums, options and tuples can't cross yet (`E0190`).
:::

## The page's elements

`web.dom` finds elements, sets their text, numbers and classes, and waits for events. This task counts clicks on a button. It needs a page with `#ping` and `#pings` elements, so here it's built and not run:

@run 10/dom.ae

`next_event(.Click).await` waits for the next click; the page is free meanwhile. `web.dom` is for pages only:

@run 10/dom-realtime.ae

## WebSockets

`net.ws` is a WebSocket client for pages. Here it talks to the echo server from chapter 9, built for Linux, while the page runs in Node:

@run 10/ws-client.ae

The server greets the client with `hello` (5 bytes of text), and echoes the client's 17-byte message back as binary.

## Download size

What a page downloads matters. `aether report size` builds the release module and says where its bytes go:

@run 10/size.ae

Most of a small page is the runtime and its data, about 78 KiB of the 97 KiB here. (`report size` calls a single-file program's module `main.wasm`.) A project can set a budget, `[budget] download = "64 KiB"` in `aether.toml`; `aether build --release` then refuses a page over it, `E0507`.

## The dashboard

`examples/web/dashboard` in the repository is the satellite's ground station as a web page. It connects to the simulator's WebSocket bridge (`aether sim --bridge 8090`) or to the native ground station of chapter 9, decodes each packet with the satellite's own `Housekeeping`, and shows it. Its manifest names the satellite's project as a dependency:

@code 10/dashboard/aether.toml

@fig dashboard The dashboard between the simulator's bridge and the page.

The panel is a struct of elements, filled in by `show`:

@code 10/dashboard/src/main.ae 9-51

A second task waits for the Send button, and encodes the satellite's own `SetMode`:

@code 10/dashboard/src/main.ae 125-153

Checked, built and measured:

@code 10/dashboard.cmds
@out 10/dashboard

The total, 39.1 KiB after gzip, is within the project's 64 KiB budget. `SPEC.md` quotes 21.5 KiB for the same page at an earlier sitting, when the runtime was 33.3 KiB; the runtime measured here is 71.5 KiB.

To see it working, run the OBC with `aether sim --for 600s --bridge 8090` in `examples/obc`, and serve `examples/web/dashboard` over HTTP, as the repository's `examples/web/dashboard/README.md` describes. This course didn't open it in a browser: what's shown above is the build.

## Common mistakes

::: mistake Real-time clauses in a page
`E0406`. A page can't promise a deadline; take the clause out.
:::

::: mistake Passing a quantity to JavaScript
`E1201`. Pass `x.value_in(unit)` and name the unit in the parameter.
:::

::: mistake Importing the board into the page
`E0110`. Put shared types and packets in a module both programs import, as the dashboard does through `[dependencies]`.
:::

## Summary

- `@profile(wasm_browser)` builds a `.wasm` module, a loader and its types; tasks run on the browser's event loop, without deadlines.
- `extern "js"` and `@export(js)` cross the boundary with numbers, booleans, strings and arrays of numbers; faults become exceptions.
- `web.dom` and `net.ws` reach the page and servers; `report size` measures what the page downloads.

## Exercises

1. Export `checksum(bytes: &[UInt8]) -> UInt32`, the sum of the bytes modulo 65536, and call it from Node on `"hello"`.
2. Fix `js-quantity.ae` so it passes the voltage to JavaScript in millivolts.
3. Write a page task that logs `tick 1` to `tick 4`, 250 ms apart, and then nothing more.

## Solutions

**1.** `TextEncoder` gives the string's bytes as a `Uint8Array`:

@code 10/ex1-checksum.mjs

@run 10/ex1-checksum.ae

**2.** The parameter is a `Float64` named for its unit. The loader looks the function up on `globalThis`:

@code 10/ex2-quantity.mjs

@run 10/ex2-quantity.ae

**3.** A task can't stop itself, so its `state` remembers how many ticks it has logged:

@run 10/ex3-ticker.ae
