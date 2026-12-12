# Sitting 102: the ground station serves the dashboard

M3's ground-station demo, sitting 3 of 4 (sittings 100–101 are `sessions/100-ground-station.md` and `101-ground-archive.md`).

**Goal:** the M2 dashboard shows telemetry from the Aether ground station, and its commands reach the satellite through it.

**Done when:**
- the dashboard, unchanged, works with the ground station in place of the simulator's bridge;
- Send turns the satellite Safe through the ground station;
- a test checks both.

## Done

- **Serving pages:** `examples/native/ground` listens on port 8090 and speaks the bridge's protocol (SPEC D.8) with `net.ws_server`.
  - **Down:** each packet goes to the page as a binary message, and a page that connects gets the latest packet at once.
  - **Up:** each binary message from the page goes up the raw link.
- **Three async tasks:**
  - `downlink`: the link, the archive, and packets on to the other tasks;
  - `serve`: accepts pages, sends the latest packet, and takes commands up the latest link;
  - `forward`: sends packets to the page that connected last.

  They share data through four channels: `packets`, `latest` (capacity 1, `drop_oldest`), `links` and `pages`. `tcp.Stream` and `ws_server.Socket` are `Copy` handles, so passing them is cheap.
- **`Frame`** is a `Copy` struct holding a packet's bytes, for the channels.
- **Test:** `the_ground_station_serves_the_dashboard`. It builds the ground station for Linux and runs it with the satellite on `--link 8091`.
  - **In Node:** the dashboard's fields match the simulator's ground side.
  - **In headless Chromium:** Send gives `sent: Safe`, the ground station prints `a command of … bytes sent up`, the simulator shows `SetMode` going up `uart2` and the satellite's `command: mode Safe`, and the page then shows Safe.
  - **Ports:** a `PORT_8091` lock keeps it and the other ground-station test apart, and `PORT_8090` keeps it apart from the bridge tests.
- **Docs:** the dashboard's README ("Through the ground station"), SPEC E.18 and the PLAN check-in.

## Decided

- **The bridge's protocol, not a new one,** so the M2 page needs no change. The talk track can say "the same page, now fed by a ground station written in Aether".
- **No satellite log on the page through the ground station.** A radio carries packets, and pretending otherwise would blur what the ground station really receives. The page's log panel stays empty.
- **A task per direction** instead of waiting on two things at once. There's no `select` yet, so the page's sending and receiving are in different tasks.

## Not done

- **Several pages at once:** `net.ws_server` serves one connection per task, and there's no way to start tasks per connection yet.
- **The ground station's own lines on the page** (they'd need formatting into a buffer to send as text).
- **The demo script and DEMO.md** (sitting 103).
