# Sitting 146: errors without milestone names

**The goal:** a research review of how Aether comes across (2027-01-01) found that error messages show users the internal milestone name "M1" ("can't return a borrow in M1", "units in M1 are …"), which means nothing outside this repo, and that `5 kg` was reported as "expected end of line". Remove the milestone names from what users see, and make "not a unit" the headline.

## Done

- **About 35 messages reworded** in `aether_syntax`, `aether_resolve`, `aether_types` and `aether_analysis`, and two `aether explain` texts: "in M1" becomes "yet", "planned for a later version", or goes where the limit is permanent ("range types are for integers").
- **Stale help fixed:**
  - "there are no async tasks in M1" (they exist since M3) now says an `async task` already runs below every real-time task;
  - "networking is planned for M3" now points to `net.tcp`, `net.ws` and `net.ws_server`;
  - the generics help, which only fires on packets, now says generics work on functions, structs, enums and traits but not packets.
- **`5 kg`** now reads `error[E0101]: `kg` is not a unit`, labelled "not a unit", with "the units are …" as help. It only takes over where the statement should have ended: after `@ 1 rw` in a device the usual "expected an access mode" message stays (a test caught this). Elsewhere the old help line listing the units is gone.
- **Updated:** 16 `tests/ui` outputs (blessed and read), the unit tests quoting messages, seven recorded outputs in `course/examples/` (checked against the compiler), four sentences in the course chapters, and SPEC §2's note on unknown units.

## Decided

- SPEC and PLAN keep the milestone names: they're for this repo. Only text a user sees from the compiler, or reads in the course, changes.

## Left

- The guide and course still say "M1" in places describing history; fine for now.
