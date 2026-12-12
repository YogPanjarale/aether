# Sitting 100: the ground station receives telemetry

M3's ground-station demo, sitting 1 of 4 (PLAN.md): receive telemetry, store it durably, serve it to the M2 dashboard, then the demo.

**Goal:** a native Aether program receives the simulated satellite's downlink and decodes it.

**Done when:**
- a native program can connect out over TCP;
- the simulator offers its downlink as raw bytes;
- `examples/native/ground` prints each housekeeping packet, matching the simulator's ground side, and a test checks it.

## Done

- **`tcp.connect(host, port).await`** in `net.tcp`. The runtime (`aether_rt_tcp_connect`, `aether_rt_tcp_connected`) starts a non-blocking connect and registers the socket with `epoll`. `connect` then waits on the socket's key until `getpeername` succeeds or `SO_ERROR` says why it failed.
  - **Hosts:** IPv4 addresses and `localhost`, parsed with `core::net::Ipv4Addr` (unit test in `net.rs`).
  - **Errors:** a new `Error.Refused` (code -6). The simulator returns `Unsupported`.
- **`--link <port>`** on the simulator and on `aether sim` (`bridge.rs`, `sim.rs`, `main.rs`). TCP clients on `127.0.0.1:<port>` get each packet as raw bytes, and what they send goes up `uart2`. It runs in real time like the bridge, and both can run together.
- **`examples/native/ground`:** depends on `examples/obc`, like the dashboard. It connects to port 8091, trying again each second, frames packets by the primary header's length field, decodes them with `Housekeeping.decode`, and logs `packet N: Nominal, 22.02 °C, 3.934 V, 0 faults`.
- **Test:** `the_ground_station_receives_the_satellites_downlink`. It runs the satellite with `--link 8091` and the ground station for Linux, and compares packet 2 with the simulator's ground side.
- **SPEC:** E.12 (`connect`, `Refused`), the `aether sim` row, and E.18.

## Decided

- **A raw byte stream rather than the bridge's WebSocket.** A real ground station gets bytes from its radio, so it has to find packets itself, and that's a good part of the demo. It also needs no WebSocket client on Linux.
- **No log lines on the raw link.** A radio carries only packets. The dashboard's log panel will show the ground station's own lines (sitting 102).
- **Fixed port 8091,** next to the bridge's 8090.

## Not done

- Storing (sitting 101), serving the dashboard (102), the demo script and DEMO.md (103).
- **Host names** in `connect`, and connect timeouts.
- The test takes about 15 s: the ground station runs for 12 s, so packet 2 has time to arrive while the satellite builds.
