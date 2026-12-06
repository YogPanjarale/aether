# Sitting 35: stack sizes

Seventh sitting of the LLVM row (split in `sessions/29-llvm-functions.md`). Sittings 35–37 were done in one session.

**Goal:** the memory report's stack line becomes a table measured from the compiled code, and `E0501` fires when the stacks are over budget (SPEC 10.1, 12.4).

**Done when:**

- **The backend reports** each function's stack use.
- **`aether report memory`** prints a stack table per task.
- **`E0501`** fires for a system over `@budget(stack = …)`, with a test.

## Done

**Built:**

- **Frame sizes from LLVM** (`aether_llvm/src/stack.rs`). inkwell can't ask for LLVM's stack-size section, so:
  - every defined function gets `"warn-stack-size"="0"`;
  - while the object file is written, a diagnostic handler on the context (through `llvm-sys`, the C API under inkwell) collects LLVM's "stack frame size (N) exceeds limit (0) in function 'f'" warnings.
  - Functions with no frame give no warning and count as 0.
- **Stack use per call:**
  - A call uses 8 bytes of return address, plus the callee's frame, plus the deepest call it makes, following the call graph of the LLVM module after optimisation.
  - Calls into the runtime count as nothing: its frames are Rust's and aren't measured.
  - A cycle would be a compiler bug, reported as one.
- **The backend interface:** `Output.frames` became `Output.stacks`, the stack a call to each AIR function uses. `backend::task_stacks` turns these into one figure per task: the largest of its setup, init and body.
- **`aether_llvm::stack_sizes(module, opt)`** measures without writing files.
- **The memory report:**
  - `aether report memory` compiles the debug build in memory and prints a stack table: one row per task, a total with the budget, and a line saying it's the debug build and leaves out the runtime's frames.
  - Without stacks (in the library tests) it keeps the old line.
- **`E0501`:**
  - `aether_analysis::stack_check`, in the same form as `E0502`: labelled at the task with the largest stack, a note listing every task, and help.
  - `aether build` checks it for the build it makes (and removes the executable if it fails), and `aether report memory` for the debug build. `aether check` still doesn't measure stacks (SPEC 11).
- **`//@ build-fail`**, a new UI test mode for errors found after code generation: `aether build --no-link` must exit 1, and its output is compared.
- **`E0503` (recursion)** wasn't checked anywhere, though SPEC 3.6 requires it, and without it stacks have no bound. Now the effect analysis reports it where a call closes a cycle in the call graph: direct, through other functions, or through methods. The note shows the cycle.

**Tests:**

- `stacks_follow_the_deepest_call_path` (debug and release);
- `the_stack_table_lists_each_task` and `e0501_names_the_largest_task` in `aether_analysis`;
- `tests/ui/memory/stack-over-budget.ae` (`build-fail`);
- `tests/ui/effects/recursion.ae`;
- `tests/ui/m1/report-memory.stdout`, re-blessed with its stack table. SPEC 12.4's example is updated to match.

**The demo's stacks** (debug build, this LLVM): `sample` 288 B, `health_check` 112 B, `build_telemetry` 944 B, `downlink` 192 B. That is 1.5 KiB of its 8 KiB budget.

**Decided:**

- **Report and build measure different builds.** The report measures the debug build, and `build` checks the build it makes. Release stacks were smaller in the tests here, but nothing guarantees that.
- **The runtime's frames are left out** and the report says so. Measuring them needs Rust's `-Z emit-stack-sizes` (nightly) or a hand-written bound. That belongs with the runtime row, or with hardware targets.
