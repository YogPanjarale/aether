# Sitting 45: `aether sim` traces

## Done

- **`--trace`** (`runtime/aether_rt/src/trace.rs`) prints, among the program's output, when each activation starts (and how long after its release, if late), is preempted, resumes and ends (with its response time), and whether a task is still running when the run ends. On the demo it shows `sample` preempted by `health_check`, which `sample`'s own `send` releases.
- **`--trace-file <path>`** writes the Chrome trace event format: a row per task with a bar for each stretch it ran, plus a `ground` row with a mark per packet received, and faults as marks on their task's row. ui.perfetto.dev and chrome://tracing open it. It's checked by structure in a test, not by loading it in Perfetto, which needs a browser.
- `aether sim` passes both options on. SPEC 11 and 11.1 describe them.
- **Test:** `aether_sim_traces` checks the trace lines for `tests/ui/run/preemption.ae` exactly, and the file's rows and bars.
