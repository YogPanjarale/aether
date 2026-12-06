# Sitting 39: deadlines and measured times

Second sitting of the runtime row (see `sessions/38-execution-time.md` for the split).

**Goal:** an activation still running at its deadline raises `TimingFault`. The simulator measures each task's execution time, and `aether report schedule` uses the measurement for tasks without `@wcet` (SPEC 10.2 had promised the "host-simulator estimate" with the simulator).

## Done

- **Deadlines** (`runtime/aether_rt/src/sched.rs`):
  - The scheduler records each activation's release. The deadline is that release plus the task's deadline from the task table, which the compiler already emitted.
  - At a loop iteration (`tick`), an activation at or past its deadline raises `TimingFault`. `tick` returns 1, and the compiled code unwinds as for any raise, dropping what it holds. An activation with no loop iteration left is caught when it ends: if it ends after its deadline, it was still running at the deadline.
  - Either way the task's `on fault` handler deals with it. The fault prints as `TimingFault` and counts in `fault_log`.
  - A deadline of 0 (a channel-released task without `min_interval`) means none.
- **A scheduler bug, found while doing this:** a periodic release that came while the task was preempted marked it pending. So it ran a second time as soon as the first activation ended, and the release time of the activation still running was overwritten. Releases while the task is waiting or running are now skipped, as SPEC 11.1 already said.
- **Measured times.** The scheduler adds up the processor time of each activation (only while it runs, not while preempted) and keeps the longest. `--timing` prints `timing <system> <task> <activations> <longest ns>` per task at the end.
- **Estimates in `report schedule`:**
  - If any task lacks `@wcet`, the command builds the program, runs it for 10 simulated seconds with `--timing`, and uses the longest activation as that task's execution time.
  - Estimates, and responses and slack that depend on them, are marked `~`. The summary line can say `N deadline(s) missed by estimate`. The assumption row says how many activations were measured, and a footnote says an estimate is not a bound.
  - `E0603` still comes only from `@wcet`. If building or running fails, a warning goes to stderr and the report is printed as before.
  - The UI runner now gives `report` tests the runtime library.
- **Tests:**
  - `tests/ui/run/deadlines.ae`: a loop stopped at its deadline and restarted, and a task that ends late, ignored.
  - `tests/ui/m1/report-schedule-estimates.ae`, the reference for estimates.
  - `estimates_fill_in_missing_wcets_but_never_make_errors` in `aether_analysis`, for a deadline missed by estimate.
- **The demo** runs 10 s with no `TimingFault`. Measured against its `@wcet`: `sample` 100 µs of 1 ms, `health_check` 100 ns of 200 µs, `build_telemetry` 2.6 µs of 5 ms, `downlink` 300 ns of 2 ms. These are from the simulator's cost model, not a real processor.
- SPEC 10.2, 11, 11.1 and 12.3 are updated.

**Decided:**

- The deadline is checked at loop iterations and at the end, not at the instant itself. Stopping a task at an arbitrary instruction would need signals or instrumenting every block, and SPEC only asks for "an activation still running at its deadline".
- `@wcet` overruns aren't faults. The guide says the runtime monitors execution time against `@wcet` too, but SPEC (which wins for M1) names only the deadline. `--timing` shows the measured times instead.
- Estimates run the debug build for a fixed 10 s. That is enough for the demo's longest period (1 s) ten times over.

**Left:**

- A task whose deadline passes while it waits to start is caught at its first loop iteration, or when it ends.
- **Sittings 40–42:** the UART link and telemetry frames, sensors and scripts, then `aether sim`. These will be committed together.
