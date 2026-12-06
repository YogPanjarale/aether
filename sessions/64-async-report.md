# Sitting 64: frames in the memory report, and the docs

**Done when:** `report memory` shows what async tasks keep while they wait, and the docs describe async code as built.

## Done

- **Memory report:**
  - Each async task's frame is static memory: an `async frame` row, measured by the backend.
  - The static budget (`E0505`) counts frames when `aether report memory` and `aether build` check after code generation; `stack_check` does both checks now.
  - On the beacon: the listener's frame is 72 B, the blinker's 32 B.
- **SPEC:**
  - Appendix D.1 now has the `E0504` rule for web pages.
  - New D.3, "Not yet".
  - New D.4: async functions and tasks, covering syntax, what can be awaited, the state machine, frames and running.
  - Section 14 lists `E0208`–`E0210`.
- **Elsewhere:** PLAN's check-in for 60–64, and the guide's diagnostics index.

**Totals:** 347 compiler tests and 8 runtime tests pass. Clippy is clean on the host, on `thumbv6m-none-eabi` (rp2040) and on `wasm32-unknown-unknown` (browser). fmt is clean.

**Left for later in M2 or after:**
- `select` and `with_timeout`; `send(x).await` on `block` channels.
- Async tasks in `@profile(realtime)`: the guide's executor at `priority background`.
- **Precision:** a loop counts as waiting if an `.await` appears anywhere in it, even on a path not always taken.
- **Wasm stack:** frames are static, but the wasm stack (64 KiB) still isn't compared with measured stacks.

**Next:** `extern "js"`, `@export(js)` and the generated JavaScript glue (65–68).
