# Sitting 98: debug information

M3's debug information row, planned at 3 sittings (98–100): "Debug information, so native programs work in gdb, lldb and Visual Studio (types, locals and async frames all need describing)".

**Goal:** a debugger shows Aether source, functions and variables for a native program.

**Done when:**
- a debug build maps machine code to Aether files and lines;
- functions and variables are described, with Aether type names;
- async functions' locals can be found;
- it's checked automatically.

## Done

- **AIR source positions:** `aether_air::Loc` (file, line, column) on every statement (`Block::locs`) and terminator (`Block::term_loc`), and on each function (`Function::loc`). `Module::files` holds the file names.
  - **Where they're recorded:** the builder takes the position from each statement and expression it lowers, restoring the outer one afterwards (`Fb::at`). Functions, tasks and `par` bodies record where they're declared.
- **LLVM** (`aether_llvm/src/dwarf.rs`):
  - **The compile unit:** a compile unit as C, a file per source file, and module flags for the DWARF version.
  - **Functions:** a subprogram for each function with a source line.
  - **Locations:** each statement and terminator sets the builder's location.
  - **Variables:** `Fx::variables` describes each named local (parameters, `let`/`var`, `self`) with a declare record in the entry block.
  - **The inkwell problem:** inkwell's `insert_declare_at_end` treats the record LLVM 19+ returns as an instruction. Its debug assertion then failed depending on memory, so the code calls `LLVMDIBuilderInsertDeclareRecordAtEnd` directly.
- **Types:** `Codegen::di_type`, made once per type, under the names the source writes.
  - basic types for numbers, `Bool` and `Char`;
  - structs and packets by field name, tuples as `_0`, `_1`;
  - `Str`, slices, `List` and `Text` as `ptr`/`len`(/`cap`);
  - pointers for references and `Owned`;
  - enums, `Option` and `Result` as `{ tag: enumeration, payload: union of per-variant structs }`;
  - everything else from its LLVM layout.
- **Which builds:** debug builds for every target but web pages (`codegen_for(..., debug_info)`). Release builds and the public `codegen` used by the backend's tests have none.
- **Async frames:** these needed nothing special. LLVM keeps the frame pointer in a stack slot at `-O0` and describes frame locals through it (`DW_OP_fbreg +8, DW_OP_deref`).
- **Test:** `debug_builds_map_code_to_aether_source` builds `compiler/aether/tests/debug_info.ae`.
  - `llvm-symbolizer` maps `greet`'s address to `debug_info.greet` at its declaration, and a few bytes on to its first line.
  - `llvm-dwarfdump` shows variables typed `Int64`, `Reading`, `&[Int64]`, `Option<Int64>` and `UInt16`, and the members `temp`, `count`, `tag`, `payload`, `ptr` and `len`.
  - The program still runs.
  - A release build has nothing for Aether code.
- **Docs:** SPEC E.17, and a line in the `aether build` command row. PLAN has its check-in.

## Decided

- **DWARF language C:** gdb and lldb both read it fully, and Aether's names need no demangling.
- **Names as AIR gives them** (`main.greet`), the same as the symbol names.
- **No debug information for web pages:** the download budget is checked, and browsers read DWARF only through an extension.

## Not done

- **Checks in gdb and lldb themselves:** neither is installed (only `llvm-dwarfdump` and `llvm-symbolizer`, from Homebrew's LLVM). Installing one changes the machine outside this folder, so it waits for the owner. Once one is installed, sitting 99 adds a test that breaks in `greet`, prints `twice` and a struct, and steps.
- **Lexical scopes:** a shadowed name is listed once for each binding, all in the function's scope.
- **A VS Code launch configuration** for native programs.
- **Debug information in release builds.**
