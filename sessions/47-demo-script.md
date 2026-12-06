# Sitting 47: the demo script

Last sitting of the demo row. Its done-when: "A repeatable 5-minute demo".

## Done

- **`examples/obc/demo.sh`** runs the demo in five steps, pausing before each, or straight through with `--no-pause`:
  1. `check`, `report memory`, `report schedule`.
  2. `aether sim` for 10 s.
  3. The eclipse script, with the repeated low-battery faults filtered out and a line saying so.
  4. The four rejections.
  5. Three more rejections.

  Each mistake is a `sed` edit to a temporary copy of the program, shown as a one-line diff and then checked; the real program is never changed.
- **`DEMO.md`** is the talk track, with rough timings for each step, setup, what to do if something fails, and what not to claim (the timings come from a cost model, and `@wcet` figures are declared).
- **`examples/obc/demo.expected`** records the script's whole output. `the_demo_script_runs_as_recorded` runs the script and compares, so a change that alters the demo fails a test until it's reviewed and blessed.

**The done-when:** "repeatable" is met, since a test runs the demo and it gives the same output every time. "5 minutes" is an estimate from the talk track: the commands themselves take a few seconds. It needs a rehearsal by a person to confirm.

**Left for the owner:**

- Rehearse the demo.
- Decide whether the guide's examples (`aether sim` output, `--duration`, script voltages) should change to match M1.
- Review `REVIEW.md`.
- Items still open from earlier sittings: `Duration` overflow saturates; the AIR validator doesn't check built-in argument types; runtime frames aren't counted in stack sizes.

**M1's planned work is done** (sittings 1–47 against 1–49 planned), with the buffer (planned 50–58) untouched.
