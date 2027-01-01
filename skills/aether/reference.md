# Aether reference

Detail for [SKILL.md](SKILL.md). The section numbers are those of `SPEC.md` in the Aether repository, which has the exact rules.

## Reserved words

None of these can be a name, even where the feature doesn't exist yet (2.2):

`and as assert assume async await board bound break bus channel comptime const continue device dyn else ensures enter enum extend extern false field fn for from if impl import in initial interrupt invariant let link loop match message mode not or otherwise owns packet par pool protocol pub quantity raise reg requires return schema select Self self service shared state static struct supervise system task test trait true type unit unsafe uses var where while`

## Patterns and control flow (6)

- `if` and `match` are expressions. `match` arms are separated by new lines (a trailing comma is allowed), and must cover every value (`E0207`); integers always need `_`.
- Patterns: literals, `a..=b`, `.Variant(x)`, `Some(x)`, `(a, b)`, `Point { x, .. }`, `p | q`, `p if cond`. There are no slice patterns.
- `if let`, `while let`, and `let Some(x) = e else { return }`, where the `else` must leave.
- Constants: `const N: UInt8 = 3`, and `comptime assert N < 10`. There are no `static` variables: use a task's `state`.
- Byte strings: `b"abc"` is a `[UInt8; 3]`.

## Collections with a fixed size (Appendix A)

| Type | Methods |
| --- | --- |
| `Vec<T, N>` | `Vec.new()`, `push(x)` gives `Result<(), Full<T>>`, `len()`, `get(i)` gives `T?` for `Copy` elements |
| `Ring<T, N>` | `Ring.new()`, `push_overwrite(x)` drops the oldest, `len()` |
| `[T; N]` | `[0; 64]`, `xs[i]`, `&xs[a..b]`, `len()` |

`Vec.new()` needs its type on the binding: `let v: Vec<UInt8, 8> = Vec.new()`.

`Str` holds string literals and has no methods: no `len`, no parsing, no slicing, no `+`. Work on bytes, `&[UInt8]`.

## Packets and pools (3.10, 7.3)

A `packet` is a struct with a wire format, here CCSDS with a header and a CRC:

```aether
@ccsds(apid = 0x042, kind = telemetry)
pub packet Housekeeping {
    op_mode: Mode as UInt8
    battery: Volt as UInt16 per 1 mV
    faults: UInt16
}
```

`hk.encode(&var buf)` gives `Result<Size, EncodeError>`, `Housekeeping.decode(&bytes)` gives `Result<Housekeeping, DecodeError>`, and `Housekeeping.WIRE_SIZE` is a constant. An enum field needs `@repr(UInt8)` on the enum.

A pool has a fixed number of slots. `take` gives an `Owned<T>?`, which can be sent through a channel; dropping it frees the slot:

```aether
        let Some(var frame) = frame_pool.take(Frame.empty()) else {
            dropped += 1
            return
        }
        frame.len = hk.encode(&var frame.bytes).or_raise(LinkFault.Encode)
        if let Err(Full(_)) = frames.tx.send(frame) {
            dropped += 1                        // frame has moved: don't use it here
        }
```

## SimSat and its simulator (11.1, 11.2, B.1)

| Peripheral | Methods |
| --- | --- |
| `board.adc1` | `read(ch)` gives `Result<UInt16, AdcError>`, `block(50 us)`; 12 bits, 3.3 V full scale, channels 0 to 18 |
| `board.uart1`, `board.uart2` | `write(&bytes)` gives `Result<(), UartError>` (`Busy`, `Disconnected`); `read(&var buf)` gives `Result<Size, UartError>`, 0 if nothing has come |
| `board.pins.pa0` … `pa15`, `pb0` … `pb15` | `into_output()`, then `set_high()`, `set_low()`, `toggle()` |

There's nothing else: no timers, PWM, I2C, SPI, or reading a pin.

`clock.now()` is an `Instant`; the difference of two is a `Duration`. `fault_log.count()` counts faults.

A script changes the inputs and states what should happen. `examples/satellite.sim`:

```text
at 0 s       adc1.ch0 = 1.975 V
at 300 ms    adc1.ch0 = 1.6 V
at 700 ms    adc1 fail for 150 ms
expect by 1 s   fault PowerFault.LowBattery
expect by 1 s   fault PowerFault.ReadFailed
expect never    deadline_miss
```

```text
$ aether sim --for 1s --script satellite.sim satellite.ae
[300.05 ms] fault watch: PowerFault.LowBattery, ignored
[400.05 ms] fault watch: PowerFault.LowBattery, ignored
[400.05 ms] info sample: sample 5: 3.206 V
[500.05 ms] fault watch: PowerFault.LowBattery, ignored
[600.05 ms] fault watch: PowerFault.LowBattery, ignored
[700.05 ms] fault sample: PowerFault.ReadFailed, restarting
[800.05 ms] fault sample: PowerFault.ReadFailed, restarting
[900.05 ms] fault watch: PowerFault.LowBattery, ignored
[1 s] finished · 0 deadline misses · 7 faults · 0 packets received · 0 writes refused as busy
expect line 4: met at 300.05 ms
expect line 5: met at 700.05 ms
expect line 6: met
```

Other events: `adc1.ch0 ramp to 1.6 V over 4 s`, `adc1 stuck for 300 ms`, `uart1 disconnect`, `uart1 reconnect`. Other expectations: `expect by 2 s frames 2`, `expect by 1 s log "text"`.

## The Shrike-Lite board (B.2)

