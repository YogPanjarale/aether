# Sitting 67: calling Aether from JavaScript

**Goal:** a page calls `@export(js)` functions, including from a module with no system.

**Done when:** in Node, exported functions take and return numbers, `bigint`, booleans, strings and arrays, and a fault comes back as a thrown error.

## Done

- **Entry points:** each export `f` gets `js.f`, exported under that name, with the JS ABI. A string result goes through an 8-byte area the caller passes.
- **Runtime (`browser.rs`):**
  - a 64 KiB scratch area for arguments (`aether_js_alloc`);
  - `aether_js_enter` and `aether_js_leave` around each call. They save the scratch mark and the running task, so a task can call JavaScript that calls an export, up to 16 deep;
  - `aether_rt_js_raised` keeps the fault's name for `aether_js_fault` and `aether_js_fault_text`.
- **Log lines** from a call from JavaScript say `js` where the task name goes.
- **Loader:** exports a wrapper per export. It copies strings and arrays in, and frees them in `finally`. A raise is thrown as an `Error` named `AetherFault` whose message is the fault, such as `Bad.Negative`.
- **Web modules:** every browser program now has a program table, so faults are named even without a system (it said `fault 0` before). `main` and `aether_step` are always exported. Linking a program with no system needs an export.
- `fault_name` handles a missing program table.

**Decided:**
- A fault in an export is thrown, not logged or counted in `fault_log`, and doesn't stop the program: JavaScript called it, so JavaScript handles it.
- An exception thrown by an `extern "js"` function isn't caught. In a task it stops the program, since the next step is never scheduled.
