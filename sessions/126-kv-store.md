# Sitting 126: a first piece of the Redis-like store

The first of the smaller deferred items, which the owner asked for after the rest of traits. "Deferred until after M3" lists these, and others:

- HTTP and MQTT, which need tagged literals (`url"..."`, `topic"..."`), a JSON codec and TLS in the guide's design, so they're several sittings each;
- macOS and Windows targets, which can't be run here;
- a Cranelift backend;
- the Redis-like store.

The store's protocol part fits in one sitting with what's built, and `redis-cli` is installed to check it against.

**Goal:** a key-value server that a Redis client can talk to, as an example program. It's a start on the guide's `databases/kv-store.md`, not the whole design.

## Done

- **`examples/native/kv`:** a TCP server on port 6380 that parses RESP arrays of bulk strings in place in its read buffer.
  - **Commands:** `PING`, `SET`, `GET`, `DEL`, `EXISTS`, `DBSIZE`, and `COMMAND`, which `redis-cli` sends when it starts.
  - **Storage:** keys of up to 32 bytes and values of up to 128, as `Copy` records in a `HashMap` in `heap main` (256 KiB, `exhausted = error`). A full store says so instead of failing.
  - **Input:** it handles pipelined commands and commands split across reads. Anything else, or a command longer than the buffer, gets an error and the connection is closed.
  - **Checked by hand:** with `redis-cli -p 6380`.
- **`the_kv_example_speaks_resp`:** a build test that builds the store and runs it.
  - **Sent:** PING, SET and GET, a nil GET, three commands in one write, a command split across two writes, both `DEL` results, a too-long key, a missing argument, an unknown command, and an inline command.
  - **Checked:** each byte of the replies, the log lines, and the SIGINT exit.
- **`Char` to its code with `as`:** into `UInt32`, `Int32`, `UInt64`, `Int64` or `Size`, the integer types that hold every code. The store needed it to compare command names with `['G', 'E', 'T']`.
  - **Before:** this was `E0205` "could lose the value", though it can't. Narrower types and floats are still `E0205`, now with a help.
  - **Validator:** the AIR validator accepts the cast. The LLVM backend already handled it.
  - **Tests:** `run/char-codes` and `types/char-casts`.
- **Docs:**
  - **SPEC:** section 4.
  - **The guide:** the note in `databases/kv-store.md` no longer says Aether doesn't exist, and it points to the example.
  - **PLAN:** the check-in.

## Decided

- **Fixed-size `Copy` records for keys and values.** Three things are missing for byte strings in a map:
  - `HashMap.get` returns a copy, so its values must be `Copy`;
  - `Text` can't be built from bytes;
  - an `Option<&V>` would need a borrow kept in an `Option`, which comes after M1 (SPEC 9.2).
  
  Bounded records fit the language's style anyway: the store's memory is the map's, and the report shows it.
- **Fixed replies with `write_str`, the rest as bytes.** Without byte-string literals, `"+OK\r\n"` is the readable way to write a reply. Only integer and bulk replies are assembled byte by byte.
- **One connection at a time,** as the echo example does. Serving several at once needs a task per connection, which the language doesn't make yet.

## Not done

- **The store's design:**
  - several connections at once;
  - thread-per-core shards;
  - expiry;
  - eviction;
  - the append-only file;
  - RESP3;
  - `redis-benchmark` numbers (none are claimed).
- **Language gaps this showed:**
  - `get` returning a borrow;
  - `Text` from and to bytes;
  - byte-string literals;
  - methods on `Option` and `Result` (`is_some`, `is_err`): only `or_raise` exists, so `match` stands in.
- **The other two "Illustrative" notes** (`document-db.md`, `graph-db.md`) still say Aether doesn't exist.
