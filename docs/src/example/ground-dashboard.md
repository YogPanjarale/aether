# A ground-station dashboard

The [onboard computer](onboard-computer.md) produces housekeeping telemetry. This example builds the other end: a web page that shows live housekeeping for every satellite in a fleet and can send a satellite to safe mode. It runs in the browser as WebAssembly, receives telemetry over MQTT, and decodes the same `Housekeeping` packet the flight software encodes, from the same source file.

:::planned Not built yet
This page shows the design: MQTT, typed topics, `select`, `#html`, `Map`, enum variants with named fields and `[log] max_level` aren't in today's compiler, and the outputs are illustrative. A smaller dashboard is built, in `examples/web/dashboard`. It takes packets from the simulator over a WebSocket, decodes them with the satellite's own `Housekeeping` packet, shows them with `web.dom` and sends mode commands back (`SPEC.md` D.8).
:::

## The design

```text
 satellites (realtime)            broker                 browser (wasm-browser)
┌──────────────────────┐       ┌─────────┐   wss    ┌──────────────────────────────┐
│ obc  ── HK(sat) ─────┼──────▶│         │─────────▶│ link task ──▶ updates ──▶ ui │
│      ◀── COMMAND ────┼───────│  MQTT   │◀─────────│ link task ◀── actions ◀── ui │
└──────────────────────┘       └─────────┘          └──────────────────────────────┘
            ▲                                                     ▲
            └──────────── both import the `fleet` package ────────┘
```

The dashboard is a `system` with two async tasks. `link` owns the MQTT connection; `ui` owns the page. They talk through two channels, exactly as tasks do on the spacecraft.

## The project

The definitions both sides need move into a small library package, `fleet`. It contains no system and uses no hardware, so it compiles for every profile.

```text
ground/
├── fleet/                   # library: packets, topics, commands
│   ├── aether.toml
│   └── src/
│       ├── lib.ae
│       ├── telemetry.ae     # Housekeeping, moved from obc
│       ├── types.ae         # Mode and other shared types, moved from obc
│       └── topics.ae
├── obc/                     # flight software; depends on fleet
└── dashboard/               # this app; depends on fleet
    ├── aether.toml
    ├── web/index.html
    └── src/main.ae
```

```aether fleet/src/topics.ae
import net.mqtt.{Topic, Filter}
import codec.{Json, Packet}
import telemetry.Housekeeping
import types.Mode

@derive(Json, Copy)
pub enum Presence { Online, Offline }

@derive(Json, Copy)
pub enum Command {
    SetMode(Mode)
    Reboot
}

pub const HK:       Topic<Housekeeping, codec = Packet> = topic"fleet/{sat: UInt16}/hk"
pub const PRESENCE: Topic<Presence, codec = Json>       = topic"fleet/{sat: UInt16}/presence"
pub const COMMAND:  Topic<Command, codec = Json>        = topic"fleet/{sat: UInt16}/cmd/{name: Str}"
```

`net.mqtt.Topic` is only a description of a topic, so importing it does not link an MQTT client into packages that never connect to a broker.

```toml dashboard/aether.toml
[package]
name = "dashboard"
version = "0.1.0"
edition = "2027"

[target]
profile = "wasm-browser"
arch = "wasm32"

[budget]
memory = "4 MiB"
download = "120 KiB"

[dependencies]
fleet = { path = "../fleet" }

[log]
max_level = "info"      # debug logging is compiled out
```

## The system

