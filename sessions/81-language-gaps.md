# Sitting 81 (buffer): array constants and float methods

**Goal:** close the two language gaps the Corridors game (sitting 78) ran into: it wrote its map as a `match` with one binary literal per row, because there were no array constants, and borrowed `sin` and `cos` from JavaScript.

**Done when:** a program can declare an array constant and use `sin`, `cos` and `sqrt` on the simulator, in a web page and for the RP2040, and Corridors uses both.

## Done

- **Array constants** (SPEC 3.2):
  - `const GAINS: [UInt8; 4] = [1, 2, 4, 8]` and `[x; n]`.
  - Elements can be numbers, quantities, `Bool`, `Char`, `Str`, or arrays of those (`[[UInt8; 2]; 2]`).
  - Indexing one with a constant index is itself a constant expression, so `const THIRD: UInt8 = GAINS[2]` works.
  - At run time a use builds the array like an array literal, so `GAINS[i]` and `for g in GAINS` work as on any array. AIR gets no new construct: it's an `Aggregate::Array` of constants.
  - **Mistakes:**
    - no written type is `E0131`, with help showing one;
    - a wrong length or element type is `E0201`;
    - an element that doesn't fit is `E0102`;
    - a constant index past the end is `E0801`. The guide defines this code, but M1 never emitted it; it now has an `aether explain` text;
    - an array constant used as a pattern is `E0190`.
- **Float methods** (SPEC 3.3): `x.abs()`, `x.sqrt()`, `x.sin()`, `x.cos()` on `Float32` and `Float64`, each returning the same type.
  - In AIR they are new unary operations; LLVM lowers them to `llvm.fabs`, `llvm.sqrt`, `llvm.sin` and `llvm.cos`.
  - **Simulator:** the host's math library.
  - **RP2040:** `sinf` and `cosf` link. They haven't been run on the board.
  - **Web pages:** the browser runtime defines `sin`, `cos`, `sinf` and `cosf` as calls to the loader's `Math.sin` and `Math.cos` (imports `aether.sin` and `aether.cos`). The generated loader includes them only when the program uses `sin` or `cos`, so other pages don't change by a byte.
    - **Why:** with the Rust math library's own versions, Corridors went from 20.2 to 23.3 KiB after gzip, mostly argument-reduction tables. `abs` and `sqrt` are WebAssembly instructions.
- **Corridors** uses both features:
  - `WALLS` and `PANELS` are array constants, indexed by `Coord = Size range 0..16`, so lookups need no bounds check.
  - `abs`, `sin` and `cos` are the new methods, and `screen.js` no longer lends `sin` and `cos`.
  - **Checked:**
    - the first frame renders pixel-identical to before in headless Chromium;
    - the existing browser test (walk, turn, walls drawn) passes;
    - the download is 20.1 KiB after gzip, down from 20.2.
- **Guide:** the Corridors section of "Try it in the browser" now describes the array map and the trig methods, instead of saying they're missing.

## Decided

- **Array constants are values, not statics.** Each use builds the array, as an array literal does. That needs nothing new in AIR or the backends. The cost is a copy at each use, which is small for Corridors' 16-entry tables. If a large table ever shows up in a size or timing report, it can become a read-only global then.
- **Methods, not functions:** `angle.sin()`, like the existing `round`, `floor` and `ceil`, so there is no new prelude name.
- **No `tan`, `atan2`, `exp` or `pow` yet.** They would go the same way when a program needs them.

## Not done

- Array constants as patterns.
- `sin` and `cos` on the board itself.
- Other math functions.

**Totals:** 386 tests pass, two of them new: the run test `tests/ui/run/const-arrays.ae` and the error test `tests/ui/types/const-arrays.ae`. The type checker's number test now checks the new methods. fmt and clippy are clean for the host, wasm32 and the RP2040. The guide builds with all six demos.
