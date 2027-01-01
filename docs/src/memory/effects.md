# Effects

An **effect** is something a function does besides compute its result. Aether tracks effects in function signatures so that you, a reviewer and the compiler can see at a glance what a function may do.

:::planned Partly built
Today's compiler tracks `hw`, `block`, `alloc` and `raise`. `await` can be written on an `async fn`, but isn't required. `io` is accepted only on `extern "js"` functions, and `net`, `irq` and effect polymorphism aren't built, so file and socket calls don't show up as `io` or `net`. Taking a pool slot isn't tracked as `alloc` either, and logging and reading the clock have no effect. Interrupt handlers, `const fn`, operator traits, contracts and the `bare-metal` profile, listed below as contexts, aren't built (`SPEC.md` 8.1 and 8.2).
:::

| Effect | Meaning |
| --- | --- |
| `alloc(p)` | Takes slots from pool or arena `p` |
| `hw` | Reads or writes hardware registers |
| `io` | Performs I/O through a driver, a file or the browser |
| `net` | Opens connections or sends and receives over a network; see [Networking](../networking/overview.md#the-net-effect) |
| `block` | May wait for another task or for a resource |
| `await` | Suspends; only in `async` code |
| `raise(F)` | May raise faults of type `F` |
| `irq` | Enables, disables or configures interrupts |

A public function with no `uses` clause is **pure** as far as the compiler tracks effects: it computes a result from its arguments and nothing else. (A private function may leave the clause out, and the compiler infers it.) Most functions in a well-structured program are pure, which makes them easy to test and safe to call anywhere.

```aether
fn crc16(bytes: &[UInt8]) -> UInt16 { ... }                     // pure

fn read_temp(adc: &var Adc) -> Celsius uses hw { ... }

fn send(frame: Owned<Frame>, link: &var Uart) -> Result<(), LinkError>
    uses io, block { ... }

async fn publish(mq: &var mqtt.Client, hk: &Housekeeping) -> Result<(), mqtt.Error>
    uses net, await { ... }
```

## Effects propagate

A function's effects include the effects of everything it calls. For private functions and task bodies the compiler infers them. For `pub` functions and trait methods, you write them, and the compiler checks your declaration against what it inferred.

## Effects are checked against context

The point of tracking effects is that some contexts forbid some effects:

| Context | Forbidden effects |
| --- | --- |
| Real-time task | `block` (unless bounded), `await` |
| Interrupt handler | `block`, `await`, `alloc` |
| `const fn` | Everything; compile-time code is pure |
| `bare-metal` profile | `await` outside the async executor |
| `wasm-browser` profile | `hw` and `block`; the page's main thread must never wait ([E0403](../networking/webassembly.md#why-block-is-forbidden-in-the-browser)) |
| Tasks with a written `deadline` (and audio callbacks, planned) | `alloc` from a heap, which has no time bound ([E0405](../performance/allocators.md#allocation-in-real-time-code)) |
| Operator implementations | Everything; `a + b` is always pure ([Operators](../extending/operators-literals-derives.md#operator-traits)) |
| Contract expressions | Everything; contracts must be pure |

```aether fails
task sample every 100 ms deadline 20 ms priority 3
    owns uart = board.uart1
{
    let r = read_all()
    send(r, &var uart)     // send() uses block
}
```

```diag
error[E0402]: real-time task `sample` calls a function that may block
  --> src/main.ae:5:5
   |
 5 |     send(r, &var uart)
   |     ^^^^^^^^^^^^^^^^^^ `send` uses `block`
   |
note: blocking inside a real-time task can make it miss its deadline (20 ms)
help: hand the frame to an async task through a channel, or use `try_send`
      which returns immediately
```

## Bounded blocking

Sometimes a real-time task must wait briefly, for example for a peripheral to finish a conversion. A bounded wait is allowed because its worst case is known:

```aether
let sample = adc.read(0)      // on the SimSat board: uses hw, block(50 us)
```

`block(50 us)` is a bounded effect. The compiler adds the bound to the task's worst-case response time in the [schedule analysis](../concurrency/real-time-tasks.md).

## Effect polymorphism

*Planned: `uses X` isn't in today's compiler.* Generic functions will be generic over effects, so that a higher-order function has exactly the effects of the closure it is given:

```aether
fn retry<T, E, uses X>(times: UInt8, f: fn() -> Result<T, E> uses X) -> Result<T, E> uses X {
    var last = f()
    for _ in 1..times {
        if last.is_ok() { break }
        last = f()
    }
    last
}
```

:::design Where this comes from
Effect systems come from research languages such as Koka and Eff, and Rust's `async`/`const` function qualifiers are a restricted form of the same idea. Aether keeps the effect set small and fixed and uses it for one purpose: checking that code does only what its context allows.
:::
