# Diagnostics index

Every compiler error has a code. Run `aether explain <code>` for a longer explanation with examples. Codes are grouped by the analysis that produces them.

| Range | Analysis |
| --- | --- |
| `E01xx` | Syntax, modules and profiles |
| `E02xx` | Types and units |
| `E03xx` | Ownership and borrowing |
| `E04xx` | Effects |
| `E05xx` | Resources and budgets |
| `E06xx` | Concurrency and scheduling |
| `E07xx` | Hardware |
| `E08xx` | Contracts and range types |
| `E09xx` | Faults and supervision |
| `E10xx` | Protocols and wire formats |
| `E11xx` | Networking and publish/subscribe |
| `E12xx` | WebAssembly and JavaScript interop |
| `E13xx` | Tagged literals and macros |
| `E14xx` | Schemas, services, configuration and interface formats |
| `E15xx` | Threads, unsafe code and storage I/O |
| `Wxxxx` | Warnings, using the same ranges |

## Errors

| Code | Message | Explained in |
| --- | --- | --- |
| `E0110` | Module is not available in the active profile | [Targets and profiles](../targets/profiles.md) |
| `E0203` | Incompatible units in arithmetic | [Physical units](../correctness/units.md) |
| `E0207` | `match` does not cover every value | [Pattern matching](../basics/pattern-matching.md) |
| `E0301` | Use of a moved value | [Ownership and moves](../memory/ownership.md) |
| `E0302` | Conflicting borrows | [Borrowing](../memory/borrowing.md) |
| `E0303` | Returned borrow is not derived from the parameters named in `from` | [Borrowing](../memory/borrowing.md) |
| `E0401` | Public function performs effects not declared in its signature | [Modules and visibility](../basics/modules.md) |
| `E0402` | Real-time task calls a function that may block | [Effects](../memory/effects.md) |
| `E0403` | Effect is not allowed in the active profile | [WebAssembly and the browser](../networking/webassembly.md) |
| `E0405` | Real-time code allocates from an allocator without a time bound | [Allocators and growable data](../performance/allocators.md#allocation-in-real-time-code) |
| `E0404` | Replacement runtime service exceeds the trait's effect bound | [Layers and runtimes](../extending/runtimes.md) |
| `E0501` | Stack budget may be exceeded | [Memory budgets](../memory/budgets.md) |
| `E0502` | Pool memory exceeds the budget | [Memory budgets](../memory/budgets.md) |
| `E0503` | Unbounded recursion | [Functions](../basics/functions.md) |
| `E0504` | Unbounded loop in time-critical code | [Control flow](../basics/control-flow.md) |
| `E0507` | Download size exceeds the budget | [A ground-station dashboard](../example/ground-dashboard.md) |
| `E0601` | Channel endpoint used by more than one task | [Channels](../concurrency/channels.md) |
| `E0602` | Message type does not match the channel | [Channels](../concurrency/channels.md) |
| `E0603` | Task can miss its deadline | [Real-time tasks](../concurrency/real-time-tasks.md) |
| `E0606` | Critical section may block | [Shared state](../concurrency/shared-state.md) |
| `E0701` | Access not permitted by the register declaration | [Devices and registers](../hardware/devices-and-registers.md) |
| `E0702` | Peripheral is already owned | [Boards](../hardware/boards.md) |
| `E0801` | Index or contract could not be established | [Range types and contracts](../correctness/contracts.md) |
| `E0802` | Value is not provably within a range type for `as` | [Range types and contracts](../correctness/contracts.md) |
| `E0901` | Fault has no handler | [Faults, supervision and modes](../concurrency/faults-and-supervision.md) |
| `E1001` | Message violates the protocol's flow | [Protocols](../hardware/protocols.md) |
| `E1002` | Packet does not fit the frame format | [Packets and wire formats](../hardware/packets.md) |
| `E1101` | Invalid MQTT topic or topic filter | [Publish/subscribe and MQTT](../networking/pubsub.md) |
| `E1102` | `https` or `mqtts` URL used with a client declared without TLS | [HTTP and WebSockets](../networking/http.md#tls) |
| `E1103` | HTTP route can never match | [HTTP and WebSockets](../networking/http.md#serving-http) |
| `E1104` | Publishing to a topic filter | [A ground-station dashboard](../example/ground-dashboard.md) |
| `E1105` | Network has fewer sockets than its tasks need | [Networking overview](../networking/overview.md#declaring-a-network) |
| `E1106` | Subscription to a topic nothing publishes | [Publish/subscribe and MQTT](../networking/pubsub.md) |
| `E1201` | Type cannot cross the JavaScript boundary | [WebAssembly and the browser](../networking/webassembly.md#calling-javascript) |
| `E1301` | Tagged literal rejected at compile time | [Operators, literals and derives](../extending/operators-literals-derives.md#tagged-literals) |
| `E1302` | Macro reported an error in its input | [Macros](../extending/macros.md) |
| `E1401` | Schema field number reused or reserved | [Schemas](../contracts/schemas.md#evolving-a-schema-safely) |
| `E1402` | Schema field removed without reserving its number | [Schemas](../contracts/schemas.md#evolving-a-schema-safely) |
| `E1403` | Schema field type changed incompatibly | [Schemas](../contracts/schemas.md#evolving-a-schema-safely) |
| `E1404` | Schema field unit or scale changed | [Schemas](../contracts/schemas.md#evolving-a-schema-safely) |
| `E1405` | Schema field capacity lowered | [Schemas](../contracts/schemas.md#evolving-a-schema-safely) |
| `E1406` | Variant removed from a schema enum | [Schemas](../contracts/schemas.md#evolving-a-schema-safely) |
| `E1410` | Unknown or invalid configuration value | [Configuration and parameter tables](../contracts/parameters.md) |
| `E1420` | Exported interface file is out of date | [Interface formats](../contracts/interchange.md#checking-for-drift) |
| `E1501` | Value that is not `Send` moved to another thread | [Threads and parallelism](../performance/parallelism.md#send-and-share) |
| `E1502` | Value mutated from several threads at once | [Threads and parallelism](../performance/parallelism.md#send-and-share) |
| `E1503` | `unsafe` without a `@safety` note | [Unsafe code, SIMD and layout](../performance/low-level.md#unsafe) |
| `E1504` | `unsafe` not permitted by the project's policy | [Unsafe code, SIMD and layout](../performance/low-level.md#unsafe) |
| `E1505` | Write acknowledged before it is durable | [Storage and high-performance I/O](../performance/io.md#durability-as-a-type) |

## Warnings

| Code | Message |
| --- | --- |
| `W0001` | Result depends on an unverified assumption (an error with `fail_on_assumptions`) |
| `W0605` | Channel can overflow in steady state |
| `W0801` | Contract could not be proven; a runtime check was inserted |
| `W1101` | Network operation awaited without a timeout |
| `W1102` | Topic is published but has no subscribers |
| `W1401` | Schema capacity raised; older readers reject longer values |

## Anatomy of a diagnostic

```diag
error[E0702]: peripheral `board.spi1` is already owned
  --> src/main.ae:40:20
   |
22 |         owns bus = board.spi1
   |                    ---------- first taken by task `read_imu`
...
40 |         owns bus = board.spi1
   |                    ^^^^^^^^^^ taken again by task `write_flash`
   |
help: give the bus to one task and send it requests through a channel
```

- The **headline** states the problem in one sentence, with a code.
- The **primary label** (`^^^`) marks where the fix most likely goes.
- **Secondary labels** (`---`) show the other half of the conflict.
- **Notes** give facts the compiler used: a budget, a declaration, a computed path.
- **Help** suggests a concrete change when there is a good one.

Aether's diagnostics follow the style Rust and Elm made popular. For resource errors they add one thing: the computation behind the verdict, such as the call path for a stack overrun or the terms of a response time, so you can see *why* and not just *that*.
