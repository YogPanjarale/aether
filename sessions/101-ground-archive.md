# Sitting 101: the ground station stores telemetry

M3's ground-station demo, sitting 2 of 4 (sitting 100 is `sessions/100-ground-station.md`).

**Goal:** the ground station keeps what it receives, durably, and carries on from it when restarted.

**Done when:**
- every packet received is in an archive file, counted as stored only after a sync;
- a restart reads the archive back;
- the test checks both.

## Done

- **The archive:** `examples/native/ground` appends each packet, as it arrived, to `telemetry.ccsds`, then syncs it.
  - **Stored:** `stored(seq, durable: fs.Durable)` prints `packet N stored: the archive has B bytes on disk`. Passing it the `Pending` instead is `E1505`, which I checked by hand.
  - **The format** is the downlink byte stream itself. A `Framer` struct (`push`, `next`, `take`) finds packets in both the link and the archive.
  - **On start,** `read_archive` counts the packets and finds the last sequence count: `the archive holds 3 packets, the last one 3`.
- **Compiler fix:** an array passed where a slice is wanted (`file.read_at(&var buf, ..)`) is coerced from the callee's type signature, not from its lowered locals.
  - **The bug:** before, the coercion was missed when the callee's body hadn't been built yet, and always through an `async` call. The result was invalid AIR (`expected &var [u8], found &var [u8; 256]`). It hadn't shown before because the standard modules are lowered before the programs that call them.
  - **The fix:** `Cx::defs` maps functions back to their definitions, and `Fb::wanted` reads the signatures. Functions the compiler makes (`par` bodies) keep the old path.
  - **Test:** `tests/ui/native/slice-arguments.ae`.
- **Test:** `the_ground_station_receives_the_satellites_downlink` now runs the ground station in its own directory. It checks that the archive is 16 bytes per stored packet, that the last `stored` line gives that size, and that a second, short run reports what the archive holds.
- **SPEC E.18** and the PLAN check-in.

## Decided

- **One sync per packet.** Packets come once a second, so it costs nothing that matters. A sync took 10–40 ms in WSL's file system.
- **Packets are kept as they arrived, damaged or not,** like the bridge sends them. Whoever reads the archive checks them.
- **A restarted satellite** starts its sequence count at 1 again, so the archive can hold the same counts twice. The ground station doesn't try to deduplicate.

## Not done

- **Serving the dashboard** (sitting 102), with the archive's last packet for a page that connects.
- **Sending commands up** the link.
- **The demo script and DEMO.md** (sitting 103).
