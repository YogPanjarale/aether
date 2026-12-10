# Sitting 79 (buffer): the M2 demo

**Goal:** a scripted M2 demo like M1's: one script, the same every time, with a talk track in `DEMO.md` and a test that keeps it honest.

**Done when:** `bash examples/web/demo.sh` runs the demo, a test checks its recorded output, and `DEMO.md` says what to say.

## Done

- **`examples/web/demo.sh`**, about four minutes. Options: `--no-pause`, `--no-live`.
  1. **One packet, two programs:** the dashboard's `[dependencies]` and its `import obc.telemetry.{Housekeeping}`, then `aether check`.
  2. **Three mistakes**, each a one-line change to a temporary copy (the satellite and the example, copied with the same layout so the dependency resolves), shown as a diff and rejected:
     - a field the satellite doesn't send (`E0204`);
     - volts asked for in degrees Celsius (`E0201`);
     - a page loop that never waits (`E0504`, from the panel).
  3. **`aether report size`**, then the same page with a 16 KiB budget, whose release build fails with `E0507`.
  4. **Live:**
     - serves the page on port 8000 and opens it (Windows from WSL, `xdg-open` or `open`);
     - on Enter starts `aether sim --bridge 8090` with the eclipse script; on Enter stops both.
     - Each runs in its own process group, so stopping it is exact.
     - The step refuses to start if either port is taken.
  5. **A pointer to the guide's learner page.**
- **`DEMO.md`:** "The M2 demo": before you start, the talk track with timings, what to do if something goes wrong, and what not to claim. A line at the top names both demos. CLAUDE.md and README's tables mention it.
- **Test:** `the_web_demo_script_runs_as_recorded` runs the script with `--no-pause --no-live` and compares it with `examples/web/demo.expected` (`BLESS=1` records it). It links against the release browser runtime, built by a new `aether_tests::build_browser_runtime_release`, so its sizes match a presenter's. Checked: a normal run gives the same step 3.
- **Live step checked by hand:**
  - fed its Enters on a timer;
  - while it ran, the page answered on 8000 and the bridge listened on 8090;
  - after it stopped, both ports were free and no simulator or server was left.

**Fixed on the way:** the first version stopped the simulator by looking up the process group of the subshell that launched it. That group was the script's own, so stopping it killed the script and whatever ran it, and left the simulator running. Now the subshell `exec`s `setsid`, so `$!` is the leader of a group of its own, and that group is what gets killed.

**Not done:**
- The live step isn't in the automated test. It needs a browser for the person, and the browser test already covers the page against the bridge.
- Not tried on macOS.

**Totals:** 381 compiler tests pass (one new). Clippy and fmt are clean. The runtime didn't change.
