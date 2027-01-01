# Allocators and growable data

A flight computer can live with fixed capacities. A database cannot: it doesn't know how many keys it will hold, how long a value will be, or how many clients will connect. A game cannot know how many particles the next explosion will spawn. On the `native` and `wasm-browser` profiles, Aether has heaps and growable collections, built so that allocation stays as visible as everything else:

- Every heap is **declared**, with a name and a limit.
- Allocating from it is an **effect**, `alloc(heap)`, in the signature.
- Every growable collection says **which allocator** it uses.
- Running out is a **value or a fault you can handle**. A fault without a handler stops the program, with a message.

[Where values live](../memory/where-values-live.md) describes the fixed-capacity model the embedded profiles use. Everything there still works on `native`; this chapter adds to it.

:::planned Partly available
Built for native programs and web pages: `Heap` with `raise` or `error`, `List`, `Text`, `HashMap`, `Box` (and `Box<dyn Trait>`), `@default_alloc` and the `alloc(heap)` effect (`SPEC.md` E.2–E.9 and F.13). The other allocators and collections in the tables below, arenas, `Arc`, `clone_in`, `supervise`, the `GiB` unit and `aether report effects` aren't.
:::

## Declaring heaps

```aether
@profile(native)
system KvServer {
    heap main: Heap<limit = 24 GiB, exhausted = raise>      // general purpose
    heap cache: Heap<limit = 8 GiB, exhausted = error>      // evictable data
    ...
}
```

| Allocator | Use it for | Allocation time |
| --- | --- | --- |
| `Heap` | General-purpose allocation of any size | Fast on average, unbounded worst case |
| `Heap.tlsf` | Heaps used from real-time code | Bounded (two-level segregated fit) |
| `Arena<N>` / `Arena<in main>` | Many short-lived allocations freed together, such as one request | One pointer bump |
| `FrameArena` | Everything that lives for one frame of a game or one batch of a pipeline | One pointer bump; reset each frame |
| `Slab<T>` | Many objects of one type that come and go: connections, entities | Constant |
| `Pool<T, N>` | Fixed numbers of fixed-size objects, as on embedded targets | Constant |
| `Pages` | Large aligned regions straight from the OS, for buffer pools and memory-mapped files | A system call |

`exhausted` decides what happens when a heap reaches its limit. With `error`, every growing operation returns `Result<_, OutOfMemory>`. With `raise`, it raises `MemoryFault.Exhausted`, which a [`supervise`](../concurrency/faults-and-supervision.md) block handles like any other fault, so server code can write `orders.push(o)` without a `?` on every line while still having a defined answer to running out.

The limit is enforced at run time, and the memory report lists each heap with its limit next to the statically computed memory. Heaps are not analysed for a worst case; that is the price of growable data, and the report says so rather than pretending otherwise.

## Growable collections

Each growable collection takes its allocator as a type parameter:

| Type | Like |
| --- | --- |
| `List<T, in A>` | `Vec<T>` in Rust, `std::vector` in C++ |
| `Text<in A>` | `String`, `std::string` |
| `HashMap<K, V, in A>`, `HashSet<T, in A>` | Swiss-table hash maps |
| `BTreeMap<K, V, in A>` | Ordered maps, range scans |
| `Deque<T, in A>`, `PriorityQueue<T, in A>` | Double-ended queues, priority queues |
| `Box<T, in A>` | One owned value on the heap |
| `Arc<T, in A>`, `Weak<T, in A>` | Shared ownership with atomic reference counts |

```aether
type Orders = List<Order, in main>

fn add(book: &var Orders, o: Order) uses alloc(main) {
    book.push(o)
}
```

Writing `in main` everywhere would be noise, so a module can name its default: `@default_alloc(main)` at the top of a file lets `List<Order>` mean `List<Order, in main>` within it. The effect is still written in signatures, and `aether report effects --effect alloc` still finds every function that can allocate.

Collections never allocate behind your back. Clones are explicit (`orders.clone_in(main)`), and moving a collection moves its buffer without copying it.

