# A Redis-like store

This guide sketches how to build an in-memory key–value server in Aether, compatible with the Redis protocol so that existing clients and `redis-benchmark` work against it. It is not part of the language; it is a test of whether the language is good enough to build serious infrastructure, and a map of which features each part relies on.

:::note Illustrative
The server described here hasn't been built. The code shows how the design maps onto the language; it has not been compiled or measured, and no performance numbers are claimed.

A first piece of it has: `examples/native/kv` answers `PING`, `SET`, `GET`, `DEL`, `EXISTS` and `DBSIZE` over RESP, so `redis-cli -p 6380` works against it. It serves one connection at a time, keeps keys of up to 32 bytes and values of up to 128 in a `HashMap` in one limited heap, and parses commands in place in its read buffer.
:::

## The design

| Decision | Choice | Aether features it uses |
| --- | --- | --- |
| Concurrency | Thread-per-core: keys are partitioned across cores, each core owns its shard outright | [`ThreadPerCore` executor](../performance/parallelism.md#async-on-many-cores), `Send` |
| Protocol | RESP2 and RESP3 over TCP | A zero-copy parser that borrows from the read buffer |
| Memory | One limited heap; when full, evict by policy instead of failing | [Heaps with `exhausted = error`](../performance/allocators.md#declaring-heaps) |
| Expiry | A timer wheel per shard, plus lazy expiry on read | Per-executor timers |
| Persistence | An append-only file, with Redis's three fsync policies | [`Pending` and `Durable`](../performance/io.md#durability-as-a-type) |
| Pub/sub | Channels and patterns, fanned out across shards | Cross-core channels |

Unlike Redis, which runs commands on one main thread, a thread-per-core design uses every core without locks: each shard is touched only by its own core. A command for a key owned by another core is forwarded to that core through a bounded channel.

## The system

```aether src/main.ae
import net.{TcpListener}
import shard.{Shard, Request}
import config.CFG

@profile(native)
system Kv {
    executor cores: ThreadPerCore<cores = all>
    heap data: Heap<limit = CFG.maxmemory, exhausted = error>
    heap conn: Heap<limit = 2 GiB, exhausted = raise>

    channel to_shard: PerCore<Channel<Request, capacity = 4096, overflow = block>>

    @executor(cores)
    async task shard_loop
        state shard: Shard = Shard.new(core.id())
    {
        loop {
            let req = to_shard.mine().rx.recv().await
            shard.execute(req).await
        }
    }

    @executor(cores)
    async task accept
        state conns: TaskGroup<capacity = 50_000> = TaskGroup.new()
    {
        let listener = TcpListener.bind_reuse_port(CFG.port).await.or_raise(ServerFault.Bind)
        loop {
            let stream = listener.accept().await.or_raise(ServerFault.Accept)
            if let Err(Full(s)) = conns.spawn(connection(stream)) {
                s.write_all(ascii"-ERR max number of clients reached\r\n").await.ok()
            }
        }
    }
}
```

Every core runs one `shard_loop` and one `accept` loop; `bind_reuse_port` lets the kernel spread incoming connections across cores. `to_shard` is one channel per core, and `to_shard.of(core)` addresses another core's.

## Parsing RESP without copying

A command's arguments already sit in the connection's read buffer, so the parser records where they are instead of copying them. A `Frame` holds positions, and `frame.arg(&buf, i)` borrows argument `i` straight from the buffer:

```aether src/resp.ae
pub struct Frame {
    args: Vec<Range<Size>, 64>        // up to 64 arguments per command; larger arrays are rejected
    len: Size                         // bytes consumed from the buffer
}

extend Frame {
    pub fn arg(&self, buf: &[UInt8], i: Size) -> &[UInt8] from buf {
        &buf[self.args[i].clone()]
    }
}

pub fn parse(buf: &[UInt8]) -> Result<Option<Frame>, RespError> {
    if buf.is_empty() { return Ok(None) }
    match buf[0] {
        '*' => parse_array(buf)
        _ => parse_inline(buf)
    }
}
```

Parsing allocates nothing. `-> &[UInt8] from buf` says the argument borrows from the buffer, so the [borrow checker](../memory/borrowing.md) guarantees no argument is used after the buffer is reused for the next command, a classic source of bugs in hand-written C servers.

## Values and the keyspace

```aether src/shard.ae
@default_alloc(data)

pub enum Value {
    Str(Bytes)
    List(Deque<Bytes>)
    Hash(HashMap<Bytes, Bytes>)
    Set(HashSet<Bytes>)
    ZSet(SortedSet<Bytes, Float64>)
}

pub struct Entry {
    value: Value
    expires_at: Option<Instant>
    lru_clock: UInt32
}

pub struct Shard {
    id: CoreId
    keys: HashMap<Bytes, Entry>
    expiry: TimerWheel<Bytes>
    aof: Aof
}
```

`@default_alloc(data)` makes every collection in the file use the `data` heap, so the server's memory limit is the `data` heap's limit.

## Executing commands

```aether
extend Shard {
    pub async fn execute(&var self, req: Request) uses alloc(data), await, io {
        let result = match req.command {
            .Get(key) => self.get(&key)
            .Set { key, value, ttl } => self.set(key, value, ttl)
            .Incr(key) => self.incr(&key)
            .LPush { key, values } => self.lpush(key, values)
            .HSet { key, fields } => self.hset(key, fields)
            ...
        }
        if req.command.is_write() and result.is_ok() {
            match self.aof.log(&req.command).await {
                Ok(durable) => req.reply.send(result, durable).await
                Err(e) => req.reply.send_error(e).await
            }
        } else {
            req.reply.send_read(result).await
        }
    }

    fn set(&var self, key: Bytes, value: Bytes, ttl: Option<Duration>) -> Result<Reply, CmdError>
        uses alloc(data)
    {
        let expires_at = ttl.map(|t| clock.now() + t)
        var entry = Entry { value: Value.Str(value), expires_at, lru_clock: lru.now() }
        loop {
            match self.keys.try_insert(key.clone(), entry) {
                Ok(_) => break
                Err(OutOfMemory(back)) => {
                    entry = back                                // the entry is handed back, not lost
                    if not self.evict_one() { return Err(CmdError.Oom) }   // "-OOM command not allowed"
                }
            }
        }
        if let Some(at) = expires_at { self.expiry.insert(key, at) }
        Ok(Reply.Ok)
    }
}
```

Two language features carry the weight here:

- **Running out of memory is a value.** Because `data` is declared with `exhausted = error`, `try_insert` returns the entry back on failure, and the server evicts by its `maxmemory-policy` and tries again. There is no code path where an allocation failure crashes the process.
- **Writes cannot be acknowledged early.** `req.reply.send` for a write needs a `Durable` token from the append-only file, so the fsync policy is enforced by types rather than by careful reading.

## Persistence

```aether src/aof.ae
pub struct Aof { file: File, policy: FsyncPolicy, last_sync: Instant }

extend Aof {
    pub async fn log(&var self, cmd: &Command) -> Result<Durable<Receipt>, io.Error> uses await, io {
        let pending = self.file.append(&cmd.to_resp()).await?
        match self.policy {
            .Always => self.file.group_commit(pending).await
            .EverySecond => Ok(Durable.by_policy(pending, .EverySecond))
            .No => Ok(Durable.by_policy(pending, .OsDecides))
        }
    }
}
```

`.EverySecond` matches Redis's default: a background task syncs once per second, and a crash can lose up to a second of writes. `Durable.by_policy` makes that trade explicit, and `aether report assumptions` lists it, so nobody mistakes the default configuration for a fully durable one.

## What it takes

| Part | Rough size of the work, once the language supports it |
| --- | --- |
| RESP parser and command table for strings, lists, hashes, sets, sorted sets | 4–6 person-weeks |
| Sharded keyspace, cross-core forwarding, multi-key commands | 3–5 person-weeks |
| Expiry, eviction policies, `INFO`, `CONFIG` | 2–3 person-weeks |
| Append-only file, rewriting, loading at startup | 2–4 person-weeks |
| Pub/sub, transactions (`MULTI`/`EXEC`) | 2–3 person-weeks |
| Compatibility tests against real clients, benchmarking, fuzzing the parser | 3–4 person-weeks |
| **Total for a useful subset** | **16–25 person-weeks**, about 4–6 months for one engineer |

That covers a server that common clients can use. Clustering, replication, Lua scripting and full command coverage are each projects of their own. The estimate assumes the [native performance milestone](../appendix/roadmap.md#from-03-to-04-native-performance) is done.
