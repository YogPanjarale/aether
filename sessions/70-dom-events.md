# Sitting 70: events, an example, and docs

**Goal:** a task waits for clicks and input as the guide's counter does: `button.next_event(.Click).await`.

**Done when:** the panel example responds to events in Node, in a test, and the docs describe `web.dom`.

## Done

- **`js_event(key).await`:** the one new awaitable, in the prelude of standard modules only (`E0111` elsewhere). AIR lowers it to a loop over `Builtin::WaitSignal` and `Suspend`; LLVM calls `aether_rt_wait_signal`.
- **Runtime:** a task's `Wait` has a `signal`. `aether_js_signal(key)` (exported when the program uses `web.dom`) wakes tasks waiting for `key`. It counts further signals for a task woken but not yet polled: the first try lost the third of three quick clicks.
- **Loader:** `dom_listen` adds one listener per element and event. An event queues its key and schedules a step at once; each step delivers the queued keys first, so no signal arrives while a task runs.
- **Fix:** an async task that raised at once under `on fault restart` restarted forever inside one step, freezing the page. This had been the case since sitting 63, and `web.dom` made it easy to hit with a missing element. A restarted async task is now polled from the next step on.
- **Example:** `examples/web/panel`, with four async tasks: clicks, a °C to °F converter on input, a list of readings built with `create` and `append`, and clearing it.
- **Tests:**
  - `async_tasks_drive_the_page_through_web_dom` runs the panel against `compiler/aether/tests/fakedom.mjs`, a small stand-in DOM;
  - `a_task_that_faults_at_once_leaves_the_page_running` checks the fix;
  - UI tests `tests/ui/js/dom.ae`, `dom_profile.ae` and `js_event.ae`.
- **Docs:** SPEC D.6, plus notes in D.3, D.4 and on `or_raise`; PLAN's check-in; CLAUDE.md.

**Totals:** 362 compiler tests and 8 runtime tests pass. Clippy is clean on the host, rp2040 and the browser. fmt is clean.

**Left for later:**
- `#html` templates, reading an input's text, storage, and waiting for one of several events (`select`).
- Element handles are never freed.
- **Not tried:** a real browser. The fake DOM in the tests covers only what `web.dom` uses.

**Next:** the WebSocket client (71–72).
