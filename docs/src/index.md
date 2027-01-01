<section class="intro">
<div class="eyebrow">Language guide</div>
<h1>Aether</h1>
<p>A systems language for flight computers, robots and embedded devices. Write down what each task owns and when it must finish. The compiler checks those limits together.</p>
<div class="actions"><a href="tour.html">Take the tour →</a><a href="getting-started/in-the-browser.html">Run in browser ↗</a></div>
</section>

## Start with a sensor

This task wakes every 100 milliseconds. It has 20 milliseconds to read the sensor and send the result. The `owns` clause gives it exclusive access to the converter.

```aether src/main.ae
task sample every 100 ms deadline 20 ms priority 3
    owns adc = board.adc1
    on fault restart
{
    let r = sensors.read(&var adc).or_raise(SensorFault.ReadFailed)
    readings.tx.send(r)
}
```

Follow the reading through [Hello, Satellite](getting-started/hello-satellite.md), or [install the compiler](getting-started/installation.md) to run the simulator locally.

:::planned Implementation status
The compiler supports SimSat, Shrike-Lite (RP2040), WebAssembly and Linux, and builds Windows programs from Linux. This guide also describes planned features. For the implemented subset, see `SPEC.md` in the repository and the [roadmap](appendix/roadmap.md). [What Aether checks, and what it can't](correctness/limits.md) says how far today's checks go.
:::

## Who this guide is for

This guide is for engineers who write software for embedded and real-time systems, and for anyone curious about what a language looks like when resources are part of its type system. You should be comfortable with at least one systems language, such as C, C++, Rust, Ada or Zig. You do not need to know all of them; [Coming from other languages](appendix/coming-from.md) maps familiar ideas from Rust, C, Ada, Go and JavaScript onto Aether.

## How this guide is organised

<div class="cards">
<a class="card" href="tour.html"><strong>Aether at a glance</strong><span>A ten-minute tour of the whole language in one page.</span></a>
<a class="card" href="getting-started/hello-satellite.html"><strong>Getting started</strong><span>Create a project, build it, run it in the simulator.</span></a>
<a class="card" href="basics/bindings-and-types.html"><strong>Language basics</strong><span>Types, functions, structs, enums, traits and errors.</span></a>
<a class="card" href="memory/ownership.html"><strong>Ownership and memory</strong><span>Moves, borrows, pools, effects and memory budgets.</span></a>
<a class="card" href="concurrency/systems-and-tasks.html"><strong>Concurrency</strong><span>Systems, real-time and async tasks, channels and supervision.</span></a>
<a class="card" href="hardware/devices-and-registers.html"><strong>Hardware and communication</strong><span>Registers, boards, typed protocols and wire formats.</span></a>
<a class="card" href="networking/overview.html"><strong>Networking and the web</strong><span>HTTP, MQTT and typed pub/sub, and WebAssembly for the browser.</span></a>
<a class="card" href="performance/allocators.html"><strong>High-performance systems</strong><span>Heaps, threads, unsafe code, SIMD and durable I/O for servers and engines.</span></a>
<a class="card" href="databases/kv-store.html"><strong>Building databases</strong><span>A Redis-like store, a Firebase-style document database and a graph database.</span></a>
<a class="card" href="contracts/schemas.html"><strong>Schemas and contracts</strong><span>Protobuf-style schemas, services, parameter tables and interface formats.</span></a>
<a class="card" href="extending/operators-literals-derives.html"><strong>Extending Aether</strong><span>Operators, tagged literals, derives, macros and replaceable runtimes.</span></a>
</div>

Chapters build on each other, so reading in order works best the first time. The worked examples pull everything together into a complete simulated [onboard computer](example/onboard-computer.md) and a [browser dashboard](example/ground-dashboard.md) for it, and the appendices are for reference.

## Conventions

- Code that the compiler rejects is marked **Does not compile**, followed by the diagnostic you would see.
- Aether source files use the `.ae` extension.
- Callouts marked **Design note** explain why Aether makes a particular choice and what it borrows from other languages.
- Callouts marked **Planned** say which features on a page are designed but not in the compiler yet.

## Design principles

These guide the whole design, including the parts that aren't built yet.

1. **Nothing hidden.** No hidden heap allocation and no hidden blocking. If a public function allocates, blocks, touches hardware or raises a declared fault, its signature says so; for a private function the compiler works these out. Runtime faults, such as integer overflow (`ArithmeticFault`) or an index out of bounds (`ContractFault`), can happen in any function and aren't in signatures. See [what Aether can't check](correctness/limits.md).
2. **Resources are types.** Capacities, budgets, units and periods are part of the program the compiler checks, not comments next to it.
3. **Prove what you can, state what you can't.** When a property depends on facts the compiler cannot know, such as execution time on a particular chip, Aether records the assumption and puts it in the report instead of claiming a guarantee.
4. **One model for the whole machine.** Real-time tasks, async I/O, interrupts and fault recovery share one ownership and effect model.
5. **Pay only for what you use.** A feature is in the image only if the program reaches it, and Aether is [modular](targets/modular-builds.md) from the toolchain down. Using MQTT does not bring in HTTP, and using HTTP does not bring in TLS unless a client asks for it. The size report shows what each feature costs.
6. **Flexible surface, fixed guarantees.** Libraries can add operators, literals, derives, macros and runtime services, but everything they add is ordinary Aether by the time it is checked.
7. **Safe by default, unsafe by exception.** Code that must bypass the checks, such as a storage engine's page layer, goes in `unsafe` blocks that explain themselves and appear in a report. A project can forbid them entirely.
8. **Readable first.** Code is read in reviews, audits and incident reports far more than it is written. Aether prefers words (`and`, `owns`, `every`) to symbols where it helps, and marks generated code with `#`.
