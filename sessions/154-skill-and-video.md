# Sitting 154: a skill for coding agents, and a 90-second video script

**The goal:** two things that help people meet Aether. Coding agents know Rust and no Aether, so they guess, and guess wrongly: a skill should teach them what differs and what doesn't exist. And there was no short video, only the demos of four and five minutes in `DEMO.md`: the owner needs a script to record one from.

## Done

- **The skill,** `skills/aether/`, for people who use Aether, not for work on the compiler:
  - **`SKILL.md`** (283 lines): what to trust (the compiler, then `SPEC.md`; the guide describes planned features too), the check and simulate loop, the program shape for each profile, tasks, channels, a Rust-to-Aether table, units, numbers, loops and borrows, faults and effects, log formats, a table of common mistakes with their codes and fixes, and what not to claim.
  - **`reference.md`** (215 lines): reserved words, patterns, collections, packets, pools, SimSat and its scripts, the Shrike-Lite, native programs, web pages, traits and closures.
  - **`examples/`:** nine complete programs (one of two files, one with a simulation script), and `mistakes/`, 22 rejected programs, each with the compiler's recorded output.
- **`skills/verify.py`** checks the skill against a compiler: the programs, the recorded errors (exact output), that every Aether sample is a run of lines from an example, that every quoted error and run is real output, and that every code in the table has a program. Its result:

  ```text
  9/9 programs that check
  22/22 mistakes rejected as recorded
  14/14 code blocks found in an example
  1/1 error blocks that are real output
  1/1 command blocks that are real output
  20/20 codes in the table with a program
  ```

- **README:** "Writing Aether with a coding agent", with how to install the skill for Claude Code by copying the folder, and a row in the table of contents.
- **The video,** `docs/video/demo-90s.md` and the program its second shot uses, `docs/video/burn.ae`: a shot list with times, commands, on-screen text, 188 words of narration, and a "don't claim" list that follows `DEMO.md`. The shots: a force added to an impulse, the satellite on the simulator, the eclipse script, and the board. The four blocks of output for shots 2 to 4 were compared with the commands' output by a script, and match exactly.
- **Not published:** the guide was built in a scratch copy, and its output has nothing from `docs/video/`.

## The trial

Three small tasks, each written from the skill's text, then checked and run.

| Task | First `aether check` | Result |
| --- | --- | --- |
| Burn time for a 24 kg satellite with a 0.5 N thruster, split into 10 s pulses | `E0201`: a `Duration` scaled by an `Int` | After one fix: 57.6 s in 6 pulses, the last 7.6 s |
| A heater with hysteresis on SimSat: two tasks, a channel, a script with an ADC failure | Passed | All four expectations met, but with a wrong fault policy (below) |
| A native program that parses comma-separated `Int16`s, skips bad ones and averages the rest | Passed | Four numbers, mean -8115.75, as worked out by hand; an all-bad line raises the fault |

**This isn't an independent test.** The same agent wrote the skill, the tasks and the solutions in one session, having just read `SPEC.md`. It shows the text isn't wrong for these tasks, not that an agent seeing Aether for the first time would manage. That test is still to do.

**Gaps it showed, now fixed in the skill:**

1. **Scaling a quantity by an integer.** The skill only said `x * 1 V` for floats. It now says that scaling takes a float, and that an `Int` goes through `Float64`; `units.ae` has an example.
2. **What a restart doesn't reset.** The heater task kept "is it on?" in its `state` with `on fault restart`, so a fault would reset that to off while the pin stayed on. The compiler can't see this. The skill now says a restart leaves peripherals as they are, and to use `ignore` when `state` mirrors something outside. The solution with `ignore` meets its script too.

Writing the examples also showed that integers have no `abs`, `min` or `max`, which the skill now says.

## Found in the compiler, not fixed

No compiler source was changed in this sitting.

1. **A crash:** a method called straight on a slice, such as `buf[0..n].len()` or `buf[0..n].iter()`, passes `aether check`, and then `aether sim` panics ("a place", `compiler/aether_air/src/build/expr.rs:507`, the `ExprKind::Index` case of a value used as a place). `(&buf[0..n]).iter()` and `let part = &buf[0..n]` work. The skill tells agents to bind the slice, since v0.0.1 has the bug. **Fixed afterwards,** with `tests/ui/run/slice-methods.ae`: the slice is lowered through a hidden borrow.
2. **A help that leads to another error:** scaling a quantity by an `Int` is `E0201` with the help "convert it with `as Float`", but `Int as Float` is `E0205`. For integers over 16 bits it should suggest `as Float64`.
3. **`every 0 s` is accepted.** Such a task is released again and again at the same instant. It should probably be an error, as a deadline longer than the period is.

## Decided

- **Samples are quoted from complete programs,** not written in the text, so a script can check them. That keeps the skill from drifting as the language changes.
- **`verify.py` is beside the skill, not in it:** people who copy the folder don't need it.
- **The video's board shot has a safe version** (`blink`), because that's the only board program the notes say has been seen running on the board (sitting 51).

## Not done

- **The board shots** need the owner. Nothing was flashed. `examples/shrike/blink` and `examples/shrike/obc` pass `aether check`; telemetry from the real board has never been seen, by `PLAN.md`'s notes.
- **The skill hasn't been tried inside Claude Code,** only copied into place, nor with any other tool, and the README makes no claim about others.
- **`page.ae` and `board.ae` are only checked,** not built or run: `aether sim` doesn't run them. The native examples ran on the simulator, not as Linux programs.
- **`verify.py` isn't in CI or `cargo test`.** It should run when error messages change, since the recorded errors are exact.
- **The units need a release:** v0.0.1 has no `kg` or `N`, so someone following the video or the skill's units section with it gets errors. The skill, the README and the video script each say so.

## Checks

- `python3 skills/verify.py`, as above, with a compiler built from `main` at `e1e6e4b` or close to it. `cargo test` wasn't run, since no Rust changed and other work was using the machine.
