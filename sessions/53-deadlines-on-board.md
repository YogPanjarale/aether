# Sitting 53: deadlines on the board

**Done when:** a task that overruns its deadline on purpose raises `TimingFault`.

## Done

- **Deadlines as on the simulator:** an activation still running at its deadline (release plus deadline) raises `TimingFault`.
  - It's raised at its next loop iteration (`aether_rt_tick`, which on the board now checks the deadline), or when it ends.
  - Then `on fault` applies. Deadline misses are counted.
- **Nesting:** the running task and its raised fault are saved around nested activations, so a preempted activation keeps its own.
- **`examples/shrike/preemption`:** its `overrun` task runs 100 ms against a 50 ms deadline and restarts.
- Releases: a periodic activation is released at the last multiple of its period, so the deadline counts from the release, not from the start.

**Not run on hardware yet** (see 54).
