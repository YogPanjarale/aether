# Sitting 136: reply slots

Sitting 135 gave the cores channels, but a request sent to another core had no way back to the task that sent it. A sharded server needs that: a connection's task asks the core owning a key, and waits for that core's answer. The guide's key-value store writes it `req.reply.send(...)` (`databases/kv-store.md`).

**Done when:** a task can send a request carrying something that names it, the core handling it can answer, and the task waits for that answer, on Linux and the simulator, with SPEC and tests.

## The design

- `channel answers: PerCore<Replies<T, slots = N>>`: `N` slots on each core.
- `answers.reserve()` gives a ticket, a `UInt64`: plain data, so it travels inside a request between processes.
- `answers.answer(ticket, value)` works from any core, and `answers.wait(ticket).await` works on the core that reserved the slot.
- A ticket packs the core, a 24-bit slot number and a 24-bit count of the slot's reservations, so a ticket for an earlier reservation is refused.
- Each slot is a channel of one item. A task waiting on a slot waits as on a channel, and sitting 135's wake-ups (an `eventfd` per core) carry over unchanged.
- I considered a ticket type of its own, `Ticket<T>`, which would catch mixing tickets up at compile time. I chose a `UInt64`, which the runtime checks, because it keeps the change to one new type. A type of its own could come later.

## Done

- **The language (SPEC E.22):**
  - `PerCore<Replies<T, slots = N>>`, with `reserve() -> UInt64?`, `answer(ticket, value) -> Bool`, `wait(ticket).await -> T` and `count()`.
  - `wait` on a ticket that isn't a reserved slot of this core's is a `ContractFault`; `answer` on a stale ticket gives `false`.
  - New errors:
    - `E0407` for `Replies` outside `PerCore`;
    - the existing `E0407` errors (no executor, answers that aren't plain data) now cover reply slots too;
    - `E0102` for 0 slots or more than 1048576;
    - `E0209` for a `wait` that isn't awaited.
  - The no-executor message now reads "`x` is per core, but the system has no executor", and its help fits reply slots. A bare `Replies` no longer also gets the "can't have a channel" error.
- **The compiler:**
  - `Ty::Replies`; AIR `System::replies` and the built-ins `ReplyReserve`, `ReplyAnswer`, `ReplyOwns` (the check before a wait) and `ReplyWait`.
  - LLVM puts reply templates after the per-core channels in the same table, with overflow code 3 and no buffer.
- **The runtime:**
  - `replies.rs`, for Linux and the simulator: slots in shared memory mapped before the fork on several cores, or in the process's own memory on one.
  - Each slot has a spinlock, a reservation count and an in-use flag.
  - `cores.rs` gained `map_shared` and `wake`, which the channels between cores now use too.
- **Tests:**
  - `tests/ui/native/replies.ae`: a store sharded across three cores, run on Linux by `native_replies_join_cores`, with the simulator's output recorded. Every core's client gets 8555, the sum of the squares of 0 to 29.
  - `replies-slots.ae`, `replies-ticket.ae` and `replies-errors.ae`; `core-channel-errors.ae` and `core-channel-items.ae` gained reply cases.
  - Full suite: 576 passed. fmt and clippy are clean for the compiler and for the Linux, browser and simulator runtimes.
- **Measured by hand** (scratch programs, not in the repository):
  - 100,000 asks from one core to another, one at a time, took 12.4 s on WSL2, 124 µs a round trip.
  - A C program passing a counter between two processes with `eventfd` and `epoll` took 107 µs a round trip on the same machine. So most of the time is the operating system waking each side, not the slots.
- **Left:**
  - A slot whose task ends between `reserve` and `wait` (a fault, say) stays out.
  - A wait with a time limit.
  - A ticket type of its own.
  - Spinning briefly before sleeping, to cut the wake-up cost.
  - The sharded `kv` benchmark at many connections, which this sitting makes possible.
