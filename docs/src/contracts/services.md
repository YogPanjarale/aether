# Services

gRPC pairs protobuf messages with **services**: named remote calls with typed requests and responses, from which clients and servers are generated in any language. Aether's `service` declaration does the same with [schemas](schemas.md), and lets one service run over the transports these systems actually have: HTTP between computers, MQTT through a broker, and a radio link to a spacecraft.

:::planned Not in the compiler yet
`service` is `E0190` in today's compiler, and there is no `rpc` module, HTTP or MQTT. Programs talk to each other today with `net.tcp` and WebSockets (`net.ws`, `net.ws_server`).
:::

## Declaring a service

```aether src/schemas/ops.ae
service GroundOps {
    rpc list_passes(PassQuery) -> PassList                      @deadline(5 s)
    rpc send_command(CommandRequest) -> CommandAck              @deadline(2 s)
    rpc watch_housekeeping(HkFilter) -> stream Housekeeping
    rpc upload_plan(stream PlanBlock) -> UploadSummary          @deadline(60 s)
}

schema PassQuery {
    station: UInt16           @ 1
    days: UInt8 range 1..=7   @ 2
}

schema PassList {
    passes: Vec<Pass, 32>     @ 1
}
```

| Form | Meaning | gRPC equivalent |
| --- | --- | --- |
| `rpc f(A) -> B` | One request, one response | Unary |
| `rpc f(A) -> stream B` | One request, a stream of responses | Server streaming |
| `rpc f(stream A) -> B` | A stream of requests, one response | Client streaming |
| `rpc f(stream A) -> stream B` | Both directions stream | Bidirectional streaming |

Every call has a deadline. `@deadline` sets the default; a caller can shorten it but not remove it, so no call can wait forever on a peer that has gone quiet.

## Implementing a service

The declaration generates a trait, `GroundOps.Handler`, with one async method per `rpc`:

```aether
struct Ops { planner: PassPlanner }

impl GroundOps.Handler for Ops {
    async fn list_passes(&var self, q: PassQuery, ctx: &rpc.Context) -> Result<PassList, rpc.Status>
        uses await
    {
        let passes = self.planner.next(q.station, days: q.days)
            .ok_or(rpc.Status.not_found("unknown station"))?
        Ok(PassList { passes })
    }

    async fn watch_housekeeping(&var self, f: HkFilter, out: &var rpc.Sender<Housekeeping>, ctx: &rpc.Context)
        -> Result<(), rpc.Status> uses await
    {
        loop {
            let hk = latest_hk.recv().await
            if f.matches(&hk) { out.send(hk).await? }    // returns Err when the client goes away
        }
    }

    ...
}
```

Returning the response is the reply, so unary handlers need no reply token. Missing a method, or returning the wrong type, is an ordinary trait error. Errors use `rpc.Status` with gRPC's status codes (`not_found`, `invalid_argument`, `unavailable`, `deadline_exceeded`, …), so they map cleanly onto every transport.

Requests are decoded and checked before your code runs: capacities, range types such as `days: UInt8 range 1..=7`, and schema invariants. A request with `days = 30` gets `invalid_argument` without reaching `list_passes`.

## Calling a service

```aether
var ops = GroundOps.Client.connect(&var api, url"https://ops.example.com/rpc")
let passes = ops.list_passes(PassQuery { station: 7, days: 2 }).await?

var hk = ops.watch_housekeeping(HkFilter.all()).await?
while let Some(h) = hk.next().await? { show(h) }
```

The client is generated from the same declaration as the handler. If the service changes, both sides fail to compile until they agree.

## One service, several transports

A service is bound to a transport where it is served. The declaration and handler don't change.

| Transport | How calls travel | Interoperates with |
| --- | --- | --- |
| HTTP/1.1, Connect protocol | `POST /GroundOps/list_passes` with `Proto` or `Json` bodies | Connect clients for Go, TypeScript, Swift and Kotlin; `curl` with JSON |
| MQTT 5 | Requests on a topic, replies on the requester's response topic, matched by correlation data | Any MQTT 5 client |
| A `link` | Requests and replies inside CCSDS space packets on a radio or UART | Aether at both ends |
| gRPC over HTTP/2 | Standard gRPC framing | Every gRPC client and server; planned with HTTP/2 |

```aether
// on a ground server (native profile)
async task ops_server priority background
    state server: http.Server<conns = 8, request = 16 KiB, response = 64 KiB> = http.Server.new()
    state ops: Ops = Ops.new()
{
    server.listen(port: 8443).await.or_raise(LinkFault.Bind)
    rpc.serve(&var server, GroundOps.bind(&var ops), transport: .Connect).await.or_raise(LinkFault.Serve)
}

// on the spacecraft (realtime profile): the same kind of declaration, served over the uplink
async task onboard_ops priority background
    owns link = tc_link.obc
    state handler: OnboardOps = OnboardOps.new()
{
    rpc.serve_link(&var link, SpacecraftOps.bind(&var handler)).await
}
```

Over a radio link the deadlines matter even more: `@deadline` on a spacecraft service should cover the round-trip light time plus processing, and the compiler rejects a deadline shorter than the link's declared latency.

## Services and protocols

[Protocols](../hardware/protocols.md) and services overlap on purpose, and the choice is about shape:

- A **service** is a set of independent calls. Each request stands alone, any number can be in flight, and the declaration can be exported to other languages. Most request/response APIs are services.
- A **protocol** is a conversation with an order: a handshake, then uploads, then a commit. Its `flow` says which message may come next, and the compiler checks that each side follows it. Use one when the order is the point.

A protocol's messages can be schemas, so a protocol gets the same versioning rules as a service.

## Compatibility and export

Services are included in `schema.lock`. Removing an `rpc`, changing its request or response type, or changing unary to streaming is a breaking change reported by `aether schema check`. Adding an `rpc` is compatible.

`aether schema export --format proto` writes `service` blocks into the `.proto` files, so existing gRPC and Connect tooling can generate clients for Python notebooks, Go services and TypeScript web apps. `--format openapi` describes the Connect HTTP endpoints for tools that expect OpenAPI.

:::planned Later
gRPC over HTTP/2 and gRPC reflection arrive with HTTP/2 support. Service definitions imported from `.proto` files work from the first release of services, using the Connect transport.
:::
