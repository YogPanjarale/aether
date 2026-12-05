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
