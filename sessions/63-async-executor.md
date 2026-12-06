# Sitting 63: the executor on the browser's event loop

**Done when:** async tasks run in a web page: they wait for time and messages without blocking it, and faults are handled.

## Done

- **ABI** (`abi.rs`): `RELEASE_ASYNC`, `POLL_READY`, `POLL_PENDING` and `POLL_RAISED`, and `Task.poll`.
- **Core** (`lib.rs`):
  - `State.wait`: what the polled task waits for.
  - `aether_rt_recv` records the channel when it finds it empty.
  - `aether_rt_wait_until` records the earliest time the task is waiting for.
- **Executor** (`browser.rs`):
  - **Start:** `aether_rt_main` starts each async task after its `owns` and `state`.
  - **Wake-ups:** a task is polled when it is ready, when its channel has a message, or when its time has come. These are releases in `aether_step`, earliest first, so a message sent by a periodic task wakes a waiting task in the same step.
  - **Poll results:** a poll that returns finishes the task. One that suspends without saying what it waits for is an internal error, and stops the program rather than spinning.
  - **Faults:** `on fault` works as for other tasks, and then the body starts again. A fault with no handler stops the program.
- **`examples/web/beacon`:** a periodic `source` that sends pings, plus two async tasks:
  - `listener` receives pings, then awaits the async function `settle`;
  - `blinker` sleeps.

  It has a page and a README.

**Tests:** `async_tasks_wait_on_the_page_without_blocking_it` builds the beacon and runs it in Node for 3.2 s. It checks each task's lines in order, and that `settle` waited about 500 ms.

**Checked by hand, in Node, not kept as tests:**
- `tests/ui/browser/async.ae` runs an async method with `&var self` and a function that sleeps twice;
- a task whose awaited function raises restarts with fresh state each time.

**Not done:** not opened in a real browser, as for the clock (sitting 59).
