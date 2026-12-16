# Sitting 132: benchmarks for servers

The owner wants Aether for databases, message queues and networking, with benchmarks that show it. Four were proposed: TCP echo, a key-value server, an append log, and a message queue. Looking at the code first showed that an Aether program serves only as many connections at once as it declares tasks: there's no `TaskGroup`, `spawn` or `bind_reuse_port` yet (the guide's `databases/kv-store.md` uses them), and no `select`. The owner agreed to benchmark what works today (the append log, an in-process queue, and TCP echo and a key-value server with one connection) and to plan per-connection tasks as the next sitting. They gave this sitting 20 minutes.

**Done when:** the benchmarks that are fair today are in `bench/` in every language, and what blocks the others is written down.

## Done

- **`bench/appendlog`:** appends 20,000 records of 64 bytes to a new file and syncs after every 100 (group commit), in Aether, C, Rust, Go, Java, JavaScript and Python. Every version calls `fsync`. The runner now runs programs in their build folder, since this one writes a file.
- **The finding:** first results had Aether at 634 ms against C's 530 and Rust's 525 (3 runs). Without the syncs, Aether's 20,000 appends took about 145 ms against C's 43. Each `append` wrote, then asked for the file's length with `fstat` for its `Pending`.
- **The fix:** a runtime `aether_rt_fs_append` writes and returns the position, which `O_APPEND` leaves at the file's end. The runtime now remembers which files were opened to append; for a file opened with `Write` it still asks for the length, since a `read_at` can leave its position anywhere. The unsynced appends now take about 65 ms. SPEC E.13 says so.

- **Tests:** fmt and clippy are clean, and the runtime's file test passes. In the full suite, 554 tests passed and `the_batcher_runs_and_stops_on_sigint` failed once with a `TimingFault`: its 10 ms periodic task missed a deadline while every test ran at once. It passed on its own three times out of three.

- **The owner then said to take more time.** Added the network benchmarks, each language's program a server for one connection, driven by one Rust client (`client.rs`) that checks every reply:
  - **`echo-latency`:** 20,000 round trips of 64 bytes, each sent once the last came back. Every language took about 145 µs per round trip, Python too: under WSL2 it measures waking a process on a socket, not the server.
  - **`echo-bulk`:** first sent 4 KiB per round trip, which took as long as 64 bytes, for the same reason. Now one client thread streams 80 MiB while another reads the echo. Still close across languages: the kernel's copying dominates.
  - **`kv`:** 1,000,000 SETs then 1,000,000 GETs as 16-byte binary requests, streamed. The first client read each 8-byte reply with its own `read`, which made the client the bottleneck (Python came out fastest); it reads through a 64 KiB buffer now. A smaller run (200,000 keys, 1 KiB writes) was too noisy to rank anything. C has a hand-written table, since it has no standard map.
- **The runner:** `run.py` runs a server benchmark by starting the server under GNU `time`, running the client, and taking the client's own time. Rust programs are built as edition 2021 (rustc defaults to 2015, where `panic!` doesn't format).
- **`kv` against C:** Aether's server took about 700 ms to C's 440. Its first version copied each read into a second buffer, which C's doesn't; Aether can read into part of an array (`&var pending[have..have + 4096]`), so it does now, as C's does. That changed little. Without its map, Aether's server took about 430 ms: the map was the gap.
- **Compiled lookups** (SPEC E.6): `get`, `contains_key` and `insert` now probe the map's index in compiled code, `@"aether.mapfind.N"`, matching the runtime's slot layout, so the key's hash and `==` are direct calls LLVM inlines. An insert of a new key calls the runtime's new `aether_rt_map_entry_tagged` with the tag already worked out, so it hashes once; `remove` still goes to the runtime. `bench/hashmap` went from about 450 ms to about 330 ms (Rust about 240); `kv` from about 700 ms to about 640.
- **Tests:** after the map change, the whole suite (555) passes, the runtime's map test too, and clippy is clean.

## Decided

- **No benchmark at many connections yet:** with one task per declared connection, it would measure clients queueing, not Aether.
- **No in-process queue benchmark yet:** a channel's sender can't wait when it's full (`send(x).await` on `block` channels isn't implemented), so a fast producer drops messages, which other languages' queues don't.

## Not done

- **Many connections:** they need per-connection tasks, the guide's `TaskGroup` with `spawn`, planned as the next sitting. Every server benchmark here serves one connection.
- **`kv`'s remaining gap to C:** reading and writing the 8-byte numbers byte by byte, each byte bounds-checked, and the runtime call for each new key.
- **The message queue:** needs a blocking `send`.
- **The append log's remaining gap:** an append still takes the runtime's file-table lock and an `lseek` that C doesn't make.
