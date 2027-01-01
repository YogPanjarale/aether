# Diagnostics index

Every error `aether check` finds in a program has a code. Run `aether explain <code>` for a longer explanation. Codes are grouped by the analysis that produces them.

Rows marked *Planned* belong to parts of the language that aren't built yet. Today's compiler never reports those codes, and `aether explain` doesn't know them. Using such a feature today usually gives `E0190`, or an ordinary syntax or name error.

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
| `E0102` | Invalid literal: too large, a bad escape, an unknown unit, or a discriminant, APID or task duration out of range | [Bindings and types](../basics/bindings-and-types.md) |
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
| `E0213` | `spawn` on a task group given something other than one call of an async function, or one whose function returns a value or takes a reference | [Threads and parallelism](../performance/parallelism.md#dynamic-tasks) |
| `E0301` | Use of a moved value | [Ownership and moves](../memory/ownership.md) |
| `E0302` | Conflicting borrows | [Borrowing](../memory/borrowing.md) |
| `E0303` | *Planned.* Returned borrow is not derived from the parameters named in `from` | [Borrowing](../memory/borrowing.md) |
| `E0304` | Derive on a type with a field that doesn't support it | [Structs and enums](../basics/structs-and-enums.md) |
| `E0305` | Cannot assign or mutably borrow through an immutable binding | [Borrowing](../memory/borrowing.md) |
| `E0306` | Cannot move out of a borrow, a box, an array element, or a task's `owns` or `state` | [Ownership and moves](../memory/ownership.md) |
| `E0401` | Public function performs effects not declared in its signature | [Modules and visibility](../basics/modules.md) |
| `E0402` | Real-time task calls a function that may block without a bound | [Effects](../memory/effects.md) |
| `E0403` | Effect, or a `heap`, is not allowed in the active profile | [WebAssembly and the browser](../networking/webassembly.md) |
| `E0404` | *Planned.* Replacement runtime service exceeds the trait's effect bound | [Layers and runtimes](../extending/runtimes.md) |
| `E0405` | Native task with a written `deadline` allocates from a heap, which has no time bound | [Allocators and growable data](../performance/allocators.md#allocation-in-real-time-code) |
| `E0406` | Real-time clause (`priority`, `deadline`, `@wcet`) in a web page or on an async task | [WebAssembly and the browser](../networking/webassembly.md) |
| `E0407` | A misused executor, or a misused channel or reply slots between cores | [Threads and parallelism](../performance/parallelism.md#async-on-many-cores) |
| `E0501` | Stack budget may be exceeded | [Memory budgets](../memory/budgets.md) |
| `E0502` | Pool memory exceeds the budget | [Memory budgets](../memory/budgets.md) |
| `E0503` | Recursion: a function calls itself, directly or through others | [Functions](../basics/functions.md) |
| `E0504` | Loop without a bound in a real-time task, or one that never waits in an async task or web page | [Control flow](../basics/control-flow.md) |
| `E0505` | Static memory exceeds the budget | [Memory budgets](../memory/budgets.md) |
| `E0506` | Value too big for its `Slot` | [Traits and generics](../basics/traits-and-generics.md#no-trait-objects-by-default) |
| `E0507` | Download size exceeds the budget | [A ground-station dashboard](../example/ground-dashboard.md) |
| `E0601` | Channel endpoint used by more than one task | [Channels](../concurrency/channels.md) |
| `E0602` | Message type does not match the channel | [Channels](../concurrency/channels.md) |
| `E0603` | Task can miss its deadline | [Real-time tasks](../concurrency/real-time-tasks.md) |
| `E0604` | `rx.take()` outside a task released by that channel | [Channels](../concurrency/channels.md) |
| `E0605` | Deadline longer than the period | [Real-time tasks](../concurrency/real-time-tasks.md) |
| `E0606` | *Planned.* Critical section may block | [Shared state](../concurrency/shared-state.md) |
| `E0701` | *Planned.* Access not permitted by the register declaration | [Devices and registers](../hardware/devices-and-registers.md) |
| `E0702` | Peripheral is already owned | [Boards](../hardware/boards.md) |
| `E0703` | Malformed device declaration | [Devices and registers](../hardware/devices-and-registers.md) |
| `E0704` | A system's `board` is missing, given twice, or not its first item | [Boards](../hardware/boards.md) |
| `E0801` | Constant index past the end of an array constant. Other indexes are checked at run time and raise `ContractFault`; proving indexes and contracts is planned | [Range types and contracts](../correctness/contracts.md) |
| `E0802` | Value might be outside a range type | [Range types and contracts](../correctness/contracts.md) |
| `E0901` | Fault has no handler | [Faults, supervision and modes](../concurrency/faults-and-supervision.md) |
| `E1001` | *Planned.* Message violates the protocol's flow | [Protocols](../hardware/protocols.md) |
| `E1002` | *Planned.* Packet does not fit the frame format | [Packets and wire formats](../hardware/packets.md) |
| `E1101` | *Planned.* Invalid MQTT topic or topic filter | [Publish/subscribe and MQTT](../networking/pubsub.md) |
| `E1102` | *Planned.* `https` or `mqtts` URL used with a client declared without TLS | [HTTP and WebSockets](../networking/http.md#tls) |
| `E1103` | *Planned.* HTTP route can never match | [HTTP and WebSockets](../networking/http.md#serving-http) |
| `E1104` | *Planned.* Publishing to a topic filter | [A ground-station dashboard](../example/ground-dashboard.md) |
| `E1105` | *Planned.* Network has fewer sockets than its tasks need | [Networking overview](../networking/overview.md#declaring-a-network) |
| `E1106` | *Planned.* Subscription to a topic nothing publishes | [Publish/subscribe and MQTT](../networking/pubsub.md) |
| `E1201` | Type cannot cross the JavaScript boundary | [WebAssembly and the browser](../networking/webassembly.md#calling-javascript) |
| `E1202` | JavaScript functions in a program that isn't for a web page | [WebAssembly and the browser](../networking/webassembly.md#calling-javascript) |
| `E1203` | `net.tcp`, `net.ws_server`, `io.fs`, `par`, `thread.scope`, `spawn` or an executor in a program that isn't native | [Targets and profiles](../targets/profiles.md#native) |
| `E1301` | *Planned.* Tagged literal rejected at compile time | [Operators, literals and derives](../extending/operators-literals-derives.md#tagged-literals) |
| `E1302` | *Planned.* Macro reported an error in its input | [Macros](../extending/macros.md) |
| `E1401` | *Planned.* Schema field number reused or reserved | [Schemas](../contracts/schemas.md#evolving-a-schema-safely) |
| `E1402` | *Planned.* Schema field removed without reserving its number | [Schemas](../contracts/schemas.md#evolving-a-schema-safely) |
| `E1403` | *Planned.* Schema field type changed incompatibly | [Schemas](../contracts/schemas.md#evolving-a-schema-safely) |
| `E1404` | *Planned.* Schema field unit or scale changed | [Schemas](../contracts/schemas.md#evolving-a-schema-safely) |
| `E1405` | *Planned.* Schema field capacity lowered | [Schemas](../contracts/schemas.md#evolving-a-schema-safely) |
| `E1406` | *Planned.* Variant removed from a schema enum | [Schemas](../contracts/schemas.md#evolving-a-schema-safely) |
| `E1410` | *Planned.* Unknown or invalid configuration value | [Configuration and parameter tables](../contracts/parameters.md) |
| `E1420` | *Planned.* Exported interface file is out of date | [Interface formats](../contracts/interchange.md#checking-for-drift) |
| `E1501` | Value used by several threads that isn't `Share`, or moved into a `par` body or spawned thread | [Threads and parallelism](../performance/parallelism.md#send-and-share) |
| `E1502` | Value mutated from several threads at once | [Threads and parallelism](../performance/parallelism.md#send-and-share) |
| `E1503` | *Planned.* `unsafe` without a `@safety` note | [Unsafe code, SIMD and layout](../performance/low-level.md#unsafe) |
| `E1504` | *Planned.* `unsafe` not permitted by the project's policy | [Unsafe code, SIMD and layout](../performance/low-level.md#unsafe) |
| `E1505` | Write acknowledged before it is durable | [Storage and high-performance I/O](../performance/io.md#durability-as-a-type) |
| `E1506` | `return`, `break`, `continue` or `?` leaving a `par` body, or a `let` at the top of `par { }` | [Threads and parallelism](../performance/parallelism.md#parallel-iteration) |
| `E1507` | `par` body or spawned thread that waits, blocks, allocates or uses hardware | [Threads and parallelism](../performance/parallelism.md#parallel-iteration) |

## Warnings

`W0606` is built. The others are planned, and today's compiler never reports them.

| Code | Message |
| --- | --- |
| `W0001` | *Planned.* Result depends on an unverified assumption (an error with `fail_on_assumptions`) |
| `W0605` | *Planned.* Channel can overflow in steady state |
| `W0606` | Schedule only partly checked: some of the system's tasks have `@wcet` and some don't |
| `W0801` | *Planned.* Contract could not be proven; a runtime check was inserted |
| `W1101` | *Planned.* Network operation awaited without a timeout |
| `W1102` | *Planned.* Topic is published but has no subscribers |
| `W1401` | *Planned.* Schema capacity raised; older readers reject longer values |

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
