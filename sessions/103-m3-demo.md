# Sitting 103: the M3 demo

M3's ground-station demo, sitting 4 of 4 (sittings 100–102 built the ground station).

**Goal:** a scripted M3 demo, like M1's and M2's, with its output checked by a test.

**Done when:**
- `examples/native/demo.sh` runs the demo, pausing before each step;
- its output without the live step is recorded and checked;
- DEMO.md has the talk track.

## Done

- **`examples/native/demo.sh`,** in the M2 script's shape (`--no-pause`, `--no-live`, mistakes made in temporary copies):
  1. **One packet, three programs:** the ground station's dependency on the satellite, its imports, `decode` and `stored`, then `aether check`.
  2. **Three mistakes:**
     - a packet counted as stored before the sync (`E1505`);
     - the temperature taken as a `Volt` (`E0201`);
     - the satellite importing `net.tcp` (`E1203`).
  3. **`aether report assumptions`:** nothing taken on trust.
  4. **Live:**
     - It builds the ground station and the page, and starts the page's server, the satellite (`--link 8091`, the eclipse script) and the ground station in a temporary directory. Then it opens the page.
     - Enter stops the ground station and shows the archive. Enter starts it again, and it resumes from the archive. Enter stops everything.
     - It checks that ports 8000, 8090 and 8091 are free first.
- **`examples/native/demo.expected`** and the test `the_native_demo_script_runs_as_recorded` (`BLESS=1` records it).
- **DEMO.md:** "The M3 demo", with before you start, the talk track, what can go wrong, and what not to claim.
- **Fix:** the dashboard README from sitting 102 said `build/main`. A native project builds to `target/host/debug/ground`.
- **`examples/native/ground/.gitignore`:** `/target` as the other projects have it, and `/telemetry.ccsds`, for a ground station run in its own directory as the dashboard README shows.
- **SPEC E.18** and the PLAN check-in: the row is closed in its 4 sittings.

## How the live step was checked

- **Setup:** I ran it with timed Enter presses, on port 8003. Port 8000 had the guide's server, which I'd started earlier, and 8001 had someone else's `python3`. I ran it with no browser opener on `PATH`, so nothing opened on the desktop.
- **What it showed:**
  - packets 1–4 received and stored, packet 5 lost to the eclipse script's link drop, and 6–7 with the faults climbing;
  - stopping the ground station left 96 bytes;
  - restarted, it printed "the archive holds 6 packets, the last one 7" and stored packet 8;
  - every process it started was stopped.
- **Not tried:** the page in a real browser during the live step. The build test from sitting 102 covers the page, the command and Safe in headless Chromium.

## Decided

- **The page's port stays 8000,** as in M2. The script refuses to run its live step when a port is taken rather than picking another, so the talk track's URLs stay right.
- **The archive goes in a temporary directory,** so the demo never writes into the repository and every run starts empty, apart from the restart.

## Not done

- **A rehearsal with a person at the keyboard and a browser,** for the timings in the talk track. They're estimates.
- **Several pages at once,** and the satellite's log on the page (E.18).
