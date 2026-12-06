# Sitting 58: the `wasm-browser` profile

M2's first sitting. The owner moved on from the board, which is still waiting for one flash (see 57).

**Done when:** `@profile(wasm_browser)` is accepted, and the compiler rejects what a web page can't do.

## Done

- **`aether_types::attrs::Profile`:** `Realtime` and `WasmBrowser`, read from `@profile(...)`. `program_profile` gives a program's profile.
  - All systems in a program share one profile (`E0115`), since a program is built for one target.
- **Decided: tasks before async.** Until async tasks arrive (60–64), a web page's tasks are M1's periodic and channel-released tasks, run on the browser's event loop. They have no priorities or deadlines.
- **New rules** (SPEC Appendix D.1):
  - `E0406`: `priority`, `deadline` or `@wcet` in a web page. It's a new code, added to the guide's index.
  - `E0403`: `block`, bounded or not, or `hw`, in a task or anything it calls. The guide's message, pointing at the operation or the call in the task; a `send` on a `block` channel keeps the channel note and the `try_send` help.
  - `E0110`: `import boards.X` in a web page.
- **Effects:** the summary now remembers the first blocking operation, bounded or not, and the call in the current body that reaches it, for `E0403`.
- **Real-time analyses skip browser systems:** `E0402`, `E0504` and `E0603`. `report schedule` says "not applicable"; both reports name the profile.
- **Explanations** for `E0110`, `E0403` and `E0406` in `aether explain`.
- **Tests:** `tests/ui/browser/`, with a program that checks, real-time clauses, waiting, a board import, and mixed profiles.

**Left:**
- A loop without a bound in a web page isn't an error, though it freezes the page. Worth a warning once async tasks give a better alternative.
- `alloc` (pools) is allowed; the guide gives web pages heaps later.
