# Coming from other languages

Aether borrows deliberately from several languages. If you know one of them, this page maps what you know onto Aether.

:::planned Some rows are planned
The tables map to the whole design. Not in the 0.0.1 compiler:

- **Language:** returned borrows (`from`), `shared`, `supervise`, `select`, `join`, contracts, `const fn`, `unsafe`, `extern "C"`, `@export` for C, user-written `Drop`, `comptime` beyond constants and `comptime assert`.
- **Hardware:** register access through `device`.
- **Libraries:** `Arc`, `Atomic`, `Simd`, arenas, HTTP, MQTT, JSON, tagged literals, `#html` and `#route`.
- **Tools:** `aether test`, `aether add`, `aether dev` and `aether report unsafe`.
- **Schemas, services and app slots,** so all of the Protocol Buffers section.

`SPEC.md` has what is built.
:::

## From Rust

Aether's ownership and borrowing will feel familiar. The main differences:

| Rust | Aether | Notes |
| --- | --- | --- |
| `let mut x` | `var x` | |
| `&mut T` | `&var T` | |
| `Vec<T>` (heap) | `Vec<T, N>` (fixed capacity), or `List<T, in heap>` | No implicit global heap. Native and browser programs can declare heaps, each with a limit; boards can't |
| `Box<T>` | `Owned<T>` from a named pool, or `Box<T, in heap>` | Allocation is an effect |
| Lifetime parameters `'a` | `from param` on return types | Structs can't hold borrows |
| `panic!`, `unwrap()` | `raise` a declared fault | No unwinding. Overflow, a bad index or a missed deadline raises a fault too, and one in a task without `on fault` [stops the program](../correctness/limits.md#checked-while-the-program-runs) |
| `async` + an executor crate | Built-in executor, `async task` | |
| RTIC tasks and resources | `system`, `task`, `shared` | In the language, with schedule analysis |
| `svd2rust` register crates | `device` declarations | Access modes checked by the compiler |
| `uom` crate | Built-in quantities and literals | |
| `dyn Trait` | `&dyn Trait`, or `Box<dyn Trait, in heap>` for collections; on boards, `Slot<dyn Trait, N>` or an enum | No hidden dynamic dispatch |
| `Path::to::Item` | `path.to.Item` | |
| `#[attr]` | `@attr` | |

What Aether adds that Rust doesn't have: effects in signatures, memory budgets, timing analysis, range types and contracts, typed protocols, and compiler reports.

## From C

| C | Aether |
| --- | --- |
| `malloc` / `free` | Pools and `Owned<T>`, returned automatically on drop |
| `#define` constants and macros | `const`, `const fn`, `comptime` |
| `volatile uint32_t *` register macros | `device` and `reg` declarations |
| Header files | Modules; `pub` marks exports |
| `int` of uncertain width | `Int32`, `UInt16`, … (`Int` is always 32-bit) |
| Error codes and `errno` | `Result<T, E>` and `?` |
| Comments saying "must hold the lock" | `shared` values; access only inside `with` |
| Comments saying "units: mV" | `Volt`, `mV` literals |
| MISRA rules enforced by a separate checker | Unchecked operations only inside `unsafe` blocks, each with a `@safety` note; a project policy can forbid them |

Aether can call C through `extern "C"` declarations, which must declare their effects and a stack bound so the analyses stay sound. C can call Aether functions marked `@export`.

## From C++

Game-engine and database programmers will find most C++ ideas have a direct counterpart.

| C++ | Aether |
| --- | --- |
| RAII, destructors | Ownership and `Drop` |
| `std::unique_ptr<T>` | `Box<T, in heap>` |
| `std::shared_ptr<T>` | `Arc<T, in heap>` |
| `std::vector`, `std::unordered_map` | `List<T, in heap>`, `HashMap<K, V, in heap>` |
| Custom allocators, PMR | Allocators are values and collections name them; [arenas and frame arenas](../performance/allocators.md) are built in |
| Virtual functions | `dyn Trait` |
| Templates, `constexpr` | Generics and `comptime` |
| Exceptions | `Result`, `?` and faults |
| `std::thread`, `std::atomic` | Scoped threads, `Atomic<T>` with the same memory orderings |
| Intrinsics, `alignas` | `Simd<T, N>`, `@multiversion`, `@align(64)` |
| Data races: undefined behaviour | Data races: compile error |
| Any code may be unsafe | Only `unsafe` blocks, listed by `aether report unsafe` |

## From Ada and SPARK

Ada programmers will recognise range types, contracts and the analysable tasking model.

| Ada / SPARK | Aether |
| --- | --- |
| `type Pct is range 0 .. 100` | `type Pct = Int range 0..=100` |
| `Pre =>`, `Post =>` | `requires`, `ensures` |
| `Type_Invariant` | `invariant` |
| Ravenscar tasks | `task ... every ...` |
| Protected objects with ceiling priority | `shared` values with computed ceilings |
| GNATprove | Built-in range analysis; SMT proof is planned |
| Packages | Modules |

What Aether adds for Ada users: ownership-based memory safety without a restricted pointer subset, async tasks for networking, built-in units, and typed protocols.

## From Go

| Go | Aether |
| --- | --- |
| Goroutines | `task` (real-time) and `async task` (I/O) |
| `chan T` (optionally buffered) | `Channel<T, capacity = N, overflow = ...>`, always bounded |
| `select` | `select` in async code |
| Garbage collector | None; ownership and pools |
| `panic` / `recover` | Faults and supervision |
| `go build`, `go test`, `gofmt` | `aether build`, `aether test`, `aether fmt` |

Go's influence on Aether is mostly in tooling and approachability: one command, one formatting style, and channels as the default way for tasks to talk.

## From JavaScript and TypeScript

Aether's networking and web APIs are deliberately shaped like the ones JavaScript developers use every day. What changes is that memory is bounded, failures are values, and everything is compiled ahead of time.

| JavaScript / TypeScript | Aether | Notes |
| --- | --- | --- |
| `await fetch(url)` | `api.get(url"...").await?` | `api` is a client with fixed buffers ([HTTP](../networking/http.md)) |
| `await res.json()` | `res.json().await?` | Decodes into a typed value with capacities |
| `` `…${id}…` `` template strings | `url"…{id}…"` and other [tagged literals](../extending/operators-literals-derives.md#tagged-literals) | Checked and sized at compile time |
| `JSON.parse` / `JSON.stringify` | `@derive(Json)` | |
| `try` / `catch` | `Result` and `?` | No exceptions |
| `null`, `undefined` | `Option<T>` | |
| `Promise.race` | `select` | |
| `Promise.all` | `join(a, b).await` | |
| `setTimeout`, `setInterval` | `sleep(…).await` in a loop | Durations have units: `sleep(500 ms)` |
| `addEventListener` callbacks | `element.next_event(.Click).await` inside a task | No callbacks to keep alive |
| JSX | `#html { … }` | Checked and escaped at compile time ([WebAssembly](../networking/webassembly.md)) |
| Express routes | `#route req { GET "/x" => … }` | Typed path parameters |
| MQTT.js `client.subscribe("a/+/b")` | `mq.subscribe(TOPIC.filter(), …)` | [Typed topics](../networking/pubsub.md#typed-mqtt-topics) |
| `npm install` | `aether add` | |
| Bundler tree-shaking | Whole-program compilation | [Unused code never reaches the image](../networking/overview.md#pay-only-for-what-you-use) |
| TypeScript types | Aether types, checked at compile time | And `.d.ts` files are generated for exported functions |

The biggest adjustment is ownership: a value has one owner, and passing it to a function moves it unless you lend it with `&`. [Ownership and moves](../memory/ownership.md) explains why, and the compiler's messages explain each case as you meet it.

## From Toit

Toit and Aether both aim to make microcontroller development feel modern. They make opposite choices about how.

| Toit | Aether | Notes |
| --- | --- | --- |
| Bytecode on a VM, garbage collected | Native code compiled ahead of time, no garbage collector | Aether aims at timing that can be analysed and small WebAssembly downloads; a missed deadline is [detected, not prevented](../correctness/limits.md#checked-while-the-program-runs) |
| Jaguar live reload over Wi-Fi | `aether dev`: simulator, browser, delta flashing | [Live development](../targets/apps-and-updates.md#live-development) |
| Containers installed independently | App slots with budgets, CPU reservations and declared interfaces | [App slots](../targets/apps-and-updates.md#app-slots) |
| ESP32 family | The RP2040 (Cortex-M0+) today, plus the browser, Linux and Windows | More chips are planned |
| Classes and objects | Structs, enums, traits | No inheritance |
| Exceptions | `Result`, `?` and faults with supervision | |
| Services between containers | Services and topics declared in the slot | Checked at build time |

If you liked how quickly Toit let you iterate, start every Aether project in `aether sim` and keep hardware for the last step.

## From Protocol Buffers and gRPC

| Protobuf / gRPC | Aether |
| --- | --- |
| `message Hk { int32 temp = 2; }` | `schema Hk { temp: Celsius per 0.01 degC @ 2 }` |
| `repeated`, `string` | `Vec<T, N>`, `String<N>`: always bounded |
| `oneof` | `schema enum` with data |
| `reserved 6;` | `reserved @ 6` |
| `buf breaking` | `aether schema check` against `schema.lock`, including unit and scale changes |
| `service` / `rpc` | [`service` / `rpc`](../contracts/services.md), over HTTP (Connect), MQTT 5 or a radio link |
| `protoc` code generation | Not needed in Aether; `aether schema export --format proto` for other languages |
| `.proto` files from other teams | Imported through `[interfaces]` with capacities supplied |

## From Erlang

Supervision trees, "let it crash" and message passing come from Erlang. Aether's version is static: the supervisors, restart limits and the set of faults are all known at compile time, there is no runtime process registry, and a restart re-runs static initialisers instead of spawning a process.
