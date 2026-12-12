# Sitting 107: generic methods and async functions

The language-features row, sitting 2 of about 13 (the split is in `sessions/106-generics.md`).

**Goal:** finish generic functions. Sitting 106 rejected generic methods and generic `async` functions, and hadn't tried a board or a web page.

**Done when:**
- generic methods and generic `async` functions check, build and run;
- a generic program builds for the Shrike-Lite and runs in a web page;
- the VS Code grammar is checked on `<T>`.

## Done

- **Generic methods:** both method paths in the checker (`x.m(...)` and `T.f(...)`) instantiate the signature at the call, like plain calls. AIR's instance queue now finds a method's declaration inside its `extend` block. Checked with `self`, `&var self` and an associated function.
- **Generic async functions:** an instance gets its async frame when it's reserved, so its callers await it. Each instance is lowered to its own state machine. Checked through two awaits deep (`chain<Str>` awaiting `later<Str>`).
- **Exports:** a generic `@export` is now `E0201` ("a function exported to JavaScript can't be generic"), with help to export one function per type. JavaScript can't choose `T`, so this is a rule, not a gap. The JavaScript boundary check no longer repeats it for each `T` in the signature.
- **Tests:**
  - **`tests/ui/run/generics.ae`:** now `native`, and also has generic methods and an async task awaiting a generic async function. It runs in the JIT and linked, as every `run-pass` test does.
  - **`tests/ui/types/generics.ae`:** checks the export error in place of the two cases now allowed.
  - **Board and browser:** `tests/ui/boards/generics.ae` (a generic method in a Shrike-Lite task) and `tests/ui/browser/generics.ae` (an async generic function in a page). Both are `check-pass`, and a new build test, `generic_functions_build_for_the_board_and_the_browser`, builds the first into a `.uf2` and runs the second in Node.
  - **VS Code:** `editors/vscode/tests/items.test.ae` checks that `T` in `fn pick<T>(left: Bool, a: T, b: T) -> T` is a type. It already highlighted that way, as a capitalised name. The grammar tests pass.
- **Docs:** SPEC F.1 (methods, async, every profile, exports). PLAN: the row is now ~13, and the check-in.

## Decided

- **Exported functions are never generic.** An export is one function with one signature for JavaScript. Wrappers per type cost one line each.

## Not done

- **Not on the board itself:** the Shrike-Lite program was built, not flashed.
- **Not in a report:** `report memory` and `report schedule` aren't looked at for generic instances. They're ordinary functions in AIR and object code, so the stack measurement includes them.
- **Next:** generic structs and enums (sitting 108), with their layouts per instance.
