# Sitting 77 (buffer): the pages in a real browser

**Goal:** run the web examples in a real browser for the first time. Every sitting since 59 had tested them in Node only. Fix what breaks, and make the check repeatable.

**Done when:** the examples, the dashboard included, work in a browser, and tests open them there when a browser is available.

## Done

- **Browser:** the headless shell of Chromium 147 ("Chrome for Testing") from Playwright's cache in WSL, driven over the DevTools protocol. `--dump-dom` alone doesn't wait for module scripts, so it isn't used.
- **Results, by hand:**
  - **clock:** log lines a second apart.
  - **beacon:** three async tasks with sleeps and a channel; timings within a few milliseconds of the periods.
  - **panel:** clicks, `input` events, recording and clearing the list.
  - **gauge:** the JavaScript module in `js/`, the exports, and a fault thrown as `AetherFault`. Also as a release build.
  - **link:** against `server.mjs`; connected, readings counted, the page's text message received.
  - **dashboard:** against `aether sim --bridge 8090` running the eclipse script. It showed seq 7's values exactly as the ground side printed them.

  Nothing needed fixing.
- **Tests:**
  - `compiler/aether/tests/browser.mjs`, in Node with no packages, serves a directory over HTTP, starts the browser on a free DevTools port with a temporary profile, opens the page, and evaluates an expression.
  - `run_in_browser` in `tests/build.rs` builds an example into the same layout as the example (`web/` beside `target/wasm32/debug/`).
  - `the_web_examples_run_in_a_browser` covers the clock, panel and gauge.
  - `the_dashboard_decodes_the_simulators_packets` now checks the page in the browser too, against the same simulator run, which is 18 s long now.
  - **Finding the browser:** `AETHER_HEADLESS`, Playwright's headless shell, or `chromium`/`google-chrome` on the PATH. Without one, a warning and the browser parts are skipped; checked by running with an empty `HOME`.
- **Docs:** DEVELOPING.md (the headless browser), PLAN's check-in.

**Totals:** 380 compiler tests pass (one new test; the dashboard test grew). Clippy and fmt are clean. The runtime didn't change.

**M2's done-when is met:** live housekeeping from the simulated satellite on a page in a browser, and the page's download size reported and checked by the build.

**Not tried:**
- Firefox and Safari.
- A browser with a window. Headless Chromium runs the same engine.
- The link example's reconnect in the browser (tested in Node).

**Left for the buffer (78–82), in the order I'd suggest:**
1. A demo script for M2, like `examples/obc/demo.sh`: the simulator with the bridge, the page and the size report.
2. Making the runtime smaller (72% of the dashboard's module).
3. Telecommands from the page to the satellite over the bridge.
4. Text formatting, so a page can build URLs and labels.
