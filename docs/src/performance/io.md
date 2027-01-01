# Storage and high-performance I/O

Databases and message brokers spend their lives waiting for disks and networks. They need I/O that is asynchronous, avoids copying, and, above all, is honest about **durability**: data is not safe until the storage device says it is. Aether's `io` package provides this on the `native` profile, and a smaller version on embedded flash.

:::planned Partly available
`io.fs` is built for native programs: `fs.open` with `read`, `write` and `append`, and the `Pending` and `Durable` types with `sync()` and `fs.Durable.by_policy` (`SPEC.md` E.14 and E.15). Each call is a plain system call that finishes before it returns, with a borrowed buffer. `io_uring`, IOCP and `kqueue`, `group_commit`, direct I/O, file mapping, buffer pools, zero-copy sends and flash storage aren't built.
:::

## Async files

File operations are async, and run on the fastest mechanism each platform offers: `io_uring` on Linux, IOCP on Windows, and `kqueue` with a thread pool on macOS.

```aether
var log = File.open("data/aof.log", access: .Append, create: true).await?
let n = log.write(&batch).await?
let meta = log.metadata().await?
```

Buffers are **moved into** the operation and handed back when it completes, rather than borrowed for its duration. That matches how `io_uring` and IOCP actually work: the kernel owns the buffer until it says it is done. A borrowed buffer could be freed by a cancelled future while the kernel was still writing into it; a moved one cannot.

```aether
let (buf, n) = file.read_at(buf, offset: 4096).await?     // `buf` goes in, comes back
```

## Durability as a type

The most common serious bug in storage software is acknowledging a write before it is durable. Aether makes durability a value you must have before you can acknowledge.

```aether
let pending = log.append(&record).await?     // in the OS page cache: NOT durable
let durable = pending.sync().await?          // fsync completed: Durable<Receipt>
reply.ok(durable).await                      // only a Durable can acknowledge
```

`reply.ok` in the database libraries takes a `Durable<Receipt>`, and the only way to get one is to complete a sync. Forgetting the sync is a type error, not a data-loss incident:

```diag
error[E1505]: cannot acknowledge a write that is not yet durable
  --> src/kv/aof.ae:31:18
   |
29 |     let pending = log.append(&record).await?
   |         ------- `Pending<Receipt>`: written to the page cache only
...
31 |     reply.ok(pending).await
   |              ^^^^^^^ expected `Durable<Receipt>`
   |
help: call `pending.sync().await?` first, or `log.group_commit(pending).await?` to batch syncs
```

Durability policies that trade safety for speed, such as Redis's "sync once per second", are written explicitly: `Durable.by_policy(pending, .EverySecond)` produces a durable token by policy, and `aether report assumptions` lists every place that does so.

`log.group_commit(pending)` batches the syncs of many concurrent writers into one, which is how real databases get both durability and throughput.

## Direct I/O, mapping and buffer pools

| Facility | What it is for |
| --- | --- |
| `File.open(..., direct: true)` with `AlignedBuf<4 KiB>` | Bypassing the page cache for engines that manage their own cache |
| `BufferPool<page = 16 KiB, pages = n, in A>` | A database page cache with pinning and eviction |
| `Mapping.read_only(file)` | Memory-mapped files for read-heavy indexes; slices borrow the mapping |
| Registered buffers and files | Pre-registering with `io_uring` to skip per-operation setup |

Writable memory maps are available only through `unsafe`, because another process can change a mapped file under you.

## Network I/O at scale

The [networking](../networking/overview.md) libraries run on the same backends. For servers, three facilities matter:

- **Zero-copy sends.** `sock.send_file(&file, range)` sends file contents without copying them into user space, and `send_owned(buf)` hands a pool buffer to the kernel until the send completes.
- **Bounded everything.** Accept loops spawn into a [`TaskGroup`](parallelism.md#dynamic-tasks) with a capacity, and per-connection buffers come from slabs, so overload produces "busy" replies rather than memory exhaustion.
- **Timer wheels.** Hundreds of thousands of timeouts cost one timer wheel per executor, not one OS timer each.

## On embedded flash

The same `Pending`/`Durable` distinction applies to flash on the `realtime` profile, where a write is durable only once the page program completes. A store-and-forward queue on a satellite, holding telemetry between ground passes, uses the same log API with a flash backend.
