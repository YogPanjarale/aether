# Networking overview

Satellites talk to ground stations, robots talk to fleet servers, and both increasingly talk to message brokers and web services. Aether's networking libraries cover the protocols these systems use: TCP, UDP, TLS, HTTP, WebSockets and MQTT. They are built around two goals that usually pull against each other:

- **An API as direct as JavaScript's.** Fetching a URL, decoding JSON or publishing to a topic should take one line, not a page of setup.
- **A binary that contains only what you use.** A sensor node that publishes MQTT over plain TCP should not carry an HTTP parser, a TLS library or a DNS resolver.

This chapter covers the shared foundations: the module layout, how Aether keeps unused networking code out of the image, the `net` effect, and plain sockets. [HTTP and WebSockets](http.md) and [Publish/subscribe and MQTT](pubsub.md) build on it, and [WebAssembly and the browser](webassembly.md) shows the same APIs running in a web page.

:::planned Mostly planned
Three smaller modules are built: `net.tcp` (IPv4 connections, for native programs on Linux), `net.ws_server` (WebSocket servers over it) and `net.ws` (a WebSocket client in a web page). They are in `SPEC.md` E.12, E.13 and D.7. UDP, host names, TLS, HTTP, MQTT, the codecs, `with_timeout`, the `net` effect, `network` declarations and networking on a board aren't. `aether report size` works for web pages only, without `--why`.
:::

## The modules

| Module | Provides | Available in |
| --- | --- | --- |
| `net` | Addresses, `TcpStream`, `TcpListener`, `UdpSocket`, DNS lookup | `realtime`, `native`, `wasm-wasi` |
| `net.tls` | TLS 1.2 and 1.3 client and server | `realtime`, `native`, `wasm-wasi`; in the browser the browser handles TLS |
| `net.http` | HTTP/1.1 client and server, URLs, headers | `realtime`, `native`, `wasm-wasi`; client only in `wasm-browser` |
| `net.ws` | WebSocket client and server | as `net.http` |
| `net.mqtt` | MQTT 3.1.1 and 5.0 client | `realtime`, `native`, `wasm-wasi`, `wasm-browser` (over WebSocket) |
| `codec.json`, `codec.cbor` | Encoders and decoders derived from your types | Every profile, including `bare-metal` |

Codecs are separate from transports on purpose: a `bare-metal` board with no network stack can still produce CBOR for a radio link, and a browser can decode the same CCSDS packets the spacecraft sends.

## Pay only for what you use

In many languages, using one function from a networking library links the library's runtime: an event loop, a resolver, a TLS context, a logging framework. Aether's rule is that **a feature is in the image only if something in the program reaches it**. Four mechanisms make that true:

1. **Whole-program compilation.** The compiler sees every module, so generics are specialised for the types you use and unreachable functions are never generated. LLVM's dead-code elimination then removes anything left over.
2. **No ambient runtime.** Nothing registers itself at start-up. Runtime services are pulled in by the declarations that need them: the async executor only if the system has an `async task`, the timer wheel only if something calls `sleep` or `with_timeout`, the DNS resolver only if a host name is resolved.
3. **Features live in types.** Whether a client speaks TLS is a type parameter, `http.Client<..., tls = Tls>`, not a runtime flag. A client declared without TLS cannot reach the TLS code, so the TLS code is not linked.
4. **Literals are checked at compile time.** A URL written as a literal, such as `url"https://ops.example.com/passes"`, is parsed by the compiler. It knows the scheme and the host, so it can tell you at build time that a plain-TCP client cannot fetch an `https` URL, and it can skip DNS entirely for a literal IP address.

You can see the result, and ask why anything is there:

```sh
$ aether report size
```

```text
obc (realtime, thumbv7em, release)                  flash      ram
  core, runtime (scheduler, channels, pools)       14.2 KiB    1.1 KiB
  async executor, timers                            3.0 KiB    0.4 KiB
  net (TCP, UDP, IPv4, ARP)                        18.6 KiB    9.5 KiB
  net.mqtt (QoS 0 and 1, no TLS)                    6.4 KiB    2.3 KiB
  codec.cbor (Housekeeping, Command)                1.9 KiB      —
  application                                      21.7 KiB   14.8 KiB
  total                                            65.8 KiB   28.1 KiB   of 512 KiB / 128 KiB
```

The sizes above are illustrative placeholders, not measurements. `--why` traces a module back to the code that pulled it in:

