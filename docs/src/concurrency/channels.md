# Channels

Tasks communicate by sending messages through channels. Every channel has a message type, a fixed capacity and an overflow policy, all part of its type.

:::planned Partly available
`senders = many`, `W0605` with `@expect`, protocols and topics aren't built. Waiting for space on a `block` channel isn't either: the compiler rejects `send` on one in every kind of task, so use `try_send`. The rest works as described.
:::

```aether
channel readings: Channel<Reading, capacity = 16, overflow = drop_oldest>
channel frames: Channel<Owned<TelemetryFrame>, capacity = 8, overflow = reject>
channel commands: Channel<Command, capacity = 4, overflow = block>
```

A channel has two endpoints: `readings.tx` for sending and `readings.rx` for receiving.

## Overflow policies

| Policy | When the channel is full, `send`... | Allowed in real-time tasks |
| --- | --- | --- |
| `drop_oldest` | Discards the oldest message and enqueues the new one | Yes |
| `reject` | Returns `Err(Full(msg))`, handing the message back | Yes |
| `block` | Waits until there is space | No (`block` effect) |

Choosing the policy is a design decision about what matters when the system is overloaded. Fresh sensor readings matter more than stale ones, so `drop_oldest`. Telemetry frames should not vanish silently, so `reject`, and the sender decides. Commands from an async task can wait, so `block`.

## Sending and receiving

```aether
readings.tx.send(r)                       // drop_oldest: never fails

match frames.tx.send(f) {
    Ok(()) => {}
    Err(Full(f)) => stats.frames_dropped += 1   // f is dropped here, returning its pool slot
}

if let Some(r) = readings.rx.try_recv() { ... }     // non-blocking
for r in readings.rx.drain() { ... }                // everything queued, at most 16 iterations
let cmd = commands.rx.recv().await                  // async tasks only
```

Messages move through channels. Sending an `Owned<T>` from a pool transfers the slot, not the bytes, so large frames cost one pointer to pass.

## One owner per endpoint

By default a channel is single-producer, single-consumer: one task may use `tx` and one task may use `rx`. The compiler enforces it:

```diag
error[E0601]: channel endpoint `readings.tx` is used by two tasks
  --> src/main.ae:31:9
   |
16 |         readings.tx.send(r)
   |         ----------- used by task `sample`
...
31 |         readings.tx.send(fake)
   |         ^^^^^^^^^^^ also used by task `self_test`
   |
help: declare the channel with `senders = many` to allow several producers
```

Many-producer channels are declared explicitly, and the compiler accounts for the extra synchronisation in the schedule analysis:

```aether
channel events: Channel<Event, capacity = 32, overflow = drop_oldest, senders = many>
```

## Messages are typed

Sending the wrong type is a type error, even when the representations happen to match:

```aether fails
task sample every 100 ms deadline 20 ms priority 3 {
    let b: BatteryReading = battery.read()
    temps.tx.send(b)
}
```

```diag
error[E0602]: message type does not match channel `temps`
  --> src/main.ae:3:19
   |
 3 |     temps.tx.send(b)
   |                   ^ expected `TempReading`, found `BatteryReading`
   |
note: `temps` is declared as Channel<TempReading, capacity = 8> at src/main.ae:9
```

For links that carry a conversation rather than a stream, with requests, replies and an order, use a [protocol](../hardware/protocols.md) instead of a plain channel. When several tasks need the same stream of values, use a [topic](../networking/pubsub.md#topics-inside-a-system), which gives each subscriber its own queue.

## Capacity checks

The compiler knows each channel's producer rate (from task periods) and consumer rate, so it can warn when a channel will fill up under normal operation:

```diag
warning[W0605]: channel `frames` can overflow in steady state
  --> src/main.ae:7:5
   |
 7 |     channel frames: Channel<Owned<TelemetryFrame>, capacity = 8, overflow = reject>
   |     ^^^^^^^ produced every 1 s by build_telemetry; consumed by `downlink` (async, no guaranteed rate)
   |
note: async consumers have no guaranteed rate; overflow behaviour depends on link throughput
help: this is expected for async consumers; silence with `@expect(overflow)` once you've chosen the policy
```
