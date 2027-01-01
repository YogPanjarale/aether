# Sitting 147: units for forces

**The goal:** Aether's units stopped at electrical and kinematic ones. `5 kg` and `5 N` were rejected, and `MeterPerSecond / Duration` was `E0190`. So the Mars Climate Orbiter mistake (an impulse given in lbf·s where N·s was expected) couldn't even be written. This sitting adds mass, force, impulse, acceleration and pressure, and the arithmetic that relates them.

## Done

- **New quantities and symbols** (`aether_syntax/src/units.rs`, SPEC 2.4):

  | Quantity | Symbols |
  | --- | --- |
  | `Kilogram` | `g` 1e-3, `kg` 1 |
  | `Newton` | `N` 1, `kN` 1e3, `lbf` 4.4482216152605 |
  | `NewtonSecond` | `N*s` 1, `kN*s` 1e3, `lbf*s` 4.4482216152605 |
  | `MeterPerSecondSquared` | `m/s^2` 1 |
  | `Pascal` | `Pa` 1, `kPa` 1e3 |

- **Compound symbols:** the lexer's special case for `m/s` and `km/s` is now a table, `units::COMPOUND` (a word, then the rest: `/s`, `/s^2`, `*s`). The longest one that fits wins, and only when the symbol ends there: `5 N * s` is a multiplication, `5 N*speed` is newtons times `speed`, and `5 m/s^20` is `5 m/s ^ 20`.
- **Dimensions** (`aether_types/src/ops.rs`): the dimension vector has an eighth base dimension, mass. The products follow from the vectors, with no special cases:
  - `MeterPerSecond / Duration` is `MeterPerSecondSquared`, and `MeterPerSecondSquared * Duration` is `MeterPerSecond`;
  - `Kilogram * MeterPerSecondSquared` and `NewtonSecond / Duration` are `Newton`;
  - `Newton / Kilogram` is `MeterPerSecondSquared`;
  - `Newton * Duration` is `NewtonSecond`;
  - `NewtonSecond / Kilogram` is `MeterPerSecond`.
- **Printing:** `{x}` prints the symbol as it is written in a literal: `66000 N*s`, `4.4 m/s^2`, `0.25 kg`, `250000 Pa` (`aether_llvm/src/builtin.rs`, `ops::base_symbol`). No other codegen was needed, since quantities are already `Float32` scaled at the literal.
- **The prelude** knows the five type names (`aether_resolve/src/builtins.rs`, `aether_types/src/lower.rs`).
- **The rocket burn**, `tests/ui/run/rocket-burn.ae`: 500 kg, 2.2 kN for 30 s. It prints:

  ```text
  [160 ns] info t: impulse 66000 N*s, delta-v 132 m/s
  [250 ns] info t: acceleration 4.4 m/s^2, a * t = 132 m/s
  [280 ns] info t: force back 2200 N
  [310 ns] info t: small mass 0.25 kg
  [340 ns] info t: 1000 N*s + 100 lbf*s = 1444.822 N*s
  [370 ns] info t: tank pressure 250000 Pa
  [410 ns] info t: weight of the mass 4903.325 N
  ```

- **The mix-up**, `tests/ui/types/units-forces.ae`: adding a force to an impulse, passing an impulse where a force is expected, returning `thrust * burn` as a `Newton`, and `N * m` (an energy, which has no named quantity). The first error:

  ```text
  error[E0203]: cannot add `Newton` and `NewtonSecond`
    --> tests/ui/types/units-forces.ae:13:12
     |
  13 |     thrust + j
     |     ------ `Newton`
     |            ^
     |              - `NewtonSecond`
     |
  note: `Newton` is a force and `NewtonSecond` is an impulse; adding needs the same kind of quantity
  ```

  and passing an impulse to a `Newton` parameter is `error[E0201]: expected `Newton`, found `NewtonSecond``.
- **Tests:** lexer tests for every new symbol and for the compound edge cases, a unit test that every `COMPOUND` entry is a unit, and type-checker tests for each product above, `1000 N*s + 100 lbf*s` and the force-plus-impulse error. `tests/ui/parse/unknown-unit.ae` now uses `5 lb`, since `5 kg` is a unit.
- **Docs:** SPEC 2.4 (table and the compound-symbol rule), 5.3 (eight dimensions, the new named results) and 9.4 (printing); the guide's units page (table, and a short rocket example); the course's grammar appendix and its highlighter (`course/src/build.py`); the keywords appendix's example row; and the VS Code grammar and its literal tests (`5 kgf` is now the example of a non-unit).

## Decided

- **`N*s` and `m/s^2`, written without spaces,** because `m/s` already is: a unit word, an operator character and the rest, read as one token after a number. `*` is what the expression would be if spaces were added, so the symbol reads as the arithmetic it stands for. `m/s^2` uses the `^` that the E0190 note already uses for exponents (`m·s^-2`). `Ns` and `m/s2` were the alternatives; they read less like the physics.
- **Names follow the base unit,** as `Volt` and `MeterPerSecond` do: `Kilogram`, `Newton`, `NewtonSecond`, `MeterPerSecondSquared`, `Pascal`.
- **Mass is a new base dimension, not derived from voltage and current.** The existing system takes voltage and current as bases, so mechanical and electrical dimensions don't meet: `Newton * MeterPerSecond` is not `Watt`, and `Newton * Meter` is not `Watt * Duration`. Both are `E0190` today. Joining them would mean replacing voltage with mass as a base, which changes every electrical dimension and its notes; that wasn't worth it for this sitting.
- **`lbf` converts on the literal,** as `km` does. `100 lbf*s` is the `NewtonSecond` 444.82 N·s, so `1000 N*s + 100 lbf*s` is 1444.822 N·s: the same as `1 km + 5 m` giving 1005 m. There is no separate imperial quantity to mix with the SI one. Within a program the orbiter mistake can't happen, because the unit is in the literal. A raw number arriving from outside (a file, a packet) still has to be given its unit by the program, and that's where such a mistake could still be made.
- **No `lb` (pound mass), `psi`, `bar` or `t` (tonne).** `lbf` is the one that matters for the example. `5 lb` is the unknown-unit test now.

## Not done

- **Area and energy** (`m^2`, `J`, `N*m`) have no named quantity, so `Pascal * area` can't be written. Adding `SquareMeter` and `Joule` would be a small follow-up, but `Joule` raises the electrical-versus-mechanical question above.
- **Printing in a chosen unit:** `{x}` always uses the base unit (`2200 N`, not `2.2 kN`). That is how every quantity prints.
- **`to_int_in(kN)`:** the guide's `to_int_in` isn't in the compiler for any unit (`x.to_int_in(mV)` is `E0111` too), so the new units don't have it either.

## Checks

- `cargo fmt --check`, `cargo clippy --workspace --all-targets` (no warnings) and `cargo test --workspace --no-fail-fast`: 49 suites, 601 passed, 0 failed.
- Two failures seen on the way that aren't from this sitting: `native_programs_run_on_linux` failed once under load (the tally program exited 1 on the real clock) and passed when run again, alone and in the full run; and `a_native_program_builds_and_runs_on_windows` fails, instead of skipping, when the Windows runtime isn't built, because its skip test looked for "can't find the runtime" and the message says "can't find the Windows runtime library". The skip test now knows both messages.
