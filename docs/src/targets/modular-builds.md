# Modular builds

A language that targets 64 KiB microcontrollers and web pages cannot afford to carry features a program doesn't use. Aether is modular at four levels: the language core, the program image, packages and the toolchain. At each one the rule is the same: **if you don't use it, you don't get it, and you can check that.**

:::planned Mostly planned
Built: dependencies on other projects by path, one download that holds every target, and `aether report size` with a `download` budget for web pages (`SPEC.md` 11.3 and D.9). Not built: the packages in the table below (the compiler ships `web.dom`, `net.ws`, `net.tcp`, `net.ws_server` and `io.fs`), `targets` and `[features]`, `aether add`, `aether target`, and size reports for other programs or with `--diff`.
:::

## 1. A small core, everything else in packages

The compiler knows the language: types, ownership, effects, generics, `comptime`, systems and tasks. Almost everything with a runtime cost lives in packages from the standard distribution, which you import only when you need them:

| Package | What it adds to the image, when used | Targets |
| --- | --- | --- |
| `core` | Nothing by itself; small generic code is inlined where it is used | All |
| `rt` | The scheduler, channels and pools your system declares | All |
| `rt.async` | The async executor, only if the system has an `async task` | All |
| `hw` | Register access; compiles to plain loads and stores | Embedded |
| `fmt`, `log` | Formatting code for the types you format; log calls below the configured level are removed at compile time | All |
| `codec.json`, `codec.cbor`, `codec.proto` | Encoders and decoders for the types that derive or declare them | All |
| `net`, `net.mqtt`, `net.http`, `net.ws`, `net.tls` | Each protocol separately; TLS only for clients declared with it | Embedded (`realtime`), browser |
| `alloc` | Heaps, growable collections, `Box`, `Arc` | Native, browser |
| `sync`, `thread` | Locks, atomics, lock-free queues, thread pools | Native |
| `io` | Async files, durable writes, buffer pools | Native; flash on embedded |
| `gpu` | WebGPU bindings | Native, browser |
| `web.dom`, `web.html` | JavaScript glue only for the DOM methods you call | Browser |

None of these starts anything at boot, registers itself, or reserves memory unless your program declares something that needs it.

## 2. The image contains only what the program reaches

Whole-program compilation, monomorphisation and dead-code elimination remove unused code, and runtime services are pulled in by declarations rather than linked by default. [Networking overview](../networking/overview.md#pay-only-for-what-you-use) describes the mechanisms in detail. A few language decisions help too:

- **No panics, so no unwinding.** There are no unwinding tables or landing pads in any image.
- **No garbage collector.** Neither the firmware nor the WebAssembly module ships one.
- **No hidden formatting.** `{x:?}` generates formatting code for `x`'s type only. Debug formatting is often the largest surprise in an embedded image, so `aether report size` lists it on its own line.

What that means in practice, for three small programs:

```text
program                                  target            image
blink (one task toggling a pin)          bare-metal         1.6 KiB flash, 0.3 KiB RAM
sensor node (3 tasks, MQTT over TCP)     realtime          48 KiB flash, 21 KiB RAM
counter page (one async task, DOM)       wasm-browser       9 KiB download
```

These sizes are illustrative placeholders, not measurements. For a web page, `aether report size` measures the real thing.

## 3. Packages say where they run

A package declares the target families it supports, and the toolchain checks the claim:

```toml fleet/aether.toml
[package]
name = "fleet"
version = "0.4.0"
targets = ["embedded", "browser"]      # every release is built for both

[features]
default = []
json = ["codec.json"]                  # opt-in: JSON encodings for dashboards
```

- `aether add net.mqtt` refuses to add a package that doesn't support your profile, and says which profile it needs.
- **Features are additive.** Turning one on can add code and APIs, but cannot change the behaviour of code that doesn't use them, so two dependencies asking for different features never conflict.
- A package that needs different code per target says so in code, with `comptime if target.family == Family.Browser { ... }`, or by asking for a [runtime service](../extending/runtimes.md) instead of naming a platform.

## 4. The toolchain installs only what you target

```sh
$ aether target add thumbv7em            # Cortex-M4/M7: LLVM ARM backend, startup code, linker scripts
$ aether target add wasm32-browser       # WebAssembly backend and JavaScript glue generator
$ aether target list
host            installed (simulation and tests)
thumbv7em       installed
wasm32-browser  installed
riscv32imc      available
```

The base install is the compiler front end and the host target. Each embedded architecture, board support package and the WebAssembly backend is a separate component.

## Keeping it that way

Size only stays small if someone notices when it grows. Budgets make growth a build failure, and the size report can compare two builds:

```sh
$ aether report size --diff main
+6.2 KiB  net.tls          new: src/uplink.ae:9 declares mqtt.Client<..., tls = Tls>
+1.1 KiB  fmt.debug        new: src/uplink.ae:31 formats Housekeeping with {:?}
-0.4 KiB  application
total     +6.9 KiB  (48.0 → 54.9 KiB, budget 64 KiB)
```

Put this in pull-request checks and every increase arrives with the line of code that caused it.

:::design Modular, not configurable
C projects usually achieve small images with `#ifdef` and configuration headers, which means every combination of flags is a different program that may never have been compiled. Aether prefers imports, types and declarations: you get TLS because a client's type says `tls = Tls`, not because a global flag is set. Feature flags exist, but they can only add code, and the compiler checks every package against every target it claims.
:::
