# Reference card

<div class="refcard" markdown="1">

**A program**

```aether
import boards.SimSat
@profile(realtime)
@budget(stack = 8 KiB, pool = 16 KiB, static = 8 KiB)
system Obc {
    board = SimSat.take()
    channel q: Channel<T, capacity = 8, overflow = drop_oldest>
    pool frames: Pool<Frame, 32>
    @wcet(1 ms)
    task sample every 100 ms deadline 20 ms priority 3
        owns adc = board.adc1
        state n: UInt32 = 0
        on fault restart
    { ... }
    task respond on q.rx min_interval 50 ms { let x = q.rx.take() }
}
```

**Profiles:** `realtime` (simulator, boards), `native` (Linux; adds heaps, async, files, sockets, threads, cores), `wasm_browser` (pages; adds heaps, async, JS, DOM; no deadlines).

**Types:** `Int8`…`Int64`, `UInt8`…`UInt64`, `Int` = `Int32`, `Size`, `Float32` = `Float`, `Float64`, `Bool`, `Char`, `Str`, `[T; N]`, `(A, B)`, `T?`, `Result<T, E>`, `&T`, `&var T`, `&[T]`, `Vec<T, N>`, `Ring<T, N>`, `Owned<T>`, `Slot<dyn Tr, N>`; heaps: `List<T, in h>`, `Text`, `HashMap<K, V>`, `Box<T>`.

**Quantities:** `Volt` `Ampere` `Watt` `Celsius` `TempDelta` `Meter` `MeterPerSecond` `Hertz` `Radian` `Bytes` `Duration` (Int64 ns), `Instant`. `x.value_in(mV)`, `Volt.from_counts(raw, full_scale: 3.3 V, bits: 12)`.

**Conversions:** `as` only widens. `T.try_from(x)` → `Ok`/`Err(OutOfRange)`; `T.clamp(x)`; `f.round()`, `floor()`, `ceil()` → `Int`. Range types: `type P = UInt8 range 0..=100`.

**Control:** `if` / `match` are expressions; `match` must be exhaustive (`_` for integers). `for x in 0..n`, `for x in &xs`, `while c bound N` (gives `Bool`), `loop` only in async code that awaits. `if let`, `let ... else { return }`. No recursion.

**Data:** `struct`, `enum`, `extend T { fn m(&self) }`, `@derive(Copy, Eq, Debug, Hash, Default)`, `@repr(UInt8)`, generics `<T: Ord + Copy>`, `trait` / `impl`, `&dyn Tr`, closures `|x| x + k`, iterators `xs.iter().filter(...).count()`.

**Ownership:** non-`Copy` values move; one `&var` or many `&`; a `let` borrow lasts to the end of its block; no borrows returned.

**Channels:** `tx.send(x)` (`()`, `Result` for `reject`, waits for `block`), `try_send`, `rx.try_recv()`, `for x in rx.drain()`, `rx.take()` (sporadic task). One task per endpoint.

**Effects:** `uses hw, block(100 us), block, alloc(h), raise(F)`; required on `pub fn`.

**Faults:** `@fault enum F { X }`, `raise F.X`, `r.or_raise(F.X)`, `on fault restart | ignore`, `fault_log.count()`. Runtime: `ArithmeticFault`, `ContractFault`, `TimingFault`, `MemoryFault.Exhausted`.

**Packets:** `@ccsds(apid = 0x042, kind = telemetry) packet P { t: Celsius as Int16 per 0.01 degC }`; `p.encode(&var buf)`, `P.decode(&bytes)`, `P.WIRE_SIZE`.

**Async and threads:** `async task t { x.await }`, `async fn`, `sleep(d).await`, `rx.recv().await`, `TaskGroup<capacity = N>`, `par for x in &var xs`, `par { }`, `thread.scope(|s| s.spawn(|| ...))`, `executor cores: ThreadPerCore<cores = N>`, `PerCore<Channel<...>>`.

**Pages:** `extern "js" { fn f(x: Float64) uses io }`, `@export(js) pub fn`, `import web.dom`, `import net.ws`.

**Commands:** `aether check`, `sim [--for 2s] [--script s.sim] [--trace]`, `build [--release]`, `report memory | schedule | assumptions | size`, `explain E0603`, `fmt [--check]`, `new name`.

**Script lines:** `at 2 s adc1.ch0 ramp to 1.6 V over 4 s`, `at 5 s uart1 disconnect`, `at 7 s adc1 fail for 250 ms`, `at 2.5 s uart2 send SetMode op_mode=Safe`, `expect by 2 s frames 2`, `expect never deadline_miss`.

</div>
