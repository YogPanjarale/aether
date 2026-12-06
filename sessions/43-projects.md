# Sitting 43: project mode

First sitting of the demo row (planned 45–49, now 43–47). Done in one session with 44–47. The row is split as:

| Sitting | Work |
| --- | --- |
| 43 | Project mode: `aether.toml`, `src/main.ae`, commands without a file, `aether new` |
| 44 | Polished rejections on the real demo, and `aether explain` |
| 45 | `aether sim` traces: text and a Perfetto timeline |
| 46 | README and quickstart |
| 47 | The demo script, its talk track, and a test that runs it |

## Done

- **`compiler/aether/src/project.rs`:**
  - Finds the nearest `aether.toml` from the current directory upwards.
  - Reads a small part of it: `[package] name`, required, plus `version` and `edition`. `[target]` keys must be what M1 supports (`realtime`, `host`, `SimSat`).
  - Other keys and sections, which the guide describes for later milestones, get a warning and are ignored.
  - It's a hand-written reader for this subset of TOML, not a TOML library.
- **`check`, `report`, `build` and `sim` without a file** use the project's `src/main.ae`. In a project, `build` writes `target/host/debug/<name>` and prints `Built <path>`. That's quieter than the guide's `Compiling …` and `Finished …`, but says where the program is.
- **`aether new <name>`** writes the guide's heartbeat program in a system named after the project (`hello_sat` gives `HelloSat`), with a `.gitignore` for `target/`.
- **The demo is a project:** `examples/obc/aether.toml`, with `.gitignore`.
- **Tests:** manifest reading (unit tests), and `projects_work_without_a_file`, which runs `new`, then `check` from the root and from `src/`, then `build`, `sim`, a duplicate `new`, and `check` outside any project.

**Not done:** `aether test` and the guide's other manifest sections. Build output isn't cached: `sim` always builds.
