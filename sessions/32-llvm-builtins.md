# Sitting 32: built-in operations

Fourth sitting of the LLVM row (split in `sessions/29-llvm-functions.md`). Sittings 32–34 were done in one session.

**Goal:** every built-in operation compiles, either inline or as a call into the runtime, so no program that passes `check` is refused by the backend.

**Done when:**

- **`Vec` and `Ring`** compile inline on SPEC 4's layouts, and their tests run in the JIT.
- **Channels, pools, peripherals, `log`, `clock` and `fault_log`** call runtime functions with fixed signatures.
- **`encode`** writes SPEC 3.10's bytes.
- **The check across every program** (demo and `tests/ui`) compiles built-ins for real rather than stubbing them.

## Done

**Built:**

- **The runtime interface:**
  - `aether_llvm::RUNTIME` lists every runtime function with a compact signature (`"bpp"`: returns `u8`, takes two pointers). `Codegen::runtime` declares them from it, with `zeroext` on `u8` and `u16` as Rust's C ABI expects.
  - Statuses are integers: 0 for success, `k` for the error enum's variant `k - 1`.
- **Raising now passes the variant:** `aether_rt_raise(kind, variant, value, size)`, so the runtime can print `SensorFault.Implausible` without knowing layouts.
- **Inline built-ins** (`builtin.rs`):
  - `Vec.new`, `push` (returns `Err(Full(x))` with `x` moved back when full), `len`, `get`, indexing.
  - `Ring.new`, `push_overwrite` (drops the oldest when full), `len`, indexing from the head.
  - `clamp`, `try_from` and `from_counts` moved here from `func.rs`.
- **Runtime calls:**
  - `send` and `try_send`: `reject` builds `Err(Full(x))` from the status.
  - `take` and `try_recv` write straight into the destination.
  - `pool.take(init)` writes `init` into the slot, or drops it and returns `None`.
  - Peripherals become handles (`adc1` is 1, `uart1` 2, `uart2` 3, `pa0`… 16…, `pb0`… 32…).
  - `Adc.read` writes the value into the `Ok` payload, and `Uart.write` passes the slice.
- **`log`:**
  - A line is `begin(level)`, pieces, then `end`.
  - Plain values go by type (`i64`, `u64`, `f32`, `f64`, `bool`, `char`, text).
  - Quantities are converted to `f64` and passed with their base unit's symbol. Durations go as nanoseconds.
  - `{x:?}` calls a function per type (`debug.rs`) that prints Rust-style: `Sample { ch: 3, ok: true }`, `Seen(…, -1)`, `Some(7)`, `(1, "two")`, `[1, 2, 3]`, `"obc"`, `Ok(())`.
- **`encode`** (`encode.rs`), a function per packet type:
  1. Checks the buffer size.
  2. Writes each field big-endian. Quantities are `llvm.roundeven(value / per)`, checked against the wire type's range; enums write their discriminant.
  3. Only then takes a sequence number from the runtime, writes the header, and appends the CRC from `aether_rt_crc16`.
- **AIR** records `kind = telecommand` on packets (`AdtKind::Packet::telecommand`), which sets the header's type bit.
- **`codegen_stubbed` is gone.** The check across every program now compiles real built-ins, and still passes on the demo and every `tests/ui` program that passes `check`.

**Found and fixed:** `}}` in a log format printed as `}}`; AIR lowering now unescapes it, as it already did `{{`. The AIR dump escapes `}` to match.

**Tests:**

- `vec_and_ring_operations_compile_inline` (JIT): pushing past capacity, `get` past the end, a ring keeping its newest three, oldest first.
- Every other built-in is covered by the `run-pass` tests of sitting 34, against the real runtime.
- `encode`'s bytes were checked against an independent Python implementation of the header, big-endian fields, half-even rounding and CRC-16/CCITT-FALSE, before being recorded in `tests/ui/run/encode.stdout`.

**Decided:**

- **Collections stay inline:** `Vec` and `Ring` are plain memory and need no runtime.
- **Quantities inside data types print as plain numbers** with `{x:?}`. AIR doesn't keep units inside structs, so `Reading { temp: 21.5, … }` has no `°C`. Top-level `{x}` of a quantity prints its unit as SPEC 9.4 says.
- `Instant` prints with `{x:?}` as nanoseconds.

**Left:** nothing for this sitting.