```aether dashboard/src/main.ae
import web.{dom, html}
import net.mqtt
import fleet.telemetry.Housekeeping
import fleet.topics.{HK, PRESENCE, COMMAND, Command, Presence}
import fleet.types.Mode

@fault
enum UiFault { MissingElement }

enum Update {
    Connected
    Disconnected
    Hk { sat: UInt16, hk: Housekeeping }
    Seen { sat: UInt16, presence: Presence }
}

enum Action {
    SafeMode { sat: UInt16 }
}

@profile(wasm_browser)
system Dashboard {
    channel updates: Channel<Update, capacity = 64, overflow = drop_oldest>
    channel actions: Channel<Action, capacity = 4, overflow = reject>

    async task link
        state mq: mqtt.Client<inflight = 4, packet = 1 KiB> = mqtt.Client.new(client_id: "dashboard")
    {
        var backoff = Backoff.exponential(from: 1 s, to: 30 s)
        loop {
            if let Err(e) = session(&var mq, &var updates.tx, &var actions.rx).await {
                log.warn("broker: {e:?}")
            }
            updates.tx.send(Update.Disconnected)
            sleep(backoff.next()).await
        }
    }

    async task ui {
        let table = dom.query("#fleet tbody").or_raise(UiFault.MissingElement)
        let banner = dom.query("#link").or_raise(UiFault.MissingElement)
        var rows: Map<UInt16, dom.Element, 32> = Map.new()

        loop {
            select {
                update = updates.rx.recv() => match update {
                    Update.Connected => banner.set_text("Connected")
                    Update.Disconnected => banner.set_text("Reconnecting…")
                    Update.Hk { sat, hk } => {
                        let row = render_row(sat, &hk)
                        match rows.get(sat) {
                            Some(old) => old.replace_with(&row)
                            None => table.append(&row)
                        }
                        if rows.insert(sat, row).is_err() { log.warn("more than 32 satellites") }
                    }
                    Update.Seen { sat, presence } => {
                        if let Some(row) = rows.get(sat) {
                            row.toggle_class("offline", presence == Presence.Offline)
                        }
                    }
                }
                click = table.next_event(.Click) => {
                    if let Some(sat) = click.target().data("sat").and_then(UInt16.parse) {
                        if let Err(Full(_)) = actions.tx.send(Action.SafeMode { sat }) {
                            banner.set_text("Busy, try again")
                        }
                    }
                }
            }
        }
    }
}

fn render_row(sat: UInt16, hk: &Housekeeping) -> dom.Element uses io {
    #html {
        <tr class={if hk.faults > 0 { "fault" } else { "" }}>
            <th>{sat}</th>
            <td>{hk.op_mode}</td>
            <td>{hk.temp}</td>
            <td>{hk.battery}</td>
            <td>{hk.faults}</td>
            <td><button data-sat={sat} disabled={hk.op_mode == Mode.Safe}>Safe mode</button></td>
        </tr>
    }
}

async fn session(
    mq: &var mqtt.Client,
    out: &var Sender<Update>,
    actions: &var Receiver<Action>,
) -> Result<Never, mqtt.Error> uses net, await {
    mq.connect(url"wss://broker.example.com/mqtt").await?
    mq.subscribe(HK.filter(), qos: .AtMostOnce).await?
    mq.subscribe(PRESENCE.filter(), qos: .AtLeastOnce).await?
    out.send(Update.Connected)

    loop {
        select {
            msg = mq.next() => {
                let msg = msg?
                match msg.decode(HK.filter()) {
                    Ok(Some((hk, at))) => out.send(Update.Hk { sat: at.sat, hk })
                    Ok(None) => {}
                    Err(e) => log.warn("bad housekeeping on {msg.topic()}: {e:?}")
                }
                if let Ok(Some((presence, at))) = msg.decode(PRESENCE.filter()) {
                    out.send(Update.Seen { sat: at.sat, presence })
                }
            }
            action = actions.recv() => match action {
                Action.SafeMode { sat } => mq.publish(
                    COMMAND(sat: sat, name: "set-mode"),
                    &Command.SetMode(Mode.Safe),
                    qos: .AtLeastOnce,
                ).await?
            }
        }
    }
}
```

Things worth noticing:

- **The same packet, both ends.** `HK` says housekeeping travels in the `Packet` codec, the CCSDS layout from `fleet/src/telemetry.ae`. The flight software encodes it with `hk.encode`, and the dashboard decodes it with `msg.decode(HK.filter())`. If someone changes a field's scaling, both programs are rebuilt from the same declaration.
- **Untrusted input stays checked.** The decoder validates the CCSDS header, length and CRC, so a malformed message becomes an `Err` that is logged, not a corrupted row.
- **No callbacks.** `ui` waits for either a telemetry update or a click with `select`, the same construct a flight task uses to wait for a telecommand or a timeout.
- **Bounded everything.** The page holds at most 32 rows, the `updates` channel drops the oldest update when the browser tab is in the background and falls behind, and the MQTT client keeps at most four unacknowledged commands.
- **Nothing blocks.** `actions` uses `overflow = reject`, so a burst of clicks gets a "Busy" message instead of freezing the page.

