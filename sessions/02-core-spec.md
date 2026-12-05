# Sittings 2–3: core spec and error rendering

**Goal:** a short, precise `SPEC.md` for the M1 subset of Aether, so the front end (sittings 4–10) builds against a fixed target rather than the whole guide.

**Done when:**

- `SPEC.md` covers what's listed below, and the owner has agreed it (stop and ask).
- Each of the four M1 rejections and the two reports has an example `.ae` test in `tests/ui/`, with the expected diagnostic written by hand. Mark them as known failures until the checks exist (see the note below).
- `aether_diag` renders those diagnostics: multiple labels, secondary spans and `help:` lines as the examples need. Its unit tests pass.

## Read first

`PLAN.md` (M1), then the guide chapters the satellite demo uses, under `docs/src/`. Take the M1 subset from the guide. Don't invent new features: if the guide is unclear or contradicts itself, write the question down in `SPEC.md` under "Open questions" and ask.

## What `SPEC.md` covers (M1 only)

- **Lexical:** comments, identifiers, keywords, integer and float literals, literals with units (`3.3 V`, `10 ms`), strings.
- **Items:** `fn`, `struct`, `enum`, `system`, `task`, `device`, `board`, `packet`, constants.
- **Statements and expressions:** `let`, assignment, `if`, `match`, bounded loops, calls, field access, `?`.
- **Types:** integers, floats, `bool`, unit-carrying numbers, range types, `Vec<T, N>`, `Channel<T, N>`, `Option`, `Result`.
- **Profiles:** `@profile(realtime)` and what it forbids (unbounded loops, blocking calls, allocation).
- **Ownership:** moves, lexical borrows, a peripheral `owns` declaration.
- **The four rejections, with exact error codes:** two tasks owning one peripheral; an unbounded loop or blocking call in a real-time task; adding Celsius to Volts; a task set that misses its deadlines.
- **The two reports:** `aether report memory` and `aether report schedule`, with their output formats.

## Note on expected-failure tests

The runner has no "known failure" mode yet. Add `//@ known-bug: <sitting>`: the test runs, a mismatch is reported as "ignored, known bug", and an unexpected pass is an error, so these get promoted when the checks land.

## Done

Sittings 2 and 3 were done in one session. **The spec still needs the owner's sign-off.** The "Done when" asks for agreement, so sitting 4 shouldn't start until it's given.

**Decided with the owner before drafting:**

- **Rejections:** the plan's four (`E0702`, `E0504`/`E0402`, `E0203`, `E0603`), plus `E0301` and `E0602`, which come almost free with move and type checking. The guide's onboard-computer chapter was updated to match.
- **Demo program:** cut to the roadmap's "minimum demo". No closures, iterators, user generics, `async` or `shared`; modes and `supervise` only if the M1 buffer allows.
- **Diagnostics:** the guide's layout, but labels on the same line are drawn on separate rows rather than joined with connectors.

**Built:**

- **`SPEC.md`:** the M1 language. It covers:
  - lexical rules (including quantity literals and when newlines matter), items, types, units with affine temperatures, and range types with interval reasoning;
  - statements, patterns, systems, channels, pools, effects and context rules, faults, ownership, and `owns`;
  - the memory and schedule analyses, the CLI, and the exact output formats;
  - every difference from the guide (section 13), the new diagnostic codes (section 14) and open questions (section 15).
- **`examples/obc/`:** the M1 demo program, written against the spec.
- **`tests/ui/m1/`:** 10 tests with hand-written expected output:
  - the six rejections (`E0203` twice: Celsius + Volt, and Celsius + Celsius);
  - both reports.

  All are marked `//@ known-bug: <sittings>`.
- **Test runner:**
  - `//@ known-bug: <when>`: a mismatch is reported as ignored, a match fails so the line gets removed, and `BLESS=1` never touches these files. I checked that by hashing the files before and after a bless.
  - `//@ report: memory | schedule`.
- **`aether_diag` renderer:** rewritten to SPEC 12.1. It has primary and secondary labels on any lines, `...` for gaps, the middle line shown when two lines are 2 apart, `note:` and `help:` at column 0 with multi-line indentation, and `render_all`.
- **`compiler/aether_diag/tests/m1_examples.rs`:** rebuilds each of the eight hand-written diagnostics with the renderer, finding columns by searching the source, and requires an exact match. All eight match.
- **CLI:** `aether report memory|schedule <file>` exists as a stub.
- **Guide:** `example/onboard-computer.md` now shows the agreed rejections, with line numbers checked against its listing, and notes that M1 builds a cut-down version. The guide builds (62 pages), and the new cross-links resolve.

**Left for the owner:**

- Read `SPEC.md` and agree it or ask for changes, especially sections 13 to 15.
- Answer the three open questions in section 15: the `ArithmeticFault` name, the `fault_log.count()` API, and the report formats against the guide.
- After agreement, add the new codes from section 14 to `docs/src/appendix/diagnostics.md`. That's deliberately not done yet.

**Time:** one session for the two planned sittings.
