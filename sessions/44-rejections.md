# Sitting 44: polished rejections and `aether explain`

## Done

- **Each rejection as a one-line edit to the real demo,** not just the minimal programs in `tests/ui/m1`. The four from PLAN (`E0702`, `E0402`, `E0203`, `E0603`) and three from the pitch deck (`E0301` use after send, `E0602` wrong message type, `E0502` pool over budget) all give one clear error, naming the line and suggesting a fix.
- **One polish, E0301 into a channel:** when the value can never be `Copy` (a pool slot), the error had a note but no help. It now says "the task that receives from `frames` owns it now; finish with `frame` before sending it".
- **`aether explain <code>`** (`compiler/aether/src/explain.rs`):
  - A title and a few lines for each of the 39 codes the compiler emits, plus `E0703` from SPEC 14.
  - The demo's seven codes have an example taken from the demo.
  - Tests check that every code in the compiler's sources is explained, that the table is sorted, and that lines fit in 76 columns.

**Decided:** diagnostics don't end with "try `aether explain`", as rustc's do. That would change every expected output for little gain, and the quickstart mentions `explain` instead.

**Not done:** the guide's diagnostics appendix still lists only the guide's codes. SPEC 14 says the new codes are added there once SPEC is agreed.
