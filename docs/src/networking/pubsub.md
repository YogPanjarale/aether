# Publish/subscribe and MQTT

A [channel](../concurrency/channels.md) connects one sender to one receiver. Robots and spacecraft are full of data that many parts of the system want at once: a pose estimate read by the planner, the logger and the ground link, or a battery state read by every subsystem that sheds load. That is publish/subscribe, and Aether supports it at two levels:

- **Topics inside a system**: in-process publish/subscribe between tasks, analysed like channels.
- **MQTT** between machines: a broker-based protocol that fleets of robots, satellites' ground segments and IoT devices already use.

The two share an idea: a topic has a **type**, and the compiler checks every publisher and subscriber against it.

:::planned Not built yet
Neither `topic` declarations nor `net.mqtt` are in the compiler. Today a task that has data for several others sends it on one [channel](../concurrency/channels.md) for each, as `sample` does in `examples/obc`.
:::

## Topics inside a system

```aether
system Rover {
    topic pose: Topic<Pose>

    task localise every 20 ms deadline 5 ms priority 4
        owns imu = board.imu
    {
        pose.publish(estimate(&var imu))
    }

    task plan every 100 ms deadline 40 ms priority 3
        owns poses = pose.subscribe(capacity: 1, overflow: drop_oldest)
    {
        if let Some(p) = poses.latest() { replan(p) }
    }

    task log_pose every 1 s deadline 200 ms priority 1
        owns poses = pose.subscribe(capacity: 64, overflow: drop_oldest)
    {
        for p in poses.drain() { history.push_overwrite(p) }
    }

    async task pose_uplink priority background
        owns poses = pose.subscribe(capacity: 1, overflow: drop_oldest)
    {
        ...   // forwards to MQTT; see "Bridging" below
    }
}
```

