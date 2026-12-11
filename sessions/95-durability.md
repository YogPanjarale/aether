# Sittings 95–96: durability as a type

M3's files row, sittings 2 and 3 of 3 (the split is in `sessions/94-files.md`). The owner allowed sittings to be merged to cut the number of commits, so both are done here, with one brief.

**Goal:** a program can't acknowledge a write before it's durable, unless it writes down why. That trade-off is listed in a report.

**Done when:**
- passing a `Pending` where a `Durable` is needed is `E1505`;
- `aether report assumptions` lists every write counted as durable by policy;
- an example keeps data and acknowledges it only once synced, on the simulator and on Linux.

## Done

- **Sitting 95: `Pending` and `Durable`** (SPEC E.15), in `io.fs`:
  - **The tokens:** `file.append(bytes)` and `append_str(text)` give a `Pending`, and `pending.sync()` gives a `Durable` (`fsync`). There's also `file.sync()`, with `end()` on both tokens and `synced()` on `Durable`.
  - **No forging:** the fields are private to the module, so a `Durable` can't be built by hand (`E0114`).
  - **`E1505`:** "cannot acknowledge a write that is not yet durable", when a `Pending` is passed where a `Durable` is expected. It's a special case in the type checker's mismatch report, for exactly `io.fs`'s two types, and `aether explain E1505` covers it.
- **Sitting 96: policies and the report:**
  - **`fs.Durable.by_policy(pending, policy)`** counts a write as durable without a sync, with `Policy.EverySecond` or `Policy.Expendable`.
  - **`aether report assumptions`** (with or without a file, as the other reports) lists each `by_policy` call in source order. The type checker's record of `T.f()` calls finds them.
  - **`//@ report: assumptions`** in UI tests.
  - **The example, `examples/native/store`:** readings from a periodic task are appended by an async task, synced and acknowledged in fives.
    - A second run carries on from the readings already stored.
    - A trace goes to a second file by policy (`Expendable`), which the report lists.
- **Also:** `E1203` no longer fires in a file with no system, as `E1202` doesn't. Before, checking a helper file on its own that imported `io.fs` failed with "profile none".
- **Tests:**
  - **UI tests:**
    - `native/e1505`;
    - `native/forge-durable` (`E0114`);
    - `native/report-assumptions`: two by policy and one synced, which isn't listed;
    - `native/report-assumptions-none`.
  - **Build test:** `the_store_example_acknowledges_only_durable_readings` runs the example twice on the simulator in a temporary directory, checking its lines and the file's size. It then builds it for Linux and runs it from a fresh start.
  - **Totals:** 440 tests pass. fmt and clippy are clean for the host, wasm32, the RP2040 and `os`.
- **Docs:**
  - SPEC: E.14, E.15, the command table and the error table.
  - The guide's `Durable.assume` became `Durable.by_policy`, in `performance/io.md` and `databases/kv-store.md`.
  - The `PLAN.md` check-in.

## Decided

- **`by_policy`, not the guide's `assume`.** `assume` is a keyword (contracts), and the owner settled in sitting 9 that keywords are never names. The guide's text "produces a durable token by policy" gave the new name.
- **`E1505` is a special case of the type mismatch,** not a new analysis. The types already keep a `Pending` from becoming a `Durable`; the error code only needs a clearer message at the place it shows up.
- **The report finds `by_policy` by its definition,** not its name, so a user function called `by_policy` isn't listed.
- **`Pending` and `Durable` are `Copy`.** Syncing a write twice does no harm, and acknowledging twice is the caller's business.

## Not done

- **`group_commit`** (one sync for many writers), and durability on flash for `realtime` programs.
- **More in the report:** `aether report assumptions` lists only durability so far. Developer-written `@wcet` values are assumptions too and could join it.
- **The guide wasn't rebuilt** after the two text changes.
