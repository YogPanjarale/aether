# Sitting 93: a WebSocket server

M3's TCP row, sitting 2 of 2 (the split is in `sessions/92-tcp.md`).

**Goal:** a native program can be a WebSocket server, which the ground-station demo needs in order to serve the M2 dashboard.

**Done when:** a test builds a WebSocket server for Linux, talks to it with a client, and a browser connects to it.

## Done

- **`net.ws_server`** (SPEC E.13), a standard module written in Aether over `net.tcp`:
  - `ws_server.accept(stream).await` answers the upgrade request with `101`, or with `426` and closes;
  - `ws.send_text(text).await` and `ws.send_binary(bytes).await` send one unmasked frame each, of any length (7-bit, 16-bit and 64-bit lengths);
  - `ws.recv(&var buf).await` returns `Text(n)`, `Binary(n)`, `TooBig(n)` or `Closed`. It unmasks client frames, answers pings, drops pongs and answers a close. A fragmented, unmasked or unknown frame ends the connection;
  - `ws.close()`.
- **The handshake in the runtime** (`runtime/aether_rt/src/ws.rs`):
  - The simulator's bridge already had SHA-1 and base64. They moved here and the bridge uses them from here.
  - `aether_rt_ws_upgrade` answers a whole request, and says when the request isn't whole yet.
  - The handshake has a new unit test, alongside the bridge's moved ones (RFC 6455's example key, SHA-1 and base64).
- **`net.tcp` gained `stream.write_str(text)`.** Aether can't turn a `Str` into bytes, so `send_text` needed it.
- **`E1203`** now covers `net.ws_server` too, and its explanation says so.
- **The example, `examples/native/ws-echo`:** a server on port 7008 that greets each client and sends every message back as binary.
- **Tests:**
  - **UI tests:** `native/ws-server` (the server on the simulator, which gets `Unsupported`) and `native/ws-server-web` (`E1203`).
  - **Build test:** `native_websocket_server_on_linux` builds `tests/ui/native/ws-server.ae` for Linux.
    - **A raw client** checks:
      - the handshake, against RFC 6455's example;
      - the greeting, a text message echoed as binary, and a ping;
      - a 300-byte message, which uses the 16-bit length;
      - a 3000-byte message, dropped as too big;
      - the closing handshake;
      - a plain HTTP request, answered `426`.
    - **Headless Chromium** then connects with `WebSocket`, if there is one (there is here). It gets the greeting and its echo, and sees the connection close.
    - The test checks the server's log lines, SIGINT and exit code 130.
  - **Fixed while making the test reliable under load:**
    - its temporary directory clashed with another test's, because the tests share one process id;
    - the browser check now waits for the page to see the close instead of sleeping.
  - **Totals:** 432 tests pass, in two full runs. fmt and clippy are clean for the host, wasm32, the RP2040 and `os`.
- **Docs:**
  - SPEC E.12 (`write_str`) and E.13. Its example was checked with `aether check`.
  - The standard modules in `CLAUDE.md`, and the `PLAN.md` check-in.

## Decided

- **A separate module, `net.ws_server`,** rather than the server inside `net.ws`. `net.ws` is the browser's client, written over JavaScript, and a standard module has one source for every profile. The guide puts both sides in `net.ws`; that can come when a module can differ by profile.
- **Framing is in Aether and the handshake in the runtime.** Framing is byte arithmetic the language does well. The handshake needs SHA-1, whose wrapping arithmetic Aether doesn't have (its arithmetic is checked).
- **Messages are bytes.** `recv` can't give a `Str`, because Aether has no conversion from bytes to text. A page that echoes text gets binary back.

## Not done

- **Not handled yet:**
  - fragmented messages and close codes;
  - `wss://` (TLS);
  - several clients at once per task (the same limit as `net.tcp`);
  - text from bytes (`Str` or `Text` from a buffer).
- **The 64-bit length path** (messages of 64 KiB or more) is written but not tested.
