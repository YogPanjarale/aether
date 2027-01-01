# Sitting 150: the guide against the compiler

**The goal:** an audit on 2027-01-01 found that the guide describes the whole design while many pages don't say so, and that some statements are false: "no hidden process exit", an unprovable index being a compile error, error codes the compiler doesn't have, and compiler output that was made up. Every page now says what version 0.0.1 has.

Three helper sessions did this, one per group of folders. Between them they ran several hundred small programs through the compiler, and read SPEC.md for the rest.

## Done

- **"Planned" callouts** near the top of every page that shows something unbuilt, naming what is and isn't built. Where nothing is built, they say so: contracts, schemas, services, parameters, macros, runtimes, `shared`, protocols, publish/subscribe, low-level code, apps and updates.
- **The error index** (`appendix/diagnostics.md`): 24 codes the compiler doesn't have are marked *Planned*, 4 missing ones are added (`E0213`, `E0407`, `E0506`, `E1203`), and 13 descriptions are corrected.
- **False statements fixed,** among them:
  - runtime faults aren't in signatures, and one without a handler stops the program;
  - an index that can't be proven gets a check at run time, not an error;
  - overflow faults in release builds too;
  - the runtime checks the deadline, not `@wcet`;
  - borrows are lexical, and recursion is always rejected;
  - `Watt * Duration`, data rates, absolute `Kelvin`, `Quantity<...>` and your own units aren't built;
  - SimSat has no SPI or CAN.
- **Made-up output replaced** with real runs, in the tour, the errors page, the onboard computer chapter and the reports page. Diagnostics shown for features that aren't built are still the design's wording.
- **README:** two benchmark notes that contradicted the rest are fixed: `conns` isn't single-threaded, and map lookups no longer call the runtime (sitting 132).

## Decided

- One callout per page, or per section where only that is unbuilt. Accurate pages get none. The design text stays: the guide is still the design reference.

## Found, for the owner

- **SPEC contradicts itself on systems:** section 1 says a program has exactly one `system`; the `@profile` row says all systems in a program share a profile. The compiler accepts two and runs both.
- **`send` on a `block` channel** is rejected in every kind of task, so only `try_send` is usable there.
- **SPEC F.5** shows a trait method with `uses io`, which the compiler rejects (`E0190`).
- **SPEC 8.1** says `p.take` gives `alloc(p)`; E.3 says it isn't tracked.

## Not done

- `networking/webassembly.md` and `targets/modular-builds.md` say images have no unwinding tables. That wasn't checked.
- Nothing tests the guide's programs, so they can drift again.
