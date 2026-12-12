# Sitting 99: debugging in gdb

M3's debug information row, sitting 2 of 3 (sitting 98 is `sessions/98-debug-info.md`).

**Goal:** a native program can be debugged in gdb at the level of Aether source.

**Done when:**
- gdb breaks in an Aether function, steps, and prints its variables, including structs, slices and enums;
- shadowed names resolve to the binding in scope;
- a test checks it.

## Done

- **gdb:** installed with Homebrew, with the owner's leave (it needs no `sudo`). Version 18.1.
- **Lexical blocks:** AIR records a scope for each source block (`Loc::scope`, `Function::scopes`, `Fb::enter_block`), and each local the scope it was declared in. The backend makes a `DILexicalBlock` per scope.
  - **Locations:** instruction locations use the block's scope.
  - **The catch:** LLVM files a stack variable under the scope of its declare record's location, not the variable's own scope. So each declare now gets a location in the variable's block. Until then, both `x`s of a shadowed name showed in the function's scope, and the outer one won.
- **Each variable's own line** (`LocalDecl::loc`), rather than the function's.
- **Pointer parameters:** a parameter passed by pointer (structs, `Option`, larger values) had only its register, which gdb reported as `<optimized out>` once reused. The pointer is now kept in a stack slot, and the variable is described through it (`DW_OP_deref`).
- **Test:** `gdb_shows_aether_source_and_values`, which is skipped where gdb isn't installed. It checks:
  - `debug_info.greet (n=20)` at line 10, and stepping to `print twice` → 40;
  - the backtrace through `debug_info.Hello.main.body`;
  - `first (r=..., xs=..., o=...)`, `r` printing `{temp = 21.5, count = 3}`, `*xs.ptr@xs.len` printing `{4, 5, 6}`, and `o` printing its `Some` payload;
  - in `shadow`, the inner `x` (50) at a line inside the block.
- **VS Code:** `"breakpoints": [{ "language": "aether" }]` in the extension, so the gutter takes breakpoints in `.ae` files. The extension README has a Debugging section with a `cppdbg` launch configuration and a build task. The extension's own tests pass (7). The packaged `aether.vsix` wasn't rebuilt.
- **Docs:** SPEC E.17 (variables, tests, VS Code), the PLAN check-in, and the row is now 2 sittings, with the buffer at 10.

## Decided

- **gdb through Microsoft's C/C++ extension** for VS Code, rather than a debug adapter of our own: DWARF as C is what it reads.
- **The row closes here.** What's left (lldb, trying VS Code by hand, release builds with `-g`) is small, and isn't needed by the demo.

## Not done

- **lldb:** not installed, so not checked.
- **The launch configuration** hasn't been tried in VS Code itself, only gdb on the command line, which is what it drives.
- **`aether.vsix`** isn't rebuilt with the breakpoints entry.
- **Debug information in optimised builds.**
