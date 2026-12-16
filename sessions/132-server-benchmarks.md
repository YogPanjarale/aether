# Sitting 132: benchmarks for servers

The owner wants Aether for databases, message queues and networking, with benchmarks that show it. Four were proposed: TCP echo, a key-value server, an append log, and a message queue. Looking at the code first showed that an Aether program serves only as many connections at once as it declares tasks: there's no `TaskGroup`, `spawn` or `bind_reuse_port` yet (the guide's `databases/kv-store.md` uses them), and no `select`. The owner agreed to benchmark what works today (the append log, an in-process queue, and TCP echo and a key-value server with one connection) and to plan per-connection tasks as the next sitting. They gave this sitting 20 minutes.

**Done when:** the benchmarks that are fair today are in `bench/` in every language, and what blocks the others is written down.

## Done

- **`bench/appendlog`:** appends 20,000 records of 64 bytes to a new file and syncs after every 100 (group commit), in Aether, C, Rust, Go, Java, JavaScript and Python. Every version calls `fsync`. The runner now runs programs in their build folder, since this one writes a file.
- **The finding:** first results had Aether at 634 ms against C's 530 and Rust's 525 (3 runs). Without the syncs, Aether's 20,000 appends took about 145 ms against C's 43. Each `append` wrote, then asked for the file's length with `fstat` for its `Pending`.
- **The fix:** a runtime `aether_rt_fs_append` writes and returns the position, which `O_APPEND` leaves at the file's end. The runtime now remembers which files were opened to append; for a file opened with `Write` it still asks for the length, since a `read_at` can leave its position anywhere. The unsynced appends now take about 65 ms. SPEC E.13 says so.

- **Tests:** fmt and clippy are clean, and the runtime's file test passes. In the full suite, 554 tests passed and `the_batcher_runs_and_stops_on_sigint` failed once with a `TimingFault`: its 10 ms periodic task missed a deadline while every test ran at once. It passed on its own three times out of three.

## Decided

- **No benchmark at many connections yet:** with one task per declared connection, it would measure clients queueing, not Aether.
- **No in-process queue benchmark yet:** a channel's sender can't wait when it's full (`send(x).await` on `block` channels isn't implemented), so a fast producer drops messages, which other languages' queues don't.

## Not done

- **TCP echo and the key-value server with one connection:** agreed with the owner, but not reached in the 20 minutes. Many connections need per-connection tasks, the guide's `TaskGroup` with `spawn`, planned as the next sitting.
- **The message queue:** needs a blocking `send`.
- **The append log's remaining gap:** an append still takes the runtime's file-table lock and an `lseek` that C doesn't make.
