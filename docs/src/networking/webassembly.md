# WebAssembly and the browser

Aether compiles to WebAssembly through the same pipeline as every other target: the compiler lowers your program to AIR, AIR to LLVM IR, and LLVM's `wasm32` backend produces the module. Nothing about the language changes. The same packets, codecs, units and typed topics that run on a flight computer can run in a web page.

Aether suits WebAssembly for the same reasons it suits microcontrollers:

- **No garbage collector to ship.** Memory is freed when its owner goes out of scope, so the module carries no collector and has no collection pauses.
- **No hidden runtime.** The [pay-for-what-you-use rule](overview.md#pay-only-for-what-you-use) applies: the executor, formatting code and codecs are included only if your program uses them.
- **No panics.** Aether has no unwinding, so the module carries no unwinding tables or landing pads.
- **Declared memory.** Each heap has a limit, and the memory report lists them beside the channels and task state.

:::planned Partly available
The `wasm-browser` profile is built: async and periodic tasks, heaps, `web.dom` for basic page elements, a `net.ws` client, and number, `Bool`, `Str` and slice values to and from JavaScript (`SPEC.md` Appendix D). Not built: `wasm-wasi`, `net.http` and `net.mqtt`, `#html`, `@derive(Js)`, `JsValue`, strings returned by JavaScript, `Result` and `async fn` across the boundary, `[budget] memory`, `aether serve` and `aether new --template`.
:::

## Two profiles

| | `wasm-browser` | `wasm-wasi` |
| --- | --- | --- |
| Runs in | A web page, on the main thread | Wasmtime, WasmEdge, edge platforms, plugin hosts |
| Real-time tasks | No | No |
| Async tasks | Yes, on the browser's event loop | Yes |
| `block` effect | Forbidden | Allowed |
| `hw`, `irq` | No | No |
| Networking | `net.http` and `net.ws` clients, `net.mqtt` over WebSocket | All of `net` through WASI sockets |
| `os` (files, clocks, environment) | No | Through WASI |
| `web` (DOM, events, storage) | Yes | No |
| `Heap<N>` | Yes | Yes |

In `aether.toml` the profiles are written `"wasm-browser"` and `"wasm-wasi"`; in `@profile(...)` they are `wasm_browser` and `wasm_wasi`.

The WebAssembly profiles are a separate branch from the [`bare-metal` → `realtime` → `native` chain](../targets/profiles.md#profiles-nest). Code that uses no `hw`, `irq` or `block` and declares no real-time tasks compiles for every profile, which in practice means your data types, packets, codecs, protocol definitions, unit conversions and pure algorithms. Those are exactly the parts worth sharing between a device and its web interface.

### Why `block` is forbidden in the browser

A web page's main thread must never wait: while it waits, the page cannot paint or respond to input. Aether already tracks waiting as the [`block` effect](../memory/effects.md), so the browser rule is a one-line effect rule, and the compiler enforces it like any other:

```diag
error[E0403]: effect `block` is not allowed in profile `wasm-browser`
  --> src/sync.ae:8:5
   |
 8 |     commands.tx.send(cmd)
   |     ^^^^^^^^^^^^^^^^^^^^^ `commands` has `overflow = block`, so `send` may wait
   |
note: the browser's main thread must never wait; waiting freezes the page
help: use `.send(cmd).await` from an async task, or choose `overflow = drop_oldest`
```

## Building

```sh
$ aether new --template web dashboard
$ cd dashboard
$ aether build --release
$ ls target/wasm32/release
dashboard.wasm      the compiled module
dashboard.js        ES module that loads the .wasm and provides its imports
dashboard.d.ts      TypeScript types for everything exported to JavaScript
index.html          copied from web/
$ aether serve      # local server that rebuilds on save
```

```toml aether.toml
[package]
name = "dashboard"
version = "0.1.0"
edition = "2027"

[target]
profile = "wasm-browser"
arch = "wasm32"

[budget]
memory = "8 MiB"         # linear memory
download = "150 KiB"     # .wasm + .js after gzip; a release build fails above it

[dependencies]
fleet = { path = "../fleet" }    # packets and topics shared with the flight software
```

The `download` budget treats page weight the way `flash` treats a microcontroller's storage: as a limit the build enforces, with `aether report size` showing where the bytes go.

## A small web app

A browser program is a `system`, like any other Aether program. Its tasks are async tasks driven by the browser's event loop, so they don't need a priority.

```aether src/main.ae
import web.dom

@fault
enum UiFault { MissingElement }

@profile(wasm_browser)
system Counter {
    async task ui on fault ignore {
        let label = dom.query("#count").or_raise(UiFault.MissingElement)
        let button = dom.query("#increment").or_raise(UiFault.MissingElement)
        var count: Int64 = 0
        loop {
            button.next_event(.Click).await
            count += 1
            label.set_int(count)
        }
    }
}
```

There is no callback to register and no closure to keep alive: the task waits for the next click the same way a flight task waits for the next telecommand. `web.dom` is a small module written by hand for now; the plan is to generate it from the browser's WebIDL definitions, with JavaScript glue only for the methods your program calls.

For views with more structure, the `web.html` package provides an `#html` [macro](../extending/macros.md) that compiles HTML templates to DOM calls at build time, with values escaped automatically:

```aether
let row = #html {
    <tr class={if hk.faults > 0 { "fault" } else { "" }}>
        <td>{hk.temp}</td>
        <td>{hk.battery}</td>
        <td>{hk.op_mode}</td>
    </tr>
}
table.append(row)
```

The template is checked at compile time: an unclosed tag, an unknown attribute or an interpolated value without a text representation is a build error, not a broken page. [A ground-station dashboard](../example/ground-dashboard.md) builds a complete app this way.

## Calling JavaScript

`extern "js"` declares functions implemented in JavaScript, the way `extern "C"` declares C functions. Like C declarations, they must state their effects, because the compiler cannot see inside them; the [effects report](../targets/reports.md) lists each one as an assumption.

```aether
@js(module = "./chart.js")
extern "js" {
    fn plot_point(series: Str, t: Float64, value: Float64) uses io
    fn performance_now() -> Float64
}
```

```js chart.js
export function plot_point(series, t, value) { chart.data[series].push({ x: t, y: value }); chart.update(); }
export function performance_now() { return performance.now(); }
```

Values cross the boundary according to their types:

| Aether | JavaScript | How |
| --- | --- | --- |
| `Int8` … `Int32`, `UInt8` … `UInt32`, `Float32`, `Float64` | `number` | Passed directly |
| `Int64`, `UInt64` | `bigint` | Passed directly |
| `Bool` | `boolean` | Passed directly |
| Quantities such as `Volt`, `Celsius` | not passed implicitly | Convert with `.value_in(mV)`, so the unit is visible at the boundary |
| `Str`, `String<N>` | `string` | Copied, UTF-8 to UTF-16 |
| `&[UInt8]`, `&[Float32]`, … | `Uint8Array`, `Float32Array`, … | A view into linear memory, valid only during the call |
| Structs with `@derive(Js)` | Plain objects | Copied field by field |
| `JsValue` | any value | An opaque handle; Aether cannot look inside it |
| `async fn` results | `Promise` | Awaitable on both sides |

Borrows that outlive the call, `&var` references and `Owned<T>` cannot cross, because JavaScript could keep them after Aether has freed or moved the value (`E1201`).

## Calling Aether from JavaScript

`@export(js)` makes a function callable from JavaScript, so you can use Aether for one part of an existing web app, such as decoding telemetry, without rewriting the rest:

```aether src/lib.ae
import fleet.telemetry.Housekeeping

@derive(Js)
pub struct HkView { pub temp_c: Float64, pub battery_mv: Float64, pub op_mode: Str, pub faults: UInt16 }

@export(js)
pub fn decode_housekeeping(bytes: &[UInt8]) -> Result<HkView, DecodeError> {
    let hk = Housekeeping.decode(bytes)?
    Ok(HkView {
        temp_c: hk.temp.value_in(degC),
        battery_mv: hk.battery.value_in(mV),
        op_mode: hk.op_mode.name(),
        faults: hk.faults,
    })
}
```

The generated `.d.ts`:

```ts
export interface HkView { temp_c: number; battery_mv: number; mode: string; faults: number }
/** @throws DecodeError */
export function decode_housekeeping(bytes: Uint8Array): HkView;
```

An `Err` becomes a thrown JavaScript `Error` with the error's name and message, and an exported `async fn` returns a `Promise`.

## `wasm-wasi`

`wasm-wasi` is planned for after the primary targets; this section describes the design. The `wasm-wasi` profile targets WebAssembly runtimes outside the browser: serverless and edge platforms, plugin systems, and sandboxes for untrusted code. It has the full `net` module, files and clocks through WASI, and allows `block`. It is a good fit for ground-segment services that should run anywhere, such as a telemetry decoder deployed next to a broker.

:::design What WebAssembly does and does not speed up
WebAssembly runs Aether code at near-native speed, which helps with decoding, numeric work such as orbit propagation, and anything that would otherwise churn a garbage collector. It does not make the DOM faster: every DOM call still goes through the browser's JavaScript bindings. Aether keeps that crossing cheap by generating only the glue you use and by passing byte views instead of copies, but a page that mostly rearranges DOM nodes will not be dramatically faster than well-written JavaScript. The bigger win is sharing checked code between the device and its interface.
:::

:::planned Later WebAssembly work
Running async tasks on Web Workers (which needs WebAssembly threads and cross-origin isolation), the WebAssembly Component Model and WASI 0.2 interfaces, and `wasm-wasi` server templates are designed for later releases.
:::
