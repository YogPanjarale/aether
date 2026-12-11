# Sitting 92: TCP sockets

M3's TCP row, sitting 1 of 2.
- **92:** TCP sockets.
- **93:** a server-side WebSocket, from the simulator's bridge (handshake, SHA-1, base64).

**Goal:** a native program can be a TCP server on Linux, on the event loop from sittings 89–91.

**Done when:** a test builds a TCP server for Linux, talks to it over a real connection, and stops it with SIGINT.

## Done

- **`net.tcp`** (SPEC E.12), a standard module written in Aether: `tcp.listen(port)`, `listener.port()`, `listener.accept().await`, `stream.read(&var buf).await`, `stream.write_all(bytes).await` and `close()`, with `Error` `AddressInUse`, `Closed`, `Unsupported` or `Failed`.
- **How the module reaches the runtime:** two things only standard modules may use.
  - **`extern "rt"`** declares the runtime's C function `aether_rt_<name>`.
    - The compiler: AIR `FnKind::ExternRt`, and `compiler/aether_llvm/src/rt.rs` for the call.
    - Narrow integers and `Bool` cross as 32 bits, `Str` and slices as a pointer and a 64-bit length.
    - Elsewhere it's `E0190`.
  - **`io_event(key).await`** waits for the runtime to signal `key`, as `js_event` does in a page.
    - The signal waiting moved from the browser runtime into the shared event loop (`events.rs`), so pages and Linux share it.
    - The dashboard's `.wasm` came out 0.1 KiB smaller; the demo was re-recorded.
    - Standard-only names are no longer offered as "a similar name" to user code.
- **Sockets in the runtime** (`runtime/aether_rt/src/net.rs`):
  - **On Linux:** non-blocking sockets, edge-triggered in the loop's `epoll` instance under a key each; the loop signals the key when `epoll` reports the socket.
    - With nothing scheduled but sockets open, the loop waits for them instead of ending.
    - With no time to wait, it still takes socket events that have already happened.
    - Writes use `MSG_NOSIGNAL`, so a closed connection is an error, not SIGPIPE.
  - **On the simulator** there are no sockets: `listen` returns `Unsupported`.
- **`E1203`:** `import net.tcp` in a program that isn't native, with `aether explain E1203`.
- **`len()` on arrays and slices** (SPEC 5.5), which `write_all` needed.
- **The example, `examples/native/echo`:** an echo server on port 7007. Tried by hand with a client: it echoes, closes and stops on Ctrl-C.
- **Tests:**
  - **UI tests:**
    - `native/tcp`: the echo server on the simulator, which gets `Unsupported`;
    - `native/tcp-web` (`E1203`);
    - `native/extern-rt` (`E0190`);
    - `run/slice-len`.
  - **Build test:** `native_tcp_echoes_on_linux` builds `tests/ui/native/tcp.ae` for Linux, reads the port it chose, and sends 5000 bytes. It checks they all come back over several reads, then the server's log lines, SIGINT and exit code 130.
  - **Totals:** 428 tests pass. fmt and clippy are clean for the host, wasm32, the RP2040 and `os`.
- **Docs:** SPEC 5.5, E.10, E.11, E.12 and the error table; the standard modules in `CLAUDE.md`; the `PLAN.md` check-in.

## Decided

- **The socket API is written in Aether** in the standard module, over a handful of runtime calls, as `net.ws` is over JavaScript. The language decides what waits, and the runtime only answers "would block".
- **Results are codes, not errors from the runtime.** A count or a file descriptor when not negative, or `WOULD_BLOCK`, `CLOSED`, `ADDRESS_IN_USE`, `UNSUPPORTED` or `FAILED`. The module turns them into `Result`s.
- **`listen` takes only a port** and binds every IPv4 address. The guide's `ip"..."` literals don't exist yet.
- **Handles are `Copy`** and closed explicitly, as `net.ws`'s `Socket`. Closing them when dropped needs drop glue for standard types, which isn't worth it before there's a second owner of a handle.

## Not done

- **One connection at a time per task:** a server can't yet start a task per connection (the guide's `TaskGroup`). Several async tasks can each serve one.
- **Missing pieces:** `connect`, other addresses, IPv6, UDP, timeouts (`with_timeout`) and the guide's `W1101` warning for reads without one.
- **The `net` effect:** functions in `net.tcp` don't declare it yet.
- **Sitting 93:** the server-side WebSocket.
