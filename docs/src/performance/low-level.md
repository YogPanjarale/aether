# Unsafe code, SIMD and layout

Storage engines, allocators, lock-free queues and game engines all contain a small amount of code that must do things the compiler cannot check: reinterpret bytes from disk, manage memory by hand, or use a CPU's vector instructions directly. Aether allows that code, marks it, and reports it. Everything outside it stays fully checked.

:::planned Not built yet
None of this is in the 0.0.1 compiler: `unsafe` is only a reserved word, and raw pointers, `Simd`, the layout and inlining attributes, `bench`, `--pgo` and `--lto` don't exist. Debug builds for Linux, the simulator and the RP2040 do carry DWARF, which has been tested with gdb (`SPEC.md` E.17).
:::

## `unsafe`

An `unsafe` block permits five extra operations, and nothing else changes inside it:

1. Dereferencing raw pointers (`*const T`, `*var T`).
2. Calling `unsafe fn`s, including most `extern "C"` functions.
3. Implementing `Send` or `Share` by hand.
4. Reading a field of a `union`.
5. Inline assembly.

Types, effects, units and budgets are still checked inside `unsafe`. It turns off the borrow checker's view of raw pointers, not the rest of the language.

```aether
/// Reads a little-endian u32 at `offset` without bounds checks.
@safety("callers guarantee offset + 4 <= page.len(); checked by the page header validation in `Page.open`")
unsafe fn read_u32_unchecked(page: &Page, offset: Size) -> UInt32 {
    let p = page.as_ptr().add(offset) as *const UInt32
    UInt32.from_le(p.read_unaligned())
}
```

Every `unsafe` block and `unsafe fn` must carry a `@safety("...")` note explaining why it is correct, and the build fails without one. The notes are what a reviewer reads, and `aether report unsafe` lists every site in the program and its dependencies:

```text
$ aether report unsafe
unsafe sites: 14 (own code: 6, dependencies: 8)
  src/storage/page.ae:22     read_u32_unchecked     "callers guarantee offset + 4 <= page.len(); …"
  src/storage/mmap.ae:40     Mapping.as_slice       "the mapping outlives every slice; see Mapping.drop"
  sync 0.6 (8 sites)         audited 2027-03-04 by the sync maintainers
```

A project decides how much unsafe it accepts in its manifest:

```toml
[policy]
unsafe = "audit"                          # deny | audit | allow
allow_unsafe_in = ["sync", "storage"]     # packages and modules permitted to use it
```

Flight software typically sets `unsafe = "deny"` with an empty allow list; a database allows it in its storage engine and nowhere else. The policy is checked across dependencies, so a library cannot bring unsafe code into a project that forbids it.

## SIMD

`Simd<T, N>` is a portable vector type. Arithmetic, comparisons, masks, shuffles and reductions compile to SSE and AVX on x86, NEON on ARM, and SIMD128 in WebAssembly:

```aether
fn sum_floats(xs: &[Float32]) -> Float32 {
    let (head, body, tail) = xs.as_simd<8>()
    var acc = Simd<Float32, 8>.splat(0.0)
    for v in body { acc += v }
    acc.reduce_sum() + head.iter().sum() + tail.iter().sum()
}
```

When one CPU feature makes a large difference, `@multiversion` compiles a function several times and picks the best version at startup:

```aether
@multiversion(x86 = [avx512, avx2], arm = [sve, neon])
fn hash_block(block: &[UInt8; 64]) -> UInt64 { ... }
```

Target-specific intrinsics are in `core.arch.x86`, `core.arch.arm` and `core.arch.wasm`, and require `unsafe`.

## Layout control

| Attribute | Effect |
| --- | --- |
| `@layout(c)` | C-compatible field order and padding |
| `@layout(packed)` | No padding; field access may be unaligned |
| `@align(64)` | Align to a cache line, to stop two cores fighting over one line |
| `@layout(soa)` on a collection's element type | Store `List<Particle>` as one array per field |
| `@inline(always)`, `@inline(never)`, `@cold` | Inlining and code-placement hints |

`@layout(soa)` changes storage, not code: `particles[i].position` still works, but iterating over positions touches only position memory. Game engines and analytical databases use this layout for its cache behaviour; in Aether it is an attribute rather than a rewrite.

## Measuring

```aether
bench "hash 1 KiB" (b) {
    let data = [0x5A as UInt8; 1024]
    b.iter(|| hash(&data))
}
```

`aether bench` runs `bench` blocks with warm-up, statistics and comparison against the last saved baseline. `aether build --release --pgo` builds with profile-guided optimisation from a recorded run, and `--lto` enables link-time optimisation across all packages. Debug information is DWARF on Linux and macOS and PDB on Windows, so standard debuggers and profilers (gdb, LLDB, Visual Studio, `perf`, Instruments, Tracy) work on Aether binaries.

:::design Why have `unsafe` at all?
An earlier draft of Aether said unsafe constructs simply don't exist. That works for flight software, which never needs them, but it would make Aether a toy for the people who write databases, allocators and engines, who would then write those parts in C and call them. Rust showed that a marked, minimal `unsafe` subset is the better design: the dangerous code stays small, visible and in the same language. Aether adds the mandatory `@safety` notes, the report, and a per-project policy so that a project which wants none can enforce it.
:::
