# Sitting 135: channels between cores

The owner asked for channels between cores next. Sitting 134 gave native programs a loop per core, as processes that share nothing, so the cores had no way to talk. The guide's key-value store shards its keys by core and forwards requests through `PerCore` channels (`databases/kv-store.md`).

**Done when:** tasks on different cores can send each other plain data through `PerCore<Channel<...>>`, they know their core's number, the SPEC says how, and tests cover it on Linux and the simulator.

## The design

- `channel hops: PerCore<Channel<T, capacity = N, overflow = reject>>` in a system with an executor, with `hops.of(i)` and `hops.mine()` giving a core's channel, used through `tx` and `rx` as any other.
- `cores.id()` and `cores.count()` on the executor. The guide writes `core.id()`, but `core` is already the standard library's root.
- Items are plain data, copied between processes. No `overflow = block` yet.
- The runtime maps shared memory before the fork, with a record per core per channel (a lock word, the channel, its buffer), and an `eventfd` per core to wake the receiving core's loop.

## Done

- **The language (SPEC E.21):**
  - `PerCore<Channel<...>>`;
  - `of(i)` (a `ContractFault` from the core count on), `mine()` and `count()`;
  - `cores.id()` and `cores.count()`.
  - `E0407` now also covers: `PerCore` of a non-channel, `PerCore` without an executor, `overflow = block`, and items that hold references, heap values, pool slots or function values (in the storage analysis). A plain channel beside an executor now gets help to use `PerCore`. `aether explain E0407` says all of this.
- **The compiler:**
  - `Ty::PerCore` and `Ty::Executor`; the executor's name is now declared (`LocalKind::Executor`).
  - In AIR: `System::core_channels` and the built-ins `CoreChannel` (a handle from the runtime), `CoreSend`, `CoreTrySend`, `CoreTryRecv`, `CoreRecv`, `CoreId` and `CoreCount`. `of(i)` checks `i` against the count first.
  - LLVM emits the per-core channels' template records (channel emission is now one helper) and a pointer to them, with their count, in the system record.
- **A parser fix:** a type ending in `>>` at the end of a line swallowed the line break, so the next line ran on into it. Two fixes:
  - the generic-argument loop checks for a pending `>` before peeking;
  - while that `>` is pending, the bracket outside the closed list decides whether newlines count.

  A test in `aether_syntax/tests/systems.rs` covers it.
- **The runtime:**
  - `cores.rs` maps the shared records and makes the `eventfd`s before forking.
  - Sends and receives take a spinlock in the record. A send to another core writes to its `eventfd`, which the loop watches.
  - A core with a task waiting on a channel keeps waiting even when nothing else is scheduled.
  - The `aether_rt_core_*` functions exist for Linux and the simulator only. With one core, a `PerCore` channel is its template, an ordinary channel.
- **Tests:**
  - `tests/ui/native/core-channels.ae`: a ring of three cores, run on Linux by a build test, with the simulator's output recorded.
  - `core-channels-bounds.ae` (`ContractFault`), `core-channel-errors.ae` and `core-channel-items.ae`.
  - A stress run by hand, not in the repository: two cores each sent 0 to 19,999 to a third through a channel of 256. The total was exact, 399,980,000, and the 40,000 messages took about 32 ms.
  - Full suite: 571 passed; fmt and clippy are clean for every runtime.
- **The web demo's recording:** the system record's two new fields add about 0.1 KiB of gzip to the browser module (19.8 → 19.9 KiB), so `examples/web/demo.expected` was re-recorded. No doc quotes the number.
- **Left:**
  - `overflow = block` with an awaited send, so a sender waits for room instead of retrying;
  - replies to the task that sent a request, which the sharded key-value server needs;
  - `kv` at many connections, sharded by key;
  - channels between cores in the memory report.

  No new benchmark this sitting: the guide's sharded store needs replies routed first.