### Trait objects

Heaps make dynamic dispatch practical. `Box<dyn Trait, in A>` holds any type that implements a trait. `Box.new(x)` takes its heap from where the box goes, as `List.new()` does, and has the effect `alloc(A)`:

```aether
var systems: List<Box<dyn GameSystem, in main>, in main> = List.new()
systems.push(Box.new(PhysicsSystem.new()))
systems.push(Box.new(AudioMixer.new()))
for i in 0..systems.len() { systems[i].update(&var world, dt) }
```

Dropping the box drops the value, whatever its type, and gives its memory back to the heap.

A `dyn` call has the effects its trait declares, so dynamic dispatch hides the implementation but never what it may do. On embedded profiles, where there is no heap, a [slot](../basics/traits-and-generics.md#no-trait-objects-by-default) (`Slot<dyn Trait, N>`) stores the value in place, in `N` bytes, instead.

## Arenas for requests and frames

Most allocation in a server belongs to one request, and most allocation in a game belongs to one frame. Arenas make both nearly free, and the borrow checker guarantees that nothing allocated in them outlives them:

```aether
async fn handle(req: Request, reply: Reply) -> Result<(), http.Error> uses net, await, alloc(main) {
    var scratch = Arena.in(main, initial: 64 KiB)        // grows from `main` if needed
    let query = Query.parse_in(&var scratch, req.body())?
    let rows = db.run(&query, &var scratch).await?
    reply.json(&rows).await
}   // everything in `scratch` is freed here, in one step
```

```aether fails
var keep: Option<&Row> = None
{
    var scratch = Arena.in(main, initial: 64 KiB)
    let rows = db.run(&query, &var scratch).await?
    keep = rows.first()
}
use_row(keep)
```

```diag
error[E0303]: `rows` borrows from `scratch`, which is freed at the end of this block
  --> src/server.ae:5:12
   |
 3 |     var scratch = Arena.in(main, initial: 64 KiB)
   |         ------- freed when this block ends (line 6)
...
 5 |     keep = rows.first()
   |            ^^^^^^^^^^^^ stores a borrow into `keep`, which lives longer
   |
help: copy the row out with `rows.first().cloned()`, or keep `scratch` alive as long as `keep`
```

## Allocation in real-time code

`E0405` is built for native tasks with a written `deadline`. The bounded allocators it would point you to aren't, so today the choices are a fixed-size `Vec` or a `pool` (`SPEC.md` E.8).

Real-time code may allocate only from allocators with a bounded worst case: pools, slabs, arenas with preallocated space, and `Heap.tlsf`. An audio callback, a control loop or a game's physics step that calls into a general-purpose heap is rejected, because a single slow allocation can miss a deadline:

```diag
error[E0405]: real-time task `mix_audio` allocates from `main`, which has no time bound
  --> src/audio.ae:14:9
   |
14 |         voices.push(v)
   |         ^^^^^^^^^^^^^^ `List.push` uses alloc(main)
   |
note: `main` is a general-purpose `Heap`; allocation time is unbounded
help: preallocate with `List.with_capacity_in(main, 64)` and use `push_within_capacity`,
      or allocate from a `Slab` or `Heap.tlsf`
```

## Shared ownership

`Arc<T, in A>` shares a value between owners, and between threads, with an atomic reference count. It is the right tool for caches, scene graphs and configuration shared by many workers. It is not available on embedded profiles, because how long memory stays alive depends on how long every holder keeps its reference. Reference cycles leak, as in every reference-counted language; use `Weak` for back-pointers, and `aether report memory` lists every `Arc` type in the program so cycles are easy to review.

:::design Why not a garbage collector, or just `malloc`?
A garbage collector would make heaps convenient, but it would bring pauses into games and databases and a collector into every WebAssembly download. A single global `malloc` would make allocation invisible again. Aether takes the middle path that Zig and modern C++ allocators point toward: allocators are values, collections are parameterised by them, and the effect system makes allocation reviewable. The fixed-capacity model stays the default on small machines, where it is the right one.
:::
