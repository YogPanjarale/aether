# Sitting 72: a live reading, tests and docs

**Done when:** an example shows a server's readings on a page and reconnects when the server goes away, and tests check it against a real WebSocket server.

## Done

- **Example:** `examples/web/link`.
  - A task connects, shows each reading (two bytes, tenths of a degree) with `web.dom`, counts them, and after a close or a failed connection waits a second and tries again.
  - `server.mjs` is a small WebSocket server in Node with no packages (the handshake, unfragmented frames and close). Run directly, it streams a simulated temperature on port 8090.
- **Tests:**
  - `a_websocket_client_sends_and_receives` runs `tests/ui/js/ws.ae` against `server.mjs`: text and binary both ways, a message too big for the buffer, and the close.
  - `the_link_example_reconnects`: two readings, a close, "disconnected", a reconnect, a third reading.
  - The tests use fixed ports (47913, 8090), because the programs' URLs are literals.
  - UI tests: `ws.ae`, `ws_profile.ae` (`E1202`) and `ws_send.ae` (an ignored send is `E0206`).
- **Docs:** SPEC D.7, plus notes in D.3 and D.5; PLAN's check-in; CLAUDE.md.

**Totals:** 367 compiler tests and 8 runtime tests pass. Clippy is clean. fmt is clean. The runtime didn't change in 71–72.

**Left for later:**
- `with_timeout`, close reasons, error detail, the server side (`upgrade_websocket`), `net.http`, and MQTT over WebSocket.
- **Not tried:** a real browser; Node's `WebSocket` is the same standard API.
- A URL built at run time needs text formatting, which Aether doesn't have yet.

**Next:** the dashboard (73–75): a WebSocket bridge from the simulator, and the page decoding telemetry with the satellite's own `packet` definition.
