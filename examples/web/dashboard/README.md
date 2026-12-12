# The ground dashboard

The M1 demo's housekeeping telemetry, live on a web page, and commands back to the satellite. The satellite runs on the simulator; `--bridge` forwards each packet the ground side receives over a WebSocket; the page decodes it with the satellite's own `packet Housekeeping`. What the page sends goes up the satellite's uplink.

- `aether.toml` depends on the satellite's project: `obc = { path = "../../obc" }`. So `import obc.telemetry.{Housekeeping}` is `examples/obc/src/telemetry.ae`, the same file the satellite is built from.
- `Housekeeping.decode(&buf[0..n])` checks the length, the CCSDS header and the CRC, and that the mode is a `Mode`, before the page sees any field. A message that fails counts as rejected.
- One `async task`, `ground`, connects with `net.ws`, fills in the page with `web.dom`, and reconnects a second after the simulator stops or before it starts.
- Another, `commands`, waits for the Send button, encodes the satellite's telecommand `SetMode` (`import obc.commands.{SetMode}`) with the chosen mode, and sends it on the connection `ground` hands it through a channel. The satellite's `uplink` task takes it, and the next packet shows the new mode. In safe mode packets then come every 5 s.
- The bridge also sends the satellite's log and fault lines, as text messages. `ground` shows the last five under "Satellite log", with `set_text_utf8`, so `info uplink: command: mode Safe` confirms a command as soon as the satellite takes it.

```sh
cargo build-browser                       # once, in the repository: the browser runtime
cd examples/obc
aether sim --for 600s --bridge 8090 &      # the satellite, in real time, packets on port 8090
cd ../web/dashboard
aether build                              # target/wasm32/debug/dashboard.wasm and dashboard.js
python3 -m http.server 8000               # the page; any static file server will do
```

`aether report size` shows the page's download and where the module's bytes go; `aether build --release` fails if the download after gzip is over the manifest's `[budget] download`.

Then open <http://localhost:8000/web/>. A packet arrives each second.

**Through the ground station.** The page can also be served by the ground station written in Aether (`examples/native/ground`), which speaks the bridge's protocol on the same port. Run the satellite with `--link 8091` instead of `--bridge 8090`, then the ground station:

```sh
cargo build-os                            # once, in runtime/aether_rt: the runtime for Linux programs
cd examples/obc
aether sim --for 600s --link 8091 &       # the satellite's downlink as raw bytes on port 8091
cd ../native/ground
aether build && target/host/debug/ground  # receives, stores in telemetry.ccsds, serves port 8090
```

The page is the same. Its log shows nothing then: a radio link carries packets, not the satellite's log lines. Add `--script test/eclipse.sim` to the simulator's command to watch the battery sag and the fault count climb over the first ten seconds.
