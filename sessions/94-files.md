# Sitting 94: files

M3's files row, sitting 1 of 3.

| Sitting | Work |
| --- | --- |
| 94 | Files: `io.fs` |
| 95 | Durability: `file.sync()`, and `append` giving a `Pending` token that only a sync turns into `Durable`. Acknowledging a write that isn't durable is `E1505` (the guide's message) |
| 96 | `Durable.assume(pending, policy)` for written-down trade-offs, `aether report assumptions` listing them, and an example: a store-and-forward log |

**Goal:** a native program can read and write files, on the simulator and on Linux.

**Done when:** one program writes, appends, reads and removes a file with the same results on both, in a test.

## Done

- **`io.fs`** (SPEC E.14), a standard module written in Aether over `extern "rt"`, as `net.tcp` is:
  - `fs.open(path, Access.Read | Write | Append)`;
  - `file.read`, `read_at`, `write`, `write_str`, `size` and `close`;
  - `fs.remove(path)`;
  - errors `NotFound`, `PermissionDenied` and `Failed`.
- **The runtime's files** (`runtime/aether_rt/src/fs.rs`):
  - A table of open files over `std::fs`, shared by the simulator and Linux; handles are reused after `close`.
  - It already has `aether_rt_fs_sync` (`fsync`) for sitting 95.
  - A unit test covers write, append, sync, size, read, read at an offset, a write refused on a read-only file, a closed handle, remove and a missing file.
- **`io` is a standard root, as `net` is:** a project's own module can't be called `io` now.
- **`E1203`** now covers `io.fs`. Its label and help fit files ("files need an operating system"), and its explanation covers all three modules.
- **Tests:**
  - **UI test:** `native/fs-realtime` (`E1203`).
  - **Build test:** `files_work_on_the_simulator_and_linux` runs `compiler/aether/tests/files.ae` in a temporary directory on both. It checks the same five lines and that the program leaves no file behind.
  - **Totals:** 435 tests pass. fmt and clippy are clean for the host, wasm32, the RP2040 and `os`.
- **Docs:**
  - SPEC E.10, E.12 and E.14. Its example was checked with `aether check`.
  - The standard modules in `CLAUDE.md`, and the `PLAN.md` check-in.

## Decided

- **Calls block for now,** though the functions are `async`. A regular file is always "ready" to `epoll`, so a non-blocking loop gains nothing, and a local file's read or write is short. Code written against `io.fs` won't change when a background runtime (the guide's `io_uring`) arrives.
- **Buffers are borrowed, not moved in.** The guide moves them in because the kernel owns them until an `io_uring` operation completes. With calls that finish before returning, a borrow is safe; moving buffers in comes with `io_uring`.
- **The simulator uses real files,** the same as Linux. A simulated file system would need a model of its own and gain nothing for a ground station's storage.
- **Three access modes,** not the guide's `access:` and `create:` arguments: Aether has no named arguments yet.

## Not done

- **Sittings 95 and 96,** as in the table above.
- **Not handled yet:** directories, metadata other than the size, renaming, and paths that aren't UTF-8.