Each subscriber gets its own queue, with its own capacity and [overflow policy](../concurrency/channels.md#overflow-policies). The planner only cares about the newest pose, so it keeps one; the logger wants every pose, so it keeps a second's worth.

Because the system declares every subscription, the compiler knows the whole topic graph:

- **Memory** is the sum of the subscriber queues, and appears in the memory report.
- **Publishing cost** is bounded: `publish` copies the value into a fixed number of queues, so its worst case goes into the publishing task's execution time.
- **Real-time rules** follow channels: a real-time task may publish only if no subscriber uses `overflow: block`.
- **Rates** are known from task periods, so the compiler can warn when a subscriber falls behind in steady state (`W0605`, as for channels).

Topic messages must be `Copy`: each subscriber receives its own copy. For large data such as images or point clouds, publish a small handle, for example a slot index into a ring of frames, and let subscribers borrow the frame.

`aether report topics` shows the graph:

```text
topic   type   publishers          subscribers (capacity, policy)
pose    Pose   localise @ 50 Hz    plan (1, drop_oldest), log_pose (64, drop_oldest),
                                   pose_uplink (1, drop_oldest)
```

A topic with no subscribers is a warning (`W1102`, data computed for nobody), and a subscription to a topic nothing publishes is an error (`E1106`).

## Typed MQTT topics

MQTT topics are strings such as `fleet/7/hk`, and the payload is whatever bytes the publisher sent. That flexibility is the source of MQTT's most common bugs: a typo in a topic name silently receives nothing, and a payload format change silently breaks every subscriber.

Aether declares MQTT topics once, with a payload type and a codec, using `topic"..."` [tagged literals](../extending/operators-literals-derives.md#tagged-literals):

```aether src/topics.ae
import net.mqtt.{Topic, Filter}
import codec.{Json, Cbor, Packet}

pub const HK:       Topic<Housekeeping, codec = Packet> = topic"fleet/{sat: UInt16}/hk"
pub const POSE:     Topic<Pose, codec = Cbor>           = topic"fleet/{sat: UInt16}/pose"
pub const PRESENCE: Topic<Presence, codec = Json>       = topic"fleet/{sat: UInt16}/presence"
pub const COMMANDS: Filter<Command, codec = Json>       = topic"fleet/{sat: UInt16}/cmd/+"
pub const COMMAND:  Topic<Command, codec = Json>        = topic"fleet/{sat: UInt16}/cmd/{name: Str}"
```

The compiler checks the MQTT rules on each literal: a `Topic` you publish to may not contain wildcards, `+` must fill a whole level, `#` may only come last, and names starting with `$` are reserved for the broker.

```diag
error[E1101]: invalid topic filter `fleet/+sat/cmd`
  --> src/topics.ae:7:65
   |
 7 | pub const COMMANDS: Filter<Command, codec = Json> = topic"fleet/+sat/cmd"
   |                                                                 ^^^^ `+` must be a whole level
   |
help: write `fleet/+/cmd`, or name the level with a typed placeholder: `fleet/{sat: UInt16}/cmd`
```

Placeholders are typed. `HK(sat: 7)` produces the topic `fleet/7/hk`; on the receiving side, a message on `fleet/7/cmd/reboot` matched against `COMMANDS` yields `sat = 7` as a `UInt16`. `HK.filter()` turns every placeholder into `+`, giving a filter that matches every satellite. `msg.decode(filter)` returns `Ok(None)` when a message's topic does not match, and otherwise the decoded payload together with the placeholder values it matched. Put these declarations in a package shared by the publisher and the subscribers, for example the flight software and the ground dashboard, and both sides are checked against the same definition.

| Codec | Payload | Typical use |
| --- | --- | --- |
| `Packet` | The type's [`packet`](../hardware/packets.md) wire format | CCSDS telemetry relayed unchanged |
| `Proto` | Protocol Buffers encoding of a [schema](../contracts/schemas.md) | Mixed fleets where versions differ; any protobuf client can subscribe |
| `Cbor` | Compact binary, derived with `@derive(Cbor)` | Constrained links |
| `Json` | Text, derived with `@derive(Json)` | Dashboards and web services |
| `Raw` | `&[UInt8]` as-is | Interoperating with existing topics |

## The MQTT client

```aether
async task broker_link priority background
    owns hk_in = housekeeping.subscribe(capacity: 4, overflow: drop_oldest)
    state mq: mqtt.Client<inflight = 8, packet = 1 KiB, tls = Tls> =
        mqtt.Client.new(client_id: "obc-7", keep_alive: 30 s)
{
    var backoff = Backoff.exponential(from: 1 s, to: 2 min)
    loop {
        if let Err(e) = session(&var mq, &var hk_in, &var commands.tx).await {
            log.warn("broker: {e:?}; reconnecting")
        }
        sleep(backoff.next()).await
    }
}

async fn session(
    mq: &var mqtt.Client,
    hk_in: &var Subscriber<Housekeeping>,
    cmds: &var Sender<Command>,
) -> Result<Never, mqtt.Error>
    uses net, await
{
    mq.connect(url"mqtts://broker.example.com:8883",
        will: PRESENCE(sat: 7).message(&Presence.Offline, retain: true)).await?
    mq.publish(PRESENCE(sat: 7), &Presence.Online, qos: .AtLeastOnce, retain: true).await?
    mq.subscribe(COMMANDS(sat: 7), qos: .AtLeastOnce).await?

    loop {
        select {
            hk = hk_in.recv() => mq.publish(HK(sat: 7), &hk, qos: .AtMostOnce).await?
            msg = mq.next() => {
                if let Some((cmd, _)) = msg?.decode(COMMANDS)? {
                    cmds.send(cmd).await
                }
            }
        }
    }
}
```

`session` returns `Result<Never, mqtt.Error>`: `Never` is the type of a value that cannot exist, so the only way out of the function is an error. The task publishes housekeeping as it arrives, receives commands, and reconnects with exponential backoff when the connection drops. The **last will** tells the broker to publish `Offline` on the satellite's behalf if it disappears without saying goodbye, and `retain: true` means a dashboard that connects later still sees the last status.

`mq.next()` also drives the connection: it answers the broker's keep-alive pings and completes acknowledgements. A loop that stops calling it will be disconnected after `keep_alive`, so the client is designed to be used inside a `select`, as above.

### Quality of service and memory

| QoS | Delivery | What the client keeps |
| --- | --- | --- |
| `.AtMostOnce` (0) | Sent once; may be lost | Nothing after sending |
| `.AtLeastOnce` (1) | Retried until acknowledged; duplicates possible | The message, until the broker acknowledges it |
| `.ExactlyOnce` (2) | Four-step handshake | The message and its packet ID, until the handshake completes |

Unacknowledged messages wait in the client's `inflight` buffer, so `inflight = 8` with `packet = 1 KiB` reserves 8 KiB, visible in the memory report. When the buffer is full, `publish` waits for an acknowledgement and `try_publish` returns `Err(mqtt.Error.Busy)` immediately. As with TLS, the QoS 2 state machine is linked only if your program uses `.ExactlyOnce`.

### Sessions

With `clean_start: false` and a session expiry, the broker keeps your subscriptions and queues QoS 1 and 2 messages while you are disconnected, which suits a satellite that is only in contact for a few minutes per orbit:

```aether
mqtt.Client.new(client_id: "obc-7", keep_alive: 30 s, clean_start: false, session_expiry: 6 h)
```

## Bridging topics to MQTT

Forwarding an in-system topic to MQTT is common enough to have a helper. `max_rate` uses [units](../correctness/units.md), and the bridge drops intermediate values rather than queueing them:

```aether
async task pose_uplink priority background
    owns poses = pose.subscribe(capacity: 1, overflow: drop_oldest)
    state mq: mqtt.Client<inflight = 0, packet = 256 B> = mqtt.Client.new(client_id: "rover-3")
{
    mq.connect(url"mqtt://10.0.0.1:1883").await.or_raise(LinkFault.Broker)
    mqtt.bridge(&var mq, from: &var poses, to: POSE(sat: 3), qos: .AtMostOnce, max_rate: 5 Hz).await
        .or_raise(LinkFault.Broker)
}
```

This client has `inflight = 0`, because QoS 0 never waits for acknowledgements, and it connects to a literal IP address over plain TCP, so this image contains neither TLS nor a DNS resolver.

## In the browser

`net.mqtt` also runs in the `wasm-browser` profile, over a WebSocket connection to the broker (`url"wss://broker.example.com/mqtt"`). The API is the same, and so are the topic declarations: [A ground-station dashboard](../example/ground-dashboard.md) subscribes to `HK` and decodes the same `Housekeeping` packet the flight software publishes.

:::design Why typed topics?
In most MQTT libraries a topic is a string and a payload is a byte array, and agreement between publisher and subscriber is a matter of convention. Aether moves that agreement into a declaration both sides import, which turns a renamed topic or a changed payload into a compile error on every side that is built from the same source. Messages from systems Aether did not build are still checked at run time: decoding returns an error instead of trusting the bytes.
:::

:::planned More pub/sub
Designed for later releases: MQTT-SN for radio links without TCP, a small embedded broker for local robot networks, and bridges to DDS and ROS 2 so Aether nodes can join existing robotics systems.
:::
