# Sitting 41: sensor models and simulation scripts

Fourth sitting of the runtime row.

**Goal:** a script drives the board over time and states what the run must show (SPEC 11.2).

## Done

- **Scripts** (`runtime/aether_rt/src/script.rs`):
  - **Events:** `adc1.chN = V`, `ramp to V over T`, `adc1 stuck for T`, `adc1 fail for T`, `uartN disconnect` and `reconnect`.
  - **Expectations:** `expect by T` or `expect never`, with `deadline_miss`, `fault [Name]`, `log "text"` or `frames N`.
  - Comments start with `#`. Durations can have spaces and add up (`7 min 1 s`); the simulator's `--for` takes the same form now.
- **The board as a function of time.** The ADC and UARTs ask the script what holds at the moment they're used, so events need no scheduling.
  - A ramp starts from the level at its start.
  - `stuck` repeats the reading from the window's start.
  - `fail` returns `Timeout` after the 50 us conversion.
  - Bytes that arrive while a link is down are lost, with their packet.
- **Observations:** faults, log lines and received packets are reported to the script as they happen. Results print after the run, one line per expectation. A missed expectation makes the exit code 3.
- **Script values are voltages at the ADC pin** (0 to 3.3 V), because that's what the board measures. The guide's eclipse script gives battery voltages (`adc1.ch0 = 3.95 V`); SPEC wins for M1, and the demo's README says so.
- **Tests:**
  - `tests/ui/run/script.ae` with `script.sim`: every event and expectation kind, and a failing expectation.
  - The UI runner's new `//@ script:` directive.
  - Unit tests for parsing, ramps, link state and results.

**Not done:** the guide's `expect … mode == safe` (the M1 demo has no modes), and printing script events as they happen.
