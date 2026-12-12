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
| `E0101` | Syntax error: an unexpected or missing token | [Bindings and types](../basics/bindings-and-types.md) |
| `E0102` | Invalid literal: too large, a bad escape or an unknown unit | [Bindings and types](../basics/bindings-and-types.md) |
| `E0103` | Unterminated string or character literal | [Bindings and types](../basics/bindings-and-types.md) |
| `E0110` | Module is not available in the active profile | [Targets and profiles](../targets/profiles.md) |
| `E0111` | Unresolved name | [Modules and visibility](../basics/modules.md) |
| `E0112` | Unresolved import or module | [Modules and visibility](../basics/modules.md) |
| `E0113` | Duplicate definition | [Modules and visibility](../basics/modules.md) |
| `E0114` | Item, field or function is private | [Modules and visibility](../basics/modules.md) |
| `E0115` | Attribute not allowed here, given twice, or required and missing | [Structs and enums](../basics/structs-and-enums.md) |
| `E0116` | Type alias or constant refers to itself | [Compile-time evaluation](../correctness/comptime.md) |
| `E0130` | `comptime assert` failed | [Compile-time evaluation](../correctness/comptime.md) |
| `E0131` | Not a constant expression | [Compile-time evaluation](../correctness/comptime.md) |
| `E0190` | Not supported yet by this version of the compiler; the message names the milestone that adds it | [Roadmap](roadmap.md) |
| `E0201` | Mismatched types | [Bindings and types](../basics/bindings-and-types.md) |
| `E0202` | Wrong arguments or struct fields: a wrong count, an unknown, duplicate or missing name | [Functions](../basics/functions.md) |
| `E0203` | Incompatible units in arithmetic | [Physical units](../correctness/units.md) |
| `E0204` | No such field, variant, method or associated function | [Structs and enums](../basics/structs-and-enums.md) |
| `E0205` | Invalid `as` conversion | [Bindings and types](../basics/bindings-and-types.md) |
| `E0206` | Unused value, such as a `Result` that is never checked | [Errors](../basics/errors.md) |
| `E0207` | `match` does not cover every value | [Pattern matching](../basics/pattern-matching.md) |
| `E0208` | `.await` outside an async function or task | [Async tasks](../concurrency/async-tasks.md) |
| `E0209` | Something awaited that can't be, or an async call not awaited | [Async tasks](../concurrency/async-tasks.md) |
| `E0210` | An async function awaits itself | [Async tasks](../concurrency/async-tasks.md) |
| `E0211` | An `impl` that doesn't match its trait: a missing or extra method, a different signature, or more effects | [Traits and generics](../basics/traits-and-generics.md) |
| `E0212` | A type argument that doesn't implement a trait its parameter is bounded by | [Traits and generics](../basics/traits-and-generics.md) |
| `E0301` | Use of a moved value | [Ownership and moves](../memory/ownership.md) |
| `E0302` | Conflicting borrows | [Borrowing](../memory/borrowing.md) |
| `E0303` | Returned borrow is not derived from the parameters named in `from` | [Borrowing](../memory/borrowing.md) |
| `E0304` | Derive on a type with a field that doesn't support it | [Structs and enums](../basics/structs-and-enums.md) |
| `E0305` | Cannot assign or mutably borrow through an immutable binding | [Borrowing](../memory/borrowing.md) |
| `E0306` | Cannot move out of a borrow, an array element, or a task's `owns` or `state` | [Ownership and moves](../memory/ownership.md) |
| `E0401` | Public function performs effects not declared in its signature | [Modules and visibility](../basics/modules.md) |
| `E0402` | Real-time task calls a function that may block | [Effects](../memory/effects.md) |
| `E0403` | Effect is not allowed in the active profile | [WebAssembly and the browser](../networking/webassembly.md) |
| `E0404` | Replacement runtime service exceeds the trait's effect bound | [Layers and runtimes](../extending/runtimes.md) |
| `E0405` | Real-time code allocates from an allocator without a time bound | [Allocators and growable data](../performance/allocators.md#allocation-in-real-time-code) |
| `E0406` | Real-time clause (`priority`, `deadline`, `@wcet`) in a profile without real-time tasks | [WebAssembly and the browser](../networking/webassembly.md) |
| `E0501` | Stack budget may be exceeded | [Memory budgets](../memory/budgets.md) |
| `E0502` | Pool memory exceeds the budget | [Memory budgets](../memory/budgets.md) |
| `E0503` | Unbounded recursion | [Functions](../basics/functions.md) |
| `E0504` | Unbounded loop in time-critical code | [Control flow](../basics/control-flow.md) |
| `E0505` | Static memory exceeds the budget | [Memory budgets](../memory/budgets.md) |
| `E0507` | Download size exceeds the budget | [A ground-station dashboard](../example/ground-dashboard.md) |
| `E0601` | Channel endpoint used by more than one task | [Channels](../concurrency/channels.md) |
| `E0602` | Message type does not match the channel | [Channels](../concurrency/channels.md) |
| `E0603` | Task can miss its deadline | [Real-time tasks](../concurrency/real-time-tasks.md) |
| `E0604` | `rx.take()` outside a task released by that channel | [Channels](../concurrency/channels.md) |
| `E0605` | Deadline longer than the period | [Real-time tasks](../concurrency/real-time-tasks.md) |
| `E0606` | Critical section may block | [Shared state](../concurrency/shared-state.md) |
| `E0701` | Access not permitted by the register declaration | [Devices and registers](../hardware/devices-and-registers.md) |
| `E0702` | Peripheral is already owned | [Boards](../hardware/boards.md) |
| `E0703` | Malformed device declaration | [Devices and registers](../hardware/devices-and-registers.md) |
| `E0704` | A system's `board` is missing, given twice, or not its first item | [Boards](../hardware/boards.md) |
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
| `E1202` | JavaScript functions in a program that isn't for a web page | [WebAssembly and the browser](../networking/webassembly.md#calling-javascript) |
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
| `E1506` | `return`, `break`, `continue` or `?` leaving a `par` body | [Threads and parallelism](../performance/parallelism.md#parallel-iteration) |
| `E1507` | `par` body that waits, blocks, allocates or uses hardware | [Threads and parallelism](../performance/parallelism.md#parallel-iteration) |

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
