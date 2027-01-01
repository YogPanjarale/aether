# HTTP and WebSockets

HTTP is how robots report to fleet servers, how ground software exposes status pages, and how almost everything on the web talks. Aether's `net.http` module aims to feel like `fetch` in JavaScript while keeping every buffer bounded and visible.

:::planned Mostly planned
`net.http`, JSON, TLS, `#route` and `url"..."` aren't built. WebSockets are, in a smaller form than below: a client for web pages (`net.ws`, `SPEC.md` D.7) and a server for native programs on Linux (`net.ws_server`, `SPEC.md` E.13). Both receive into a buffer you own, and neither has timeouts; the server has no `wss://`.
:::

## A client that reads like `fetch`

Here is a request in JavaScript:

```js
const res = await fetch(`https://ops.example.com/passes?station=${id}`);
if (!res.ok) throw new Error(`HTTP ${res.status}`);
const passes = await res.json();
```

And the same request in Aether:

```aether
let res = api.get(url"https://ops.example.com/passes?station={id}").await?
res.ensure_ok()?
let passes: Passes = res.json().await?
```

The shape is the same: build a URL, await the response, check the status, decode the body. Three things differ, and each is deliberate:

- `api` is a **client value** with fixed-size buffers, not a global function. Its memory is in the report.
- `Passes` is a **type with a capacity**, so decoding cannot grow without limit.
- Failures are **values**: `?` passes an `http.Error` up instead of throwing.

`url"..."` is a [tagged literal](../extending/operators-literals-derives.md#tagged-literals). The compiler parses the template, checks that it is a valid URL, and works out the longest URL it can produce: here, the template plus the ten digits a `UInt32` station ID can need. The URL is built in a fixed buffer, with no allocation.

## Declaring a client

A client is usually task state:

```aether
import net.http
import codec.json.Json

@derive(Json)
struct Pass {
    start: Timestamp
    duration: Duration
    max_elevation: Angle
}

type Passes = Vec<Pass, 16>

async task scheduler priority background
    state api: http.Client<conns = 1, body = 8 KiB, tls = Tls> = http.Client.new(timeout: 10 s)
{
    loop {
        match refresh(&var api).await {
            Ok(passes) => plan.tx.send(passes).await
            Err(e) => log.warn("pass refresh failed: {e:?}")
        }
        sleep(15 min).await
    }
}

async fn refresh(api: &var http.Client) -> Result<Passes, http.Error> uses net, await {
    let res = api.get(url"https://ops.example.com/passes?station=7").await?
    res.ensure_ok()?
    res.json().await
}
```

| Parameter | Meaning |
| --- | --- |
| `conns` | Connections the client may hold open at once; each counts against the network's sockets |
| `body` | Largest response body the client will buffer; larger bodies must be streamed |
| `headers` | Maximum number of response headers kept (default 24) |
| `tls` | `Tls` to allow `https`, or `None` (the default) to leave TLS out of the image |
| `timeout` | Default timeout for every request; can be overridden per request |

## Responses borrow the client

A response's body lives in the client's buffer, so the response borrows the client. With `conns = 1` you cannot hold two responses at once, and the [borrow checker](../memory/borrowing.md) says so:

```aether fails
let a = api.get(url"https://ops.example.com/passes").await?
let b = api.get(url"https://ops.example.com/weather").await?
use_both(a.json().await?, b.json().await?)
```

```diag
error[E0302]: cannot borrow `api` mutably while a response still borrows it
  --> src/sched.ae:22:13
   |
21 |     let a = api.get(url"https://ops.example.com/passes").await?
   |             --- `a` borrows the body buffer of `api`
22 |     let b = api.get(url"https://ops.example.com/weather").await?
   |             ^^^ second request needs `api` again
23 |     use_both(a.json().await?, b.json().await?)
   |              - `a` is still used here
   |
help: decode `a` before sending the next request, or declare the client with `conns = 2`
```

Decoding first, `let passes: Passes = a.json().await?`, copies the data out and ends the borrow.

## Sending data

```aether
// JSON body; Content-Type is set for you
let res = api.post(url"https://ops.example.com/passes/{pass_id}/ack", json: &ack).await?

