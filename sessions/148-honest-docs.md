# Sitting 148: honest docs

**The goal:** a research review found places where the docs oversell or are out of date. The roadmap page still read like the old proposal (three full-time engineers, "12–18 months solo" for a prototype that has since been built), the README's TODO list was partly done, and the performance table had no date. This sitting fixes those, and adds two guide pages that say plainly what the compiler catches and what it doesn't. Docs only: no compiler, `PLAN.md` or `SPEC.md` changes.

## Done

- **`docs/src/appendix/roadmap.md`, rewritten** ("Roadmap" in `SUMMARY.md`, was "Implementation roadmap and estimate"):
  - how it was built: planned as a team effort, built by one person with Claude Code in sittings, 145 of them up to 0.0.1, with the M1, M2, M3 and after-M3 sitting ranges from `PLAN.md`;
  - what exists now, and what's next: D4, W2 onwards, native speed, then "Deferred until after M3";
  - the longer-term design items, with no estimates ("any estimate now would be a guess").
  - The person-week and engineer-year tables, the three-person plan and the risk table are gone. `databases/kv-store.md` linked to an anchor on the old page; it now links to the page.
- **`README.md`:**
  - The TODO list says v0.0.1 came from the release workflow. D4 is now the install script, a clean-machine test and a smaller compiler.
  - A line under the performance table says when the numbers were measured: 16–17 December 2026, last written to `bench/RESULTS.md` in `cb5aa19` (from `git log -- bench/RESULTS.md`), before musl. The numbers are unchanged.
  - "Safety checks" now says that checks the compiler proves can't fail are left out (SPEC 5.2 loop counters, 5.5 proven indices).
- **New page `docs/src/correctness/limits.md`, "What Aether checks, and what it can't":**
  - checked when compiling: units, conversions, range types, effects, peripherals, budgets and the schedule;
  - checked while running: overflow, bounds and deadlines, with how deadlines differ between the simulator, the board and Linux/Windows, and the cost of the per-iteration check;
  - where the checks stop: timing depends on the chip and `@wcet` is an input; lexical borrows; no `unsafe`; no contracts; Rust and JavaScript code isn't checked; logic errors.
  - Every claim cites a SPEC section.
- **New page `docs/src/correctness/accidents.md`:** Ariane 501, Mars Climate Orbiter, Patriot at Dhahran and the Boeing 787 GCU counter. Each has a summary, a primary-source link, and what Aether does, with its limits.
  - Mars Climate Orbiter uses the units from sitting 147: `100 lbf*s` converts, a bare number is E0201, and labelling it wrongly still compiles.
- **Every compiler output on the two pages is real.** It comes from the release compiler at `~/.cache/aether-target/release/aether` (0.0.1, built from recent main), run on native projects in `/tmp/aether-docs-148/`: `ariane` (E0205, then `try_from`/`clamp`), `patriot` (Duration vs Float32 sum), `gcu` (Int32 overflow with and without `on fault restart`, on `aether sim --for 60ms`; the native build prints the same with real times), `sat` (saturating `round()`) and `bounds` (`ContractFault`).
- **The guide builds:** `npm install && npm run build` built 79 pages. The links on the new and changed pages resolve.

## Decided

- No estimates for future work on the roadmap. The history says plainly that the team plan was replaced by sittings.
- The accidents page says in its opening that Aether wouldn't by itself have prevented any of them. Each section ends with what the check doesn't cover: saturation can hide Ariane's value; units only help where numbers keep them; Skeel's point that Patriot's real fault was converting the same time two ways; restarting is a design choice, and a wider counter is the better fix.
- The borrow error isn't quoted: its wording mentions "M1", which is being changed.

## Not done

- **Sources not read in full this sitting:**
  - The GAO PDF is a scan that couldn't be read here. The Patriot facts quoted (28 servicemen, tenths of a second, 24 bits, 100 hours, 0.34 s) were checked against Skeel's article, which summarises the GAO report. "February 1991" wasn't checked against either source.
  - The Ariane report and the Federal Register AD, through its API, were read. So were the passages of the Mars Climate Orbiter report that the page quotes, from the University of Glasgow's copy, since NASA's link no longer leads to it.
