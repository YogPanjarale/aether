# Sitting 62: async code in LLVM

**Done when:** async functions compile to poll functions over their frames.

## Done

- **Frames:** each async function's frame is a named struct `frame.<name>`: `{ i32 state, frame locals... }`.
  - The structs are made opaque first, then given bodies, callees before callers, so frames nest.
  - A frame that contains itself is reported as an internal error (`E0210` prevents it).
- **Poll functions:** an async function is `i8 f(ptr frame)`, which returns 0 when it has returned, 1 when it's suspended, and 2 when it raised.
  - **Entry:** it switches on the state to `bb0` or a resume block.
  - **Locals:** frame locals are fields of the frame; the others are stack slots of the poll.
  - **Exits:** `return` gives 0, a raise 2, and `suspend` stores the state and gives 1.
- **Start and poll calls:**
  - `start` writes the arguments into the callee's frame and sets state 0.
  - `poll` calls the callee and switches on the result. Ready copies the callee's `_0` into `Some`; pending writes `None`; raised goes to the unwind edge.
- **Built-ins:** `wait_until` calls `aether_rt_wait_until(until) -> u8`, and `recv` calls `aether_rt_recv(ch, out) -> u8`.
- **Async tasks:** the task table's `body` points at a start function, and a new last field `poll` at a poll function. Both are made per task and reach its frame, a static, directly. `release = 2` marks an async task.
- **Frame sizes:** `Output.frames` and `stack_sizes` give each frame's size (`td.get_abi_size`). `backend::task_frames` maps them to tasks.
