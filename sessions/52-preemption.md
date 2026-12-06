# Sitting 52: preemption on the board

**Done when:** a high-priority task keeps its timing while a long low-priority task runs.

## Done

- **The scheduler** (`runtime/aether_rt/src/rp2040/sched.rs`):
  - **Release interrupt:** the timer's alarm 0 is set for the next release. Its interrupt, and any `send`, pend PendSV.
  - **Preempting:** PendSV has the lowest priority, so it runs only on the way back to a task. If a task of higher rank is released, it pushes a second exception frame that returns into `aether_preempt_entry`. That runs the released activations, then `svc`. The SVC handler drops its own frame and returns through the interrupted one.
  - **Checked by disassembly:** the vector table and the stacked PC (bit 0 clear).
- **Decided: one stack, not a stack per task** as PLAN said.
  - Activations run to completion at fixed ranks and never wait for a lower one, so nesting them on one stack is enough. RTIC and the stack resource policy do the same.
  - The memory report's total already sums every task's stack, which covers the deepest nesting.
  - No context switch code beyond the frame trick.
- **Shared state:** runtime operations on it hold preemption off with a lock count. That covers channels, pools, log lines (between `log_begin` and `log_end`) and CCSDS sequence counts. A preemption that comes due meanwhile runs at the unlock. The Cortex-M0+ has no atomic read-modify-write, so the count changes with interrupts masked.
- **`examples/shrike/preemption`:** a 10 ms task logs its worst lateness each second while a 300 ms busy task runs below it.

**Not run on hardware yet** (see 54). There's no emulator here: QEMU has no RP2040, and installing QEMU would change things outside the repository, which needs the owner's OK.

**Left:**
- A stack guard (the RP2040 has no MPU on the M0+; a canary or a guard word checked by the idle loop would do).
- The runtime's frames in `report memory`.