```sh
$ aether report size --why net.tls
net.tls is linked because:
  src/uplink.ae:9   mqtt.Client<..., tls = Tls> in task `broker_link`
    └ src/uplink.ae:14  url"mqtts://broker.example:8883" needs TLS
```

:::design Why this matters on small machines
A microcontroller with 512 KiB of flash cannot afford a 200 KiB TLS library it never uses, and on the web every kilobyte of WebAssembly is download time. "Zero-cost abstractions" usually describes runtime speed. Aether applies the same idea to image size, and the size report makes the cost of each feature visible in review.
:::

## The `net` effect

Functions that open connections, send or receive over a network declare the `net` effect, alongside the effects in [Effects](../memory/effects.md):

```aether
async fn fetch_passes(api: &var http.Client) -> Result<Passes, http.Error>
    uses net, await
{
    let res = api.get(url"https://ops.example.com/passes?station=7").await?
    res.json().await
}
```

`net` is separate from `io` so that network reach is visible on its own. A reviewer can list every function that can touch the network with `aether report effects --effect net`, and a library can promise it never does: if no public signature in it mentions `net`, the compiler has checked that none of its code can open a connection. That is a useful property for a parser, a codec or a control law you pull in as a dependency.

Network operations are asynchronous, so `net` normally appears together with `await`, and real-time tasks reach the network by handing messages to an async task through a [channel](../concurrency/channels.md).

## Declaring a network

On a microcontroller, the TCP/IP stack is part of your program. You declare it in the system, like a channel or a link:

```aether
system Obc {
    network lan: net.Stack<sockets = 6, buffers = 24 KiB>
        over board.eth0 as net.Ipv4(address: ip"10.0.0.7/24", gateway: ip"10.0.0.1")
    ...
}
```

The stack owns the Ethernet peripheral, its buffers come out of the system's memory budget, and the compiler checks that the sockets and connections your tasks declare fit within `sockets = 6`:

```diag
error[E1105]: network `lan` has 6 sockets, but tasks need up to 7
  --> src/main.ae:4:5
   |
 4 |     network lan: net.Stack<sockets = 6, buffers = 24 KiB>
   |     ^^^^^^^ declared here
   |
note: ground_link: 1 (UdpSocket), broker_link: 1 (mqtt.Client), api_server: 4 (http.Server conns = 4),
      scheduler: 1 (http.Client conns = 1)
help: raise `sockets` to 7, or lower `conns` on `api_server`
```

On `native` and the WebAssembly profiles you can omit the declaration: the program uses the operating system's or the browser's network.

| Profile | Stack underneath |
| --- | --- |
| `bare-metal` | None by default; declare one explicitly with a [custom runtime](../extending/runtimes.md) |
| `realtime` | An embedded TCP/IP stack linked into the image, sized by the `network` declaration |
| `native` | Kernel sockets on `io_uring` (Linux), `kqueue` (macOS) or IOCP (Windows) |
| `wasm-wasi` | WASI sockets |
| `wasm-browser` | No raw sockets; `fetch` and `WebSocket` only |

## Sockets

Most programs use HTTP or MQTT, but the layer underneath is there when a link needs its own protocol. Socket buffer sizes are part of the type, so they appear in the memory report:

```aether
async fn send_dump(dump: &[UInt8]) -> Result<(), net.Error> uses net, await {
    var conn = TcpStream<rx = 2 KiB, tx = 8 KiB>.connect(ip"10.0.0.2:7000")
        .with_timeout(2 s).await?
    conn.write_all(dump).with_timeout(5 s).await?
    conn.close().await
}
```

`ip"10.0.0.2:7000"` is a [tagged literal](../extending/operators-literals-derives.md#tagged-literals): the compiler parses the address, so a typo such as `ip"10.0.0.256:7000"` is a build error rather than a runtime failure. With more than one network declared, pass `via: lan` to choose one.

The compiler warns when a network operation is awaited without a timeout, because a peer that never answers would otherwise hold the task forever:

```diag
warning[W1101]: network read awaited without a timeout
  --> src/dump.ae:12:20
   |
12 |     let n = conn.read(&var buf).await?
   |                     ^^^^^^^^^^^^^^^^^ can wait forever if the peer stops responding
   |
help: add `.with_timeout(...)`, or give the stream a default with `.timeout(5 s)` after `connect`
```

UDP sockets work the same way; [Async tasks](../concurrency/async-tasks.md#networking) shows a telecommand listener.