## The page

```text dashboard/web/index.html
<!doctype html>
<html lang="en">
<meta charset="utf-8">
<title>Fleet</title>
<link rel="stylesheet" href="style.css">
<p id="link">Connecting…</p>
<table id="fleet">
  <thead><tr><th>Sat</th><th>Mode</th><th>Temp</th><th>Battery</th><th>Faults</th><th></th></tr></thead>
  <tbody></tbody>
</table>
<script type="module" src="dashboard.js"></script>
```

`dashboard.js` is generated by the build. It loads `dashboard.wasm` and starts the system.

## Build and inspect

```sh
$ cd dashboard
$ aether build --release
   Compiling fleet v0.1.0 (../fleet)
   Compiling dashboard v0.1.0
    Checking memory, effects, sizes
    Finished release [wasm-browser] in 2.9 s
$ aether report size
```

```text
dashboard (wasm-browser, wasm32, release)        .wasm     after brotli
  core, runtime (executor, channels)            11.8 KiB      4.9 KiB
  net.ws (client, browser WebSocket)             2.1 KiB      0.9 KiB
  net.mqtt (QoS 0 and 1)                         7.3 KiB      3.0 KiB
  fleet (Housekeeping decoder, JSON for 2 enums) 4.4 KiB      1.6 KiB
  web.dom glue (14 methods)                      1.2 KiB      0.6 KiB   + 2.7 KiB JavaScript
  application                                    9.6 KiB      3.8 KiB
  total download                                                17.5 KiB   of 120 KiB
```

The sizes are illustrative placeholders, not measurements. The structure is the point: each line is something the program uses, and there is no line for TLS (the browser does it), DNS (the browser does it), QoS 2 (never used) or an HTTP client (never used).

```sh
$ aether serve
Serving target/wasm32/release on http://localhost:8000 (rebuilds on save)
```

## Three mistakes the compiler catches

### 1. Publishing to a filter

`HK.filter()` describes many topics, and MQTT does not allow publishing to a wildcard:

```aether fails
mq.publish(HK.filter(), &hk, qos: .AtMostOnce).await?
```

```diag
error[E1104]: cannot publish to topic filter `fleet/+/hk`
  --> src/main.ae:97:16
   |
97 |     mq.publish(HK.filter(), &hk, qos: .AtMostOnce).await?
   |                ^^^^^^^^^^^ a filter can match many topics; publishing needs exactly one
   |
help: publish to `HK(sat: ...)` with a concrete satellite number
```

### 2. Waiting on the main thread

Changing `actions` to `overflow = block` would make the click handler wait when four commands are queued, which would freeze the page:

```diag
error[E0403]: effect `block` is not allowed in profile `wasm-browser`
  --> src/main.ae:65:47
   |
65 |                         if let Err(Full(_)) = actions.tx.send(Action.SafeMode { sat }) {
   |                                               ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ `actions` has `overflow = block`, so `send` may wait
   |
note: the browser's main thread must never wait; waiting freezes the page
help: keep `overflow = reject` and handle `Full`, or send from an async context with `.send(...).await`
```

### 3. Going over the download budget

Debug-formatting a packet in a log line pulls in formatting code for every type it contains. With `max_level = "debug"` and a `log.debug("{hk:?}")` in `session`, the budget catches it:

```diag
error[E0507]: download size 131.2 KiB exceeds the budget of 120 KiB
  |
note: largest contributors: fmt.debug for 9 types 61.0 KiB, fmt.float 18.4 KiB
note: `aether report size --why fmt.debug` traces them to src/main.ae:93 (log.debug)
help: set `[log] max_level = "info"` to compile debug logging out of release builds
```

With `max_level = "info"`, `log.debug` calls are removed at compile time, along with the formatting code only they used. The numbers are illustrative again. The download budget and `E0507` are built; `max_level` and `--why` aren't.