`import boards.ShrikeLite`. Peripherals: `adc1` (channels 0 to 3 on GPIO 26 to 29, 4 is the chip's temperature sensor), `usb` (a `Uart`), and `pins.gpio0` … `gpio29`. The user LED is `gpio4`, active high.

```aether
    task heartbeat every 500 ms deadline 10 ms priority 2
        owns led = board.pins.gpio4.into_output()
    {
        led.toggle()
    }
```

`aether flash` builds the program and copies it to the board: hold BOOTSEL while plugging it in the first time. `aether monitor` prints its log lines. `aether sim` doesn't run these programs, so test the logic in a SimSat program first. Flashing replaces what's on the board; ask the user before doing it.

## Native programs (Appendix E)

Memory comes from a declared heap with a limit. `@default_alloc(main)`, as the file's first line, lets you write `List<T>` for `List<T, in main>`.

```aether
@profile(native)
system Numbers {
    heap main: Heap<limit = 64 KiB, exhausted = raise>
    channel sums: Channel<UInt32, capacity = 4, overflow = drop_oldest>
```

With `exhausted = raise`, growing past the limit raises `MemoryFault.Exhausted`; with `exhausted = error`, `push`, `write` and `insert` return a `Result`.

| Type | Methods |
| --- | --- |
| `List<T>` | `List.new()`, `push`, `pop`, `len`, `get(i)`, `clear`, `xs[i]` |
| `Text` | `Text.new()`, `write("{a} {b}")` with log placeholders, `push_str`, `push(c)`, `len`, `clear` |
| `HashMap<K, V>` | `HashMap.new()`, `insert(k, v)` gives the old value as `V?`, `get(&k)` for `Copy` values, `contains_key(&k)`, `remove(&k)`, `len`; iterating gives `(key, value)` pairs |

Keys need `@derive(Hash, Eq)`, and floats and quantities can't be keys.

Parsing is by hand, on bytes:

```aether
/// Parses ASCII digits. `Str` has no parsing methods, so work on bytes.
fn parse(text: &[UInt8]) -> Result<UInt32, ParseFault> {
    if text.len() == 0 { return Err(ParseFault.Empty) }
    var n: UInt64 = 0
    for c in text {
        if *c < 48 or *c > 57 { return Err(ParseFault.NotADigit(*c)) }
        n = n * 10 + (*c - 48) as UInt64
        if n > 4_294_967_295 { return Err(ParseFault.TooBig) }
    }
    match UInt32.try_from(n) {
        Ok(v) => Ok(v)
        Err(_) => Err(ParseFault.TooBig)
    }
}
```

Async tasks wait with `ch.rx.recv().await`, `sleep(10 ms).await` or a call of an `async fn`. Each call is awaited where it's written; there are no futures to keep, no `spawn` outside a task group (E.19), and no `select`.

```aether
    async task report {
        loop {
            let sum = sums.rx.recv().await
            var line: Text = Text.new()
            line.write("sum {sum}")
            log.info("{line}")
        }
    }
```

Files, from `import io.fs`, are opened in async code:

```aether
        let f = fs.open("numbers.txt", fs.Access.Read).await.or_raise(FileFault.Open)
        var buf: [UInt8; 64] = [0; 64]
        let n = f.read(&var buf).await.or_raise(FileFault.Read)
        f.close()
```

Also there: TCP (`import net.tcp`, E.12), WebSocket servers (`net.ws_server`, E.13), durable writes (E.15), `par` (E.16), and `thread.scope` (F.11). There's no standard input, command-line arguments, environment variables, HTTP or JSON. A native program runs until Ctrl-C, or until no task can run again; `--for 2s` stops it after that long.

## Web pages (Appendix D)

No board, no `deadline`, no `priority`. `import web.dom` gives page elements:

```aether
    async task show {
        let Some(label) = dom.query("#clock") else { return }
        loop {
            let s = ticks.rx.recv().await
            label.set_int(s as Int64)
        }
    }
```

Elements have `set_text(Str)`, `set_int(Int64)`, `set_number(Float64, digits)`, `set_class`, `set_attr`, `append`, `value_number()` and `next_event(dom.Event.Click).await`. `aether build` writes a `.wasm` file and a `.js` loader, which a page uses with `import { start } from "./page.js"` and `start()`. Serve it over HTTP. JavaScript functions are in D.5, WebSocket clients (`net.ws`) in D.7.

## Methods, traits and closures (3.7, Appendix F)

```aether
extend LowPass {
    fn new(gain: Float) -> LowPass { LowPass { gain, last: 0.0 } }
    fn reset(&var self) { self.last = 0.0 }
}

impl Filter for LowPass {
    fn step(&var self, x: Float) -> Float {
        self.last += self.gain * (x - self.last)
        self.last
    }
}

fn run_all<T: Filter>(f: &var T, xs: &[Float]) -> Float {
```

- `extend` and `impl` go in the type's own file, and not on built-in types. Call associated functions as `LowPass.new(0.5)`.
- The built-in bounds are `Copy`, `Eq`, `Debug`, `Hash`, `Ord`, `Numeric` and `Default`. There's no `Clone`, `Display`, `From`, `Into` or `Iterator` to implement.
- Closures are `|x| x + k`. As a parameter's type, `&fn(Int) -> Int` may capture and `fn(Int) -> Int` may not.
- Iterator chains start with `xs.iter()` or `(0..n)`, and end in `count`, `sum`, `min`, `max`, `any`, `all`, `find`, `position`, `fold`, `for_each`, `collect_bounded` or a `for` loop. Between them: `map`, `filter`, `take_while`, `take`, `skip`, `enumerate`. There's no `zip`, `rev`, `chain` or `collect`, and a chain can't be kept in a variable.