// everything else goes through fetch, with named arguments
let res = api.fetch(
    url"https://ops.example.com/logs/{day}",
    method: .Put,
    headers: [("If-Match", etag.as_str())],
    body: log_bytes,
    timeout: 30 s,
).await?
```

The request is written straight from your data into the connection's transmit buffer; nothing is copied into an intermediate string.

## Streaming large bodies

A firmware image does not fit an 8 KiB body buffer, and it should not have to. Read it in chunks and write each one to flash as it arrives:

```aether
async fn download_image(api: &var http.Client, slot: &var FlashSlot) -> Result<Size, UpdateError>
    uses net, await, hw
{
    var res = api.get(url"https://updates.example.com/obc/latest.bin").await?
    res.ensure_ok()?
    var written = 0
    while let Some(chunk) = res.next_chunk().await? {
        slot.write_at(written, chunk)?
        written += chunk.len()
    }
    Ok(written)
}
```

## JSON

`@derive(Json)` generates an encoder and decoder from a type's fields. Because Aether types have capacities, decoding is bounded: a string field of type `String<32>` cannot receive a 10 KB string, and a `Vec<Pass, 16>` cannot receive 17 passes. Input that does not fit is an error, with a path to the offending value:

```text
Err(JsonError.Capacity { path: "passes[16]", limit: 16 })
```

Unknown fields are ignored by default, and `@json(rename = "maxElevation")` maps a field to a different name. The derive itself is ordinary Aether code; see [Writing your own derives](../extending/operators-literals-derives.md#writing-your-own-derives).

## Serving HTTP

An HTTP server accepts requests and pairs each one with a **reply token**, exactly like a [protocol](../hardware/protocols.md) endpoint. The reply must be used exactly once, so a handler that forgets to answer, or answers twice, does not compile.

```aether
async task api_server priority background
    state server: http.Server<conns = 4, request = 2 KiB, response = 8 KiB> = http.Server.new()
{
    server.listen(port: 8080).await.or_raise(LinkFault.Bind)
    loop {
        let (req, reply) = server.accept().await
        let sent = #route req {
            GET "/health" => reply.text("ok").await
            GET "/housekeeping/latest" => {
                let hk = health.with(|h| h.housekeeping())
                reply.json(&hk).await
            }
            GET "/frames/{seq: UInt16}" => match archive.find(seq) {
                Some(f) => reply.bytes(f.bytes(), content_type: "application/octet-stream").await
                None => reply.status(404).text("no such frame").await
            }
            POST "/commands" => match req.json<Command>() {
                Ok(cmd) => match commands.tx.try_send(cmd) {
                    Ok(()) => reply.status(202).empty().await
                    Err(Full(_)) => reply.status(503).text("command queue full").await
                }
                Err(_) => reply.status(400).text("malformed command").await
            }
            _ => reply.status(404).empty().await
        }
        if let Err(e) = sent { log.warn("api: {e:?}") }
    }
}
```

`#route` is a [macro](../extending/macros.md) from `net.http`. At compile time it parses each route, gives path parameters their types (`seq: UInt16`, so `/frames/70000` is a 404, not an overflow), and generates a matcher with no allocation and no regular expressions. Every arm must produce the reply's result, so `sent` is a `Result<(), http.Error>` and the `_` arm is required, as in `match`. A route that can never be reached is an error:

```diag
error[E1103]: route `GET "/frames/latest"` can never match
  --> src/api.ae:19:13
   |
15 |             GET "/frames/{name: Str}" => ...
   |                 --------------------- already matches every `/frames/...` path
...
19 |             GET "/frames/latest" => ...
   |             ^^^^^^^^^^^^^^^^^^^^ unreachable
   |
help: move the literal route above the parameterised one
```

A typed parameter narrows what a route accepts: `GET "/frames/{seq: UInt16}"` followed by `GET "/frames/latest"` is fine, because `latest` is not a `UInt16`.

The loop above handles one request at a time, which is often right for a status endpoint on a microcontroller. `server.serve_concurrent(limit: 4, handler)` runs up to four handlers at once; each handler's future has a size known at compile time and is counted in the memory report.

:::warning Exposing a spacecraft or robot to a network
An HTTP server on a flight or field system is an attack surface. Bind it to a maintenance interface, require authentication (`net.http.auth` provides bearer tokens and HMAC request signing), and keep command endpoints behind the same validation as your telecommand path.
:::

## WebSockets

For a live stream in both directions, such as telemetry to a browser dashboard, use `net.ws`:

```aether
var live = ws.Socket<frame = 4 KiB>.connect(url"wss://ground.example.com/live").await?
live.send_binary(frame.bytes()).await?
match live.recv().with_timeout(30 s).await? {
    ws.Message.Text(t) => handle_text(t)
    ws.Message.Binary(b) => handle_frame(b)
    ws.Message.Close(reason) => log.info("closed: {reason:?}")
}
```

A server upgrades an HTTP request with `reply.upgrade_websocket().await?`, which consumes the reply and returns a WebSocket. In the browser the same `net.ws` API runs on top of the browser's own `WebSocket` object.

## TLS

TLS is never implemented in Aether itself. `net.tls` binds to a vetted implementation: an embedded TLS library on microcontrollers, the operating system's on Linux, and the browser's in a web page. Certificates are set on the client:

```aether
state api: http.Client<conns = 1, body = 8 KiB, tls = Tls> =
    http.Client.new(timeout: 10 s, tls: Tls.config(roots: certs.OPS_CA, verify_host: true))
```

`verify_host` is `true` by default and turning it off produces a warning that `fail_on_assumptions` turns into an error. Using an `https` URL with a client declared `tls = None` is a compile error when the URL is a literal, and `Err(http.Error.TlsNotEnabled)` when it is built at run time.

:::planned HTTP/2 and HTTP/3
The design above targets HTTP/1.1, which every embedded peer and browser speaks. HTTP/2 for the `native` profile would come after it; HTTP/3 is not yet scheduled.
:::
