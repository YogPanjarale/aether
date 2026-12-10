# Sitting 78 (buffer): the language in the browser, for learners

**Goal:** someone coming to learn Aether can see it working: real programs running in the guide, each beside its source. The owner asked for a canvas game too; the dashboard running live against a simulator was optional.

**Done when:** a guide page runs the web examples and a game from the compiler's real output, and says plainly how it was made.

## Done

- **Guide page:** "Try it in the browser" (`docs/src/getting-started/in-the-browser.md`), after Hello, Satellite. It's the only page whose programs are real, and it says so. Six demos, each in a frame with its complete source below and notes on what to look at:
  - the **clock** (tasks and channels);
  - the **beacon** (async tasks);
  - the **panel** (`web.dom` events);
  - the **gauge** (`extern "js"`, `@export(js)`, a fault reaching JavaScript);
  - **Corridors** (the game);
  - the **dashboard**, with the satellite's shared `telemetry.ae` shown too.
- **Guide build** (`docs/build.js`):
  - `{{#include path}}` puts files' text into pages.
  - Each demo in `docs/live/<name>/` is compiled for release from `examples/web/<name>` with `aether` into `docs/.live/` (git-ignored, rebuilt when the example or the compiler is newer) and copied beside its page in `book/live/`. No compiled files go into git.
  - Without a compiler, the build warns and the pages say the demo isn't built. Opened from `file://`, they say to serve the book over HTTP.
- **Corridors** (`examples/web/corridors`): an original first-person maze. The owner suggested "a basic Doom"; I built an original game with the same kind of ray casting instead of recreating Doom.
  - A periodic task moves the player and casts 160 rays a frame. `screen.js` draws the strips, reads the keys and touch buttons, and supplies `sin`/`cos`.
  - The map is a `match` with a binary literal per row, because constant arrays and `hex"…"` aren't in the language.
  - It's 20.2 KiB after gzip, within its 64 KiB budget.
- **Dashboard demo:**
  - It replays `docs/live/dashboard/eclipse.json`: nine packets recorded from `aether sim --bridge` during the eclipse script by `record.mjs`. Packet 5 is missing because the script drops the link.
  - The replay adds one copy of a packet with a bit flipped, labelled on the page, which `decode` refuses.
  - `?local` connects to a real simulator instead. Both modes were checked.
- **Tests:**
  - Corridors joins `the_web_examples_run_in_a_browser`: walls drawn, walking and turning change the view.
  - `browser.mjs` serves CSS, JSON, SVG and PNG with the right types (stylesheets were being refused), sets a 1280×900 viewport, and can save a screenshot (`AETHER_SCREENSHOT`).
- **Checked by hand in headless Chromium:**
  - the whole guide page, with every frame working;
  - screenshots of the game and the dashboard sections;
  - a scripted walk from the start to the beacon ("found the beacon in 486 steps").
- **Docs:** `docs/README.md` (live demos, finding the compiler, re-recording), CLAUDE.md, PLAN's check-in, and the M3 start moved to sitting 79. Plus the earlier fix of `--for 10m` to `600s` in SPEC D.8 and the dashboard README.

**Fixed on the way:**
- `live.js` imported the program relative to itself instead of the page, so every demo said "not built". It now resolves against the page, and the message tells a missing file apart from any other failure.

**Not done:**
- The guide's dark/light toggle doesn't reach the demo frames; they follow the system's setting.
- No Firefox or Safari.
- The guide build isn't part of `cargo test`.

**Totals:** 380 compiler tests pass (no new test; Corridors joined the browser test). Clippy and fmt are clean. The runtime didn't change.
