# Sitting 74: a WebSocket bridge from the simulator

**Goal:** `aether sim --bridge <port>`: the simulator in real time, with the packets its ground side receives going out over WebSockets for a page to read.

**Done when:** a WebSocket client connected to the bridge receives the demo's housekeeping packets about one second apart.

## Done

- **Runtime:** `runtime/aether_rt/src/bridge.rs`, in the simulator only.
  - A listener on `127.0.0.1:<port>` and the RFC 6455 handshake, with SHA-1 and base64 written out (no new dependencies).
  - Each packet goes to every client as one unmasked binary frame. Nothing sent by clients is read after the handshake. A client whose write fails is dropped.
- **Pacing:** with the bridge, the scheduler's loop waits until wall time reaches simulated time before each step. Without it nothing changes.
- **Where packets come from:** the ground side's receiver sends each complete packet as it arrived, before its own check. A damaged packet reaches the page too, and the page's `decode` refuses it.
- **Command line:** `--bridge <port>` on the simulator and on `aether sim`, which passes it on. A bad port is a usage error; a port in use is exit 2 with a message.
- **Tests:** SHA-1 and base64 against RFC 6455's handshake example and known values (runtime unit tests). Tried by hand with Node's `WebSocket`: packets arrived 1 s apart. The end-to-end test is in sitting 75.

**Left for later:** telecommands from clients to the satellite, log and fault lines, more than one bridge port, and `wss://`.
