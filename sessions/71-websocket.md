# Sitting 71: `net.ws`

**Goal:** a program in a web page connects to a WebSocket server, and sends and receives messages (PLAN's "WebSocket client").

**Done when:** `import net.ws` works in a web page, and a program exchanges text and binary messages with a real server in Node.

## Done

- **`net.ws`** (`aether_resolve/std/net/ws.ae`), the second standard module written in Aether, and `net` as a standard root:
  - `ws.connect(url).await -> Result<Socket, Error>`;
  - `send_text`, `send_binary` and `close`;
  - `recv(&var buf).await -> Message`, one of `Text(n)`, `Binary(n)`, `TooBig(n)` or `Closed`.
- **Loader:** supplies its JavaScript. Each socket has a message queue and a signal key; the opening, each message, an error and the close signal it, with the same keys as `web.dom` (D.6).
- **Boundary:** a standard module may give JavaScript `&var [T]` of numbers to fill during a call; that's how `recv` copies a message into the program's buffer. In a program's own `extern "js"` block it's still `E1201`.
- **Outside a web page:** `import net.ws` is `E1202`, like `web.dom`.

**Decided:**
- **The buffer belongs to the program.** The guide's `Socket<frame = 4 KiB>` needs a type parameter with a size, and its `Text(t)` a string made from received bytes; Aether has neither yet. `recv` takes the buffer and gives a length instead.
- **Messages wait in a queue.** DOM events while a task isn't waiting are missed, but a message from a server shouldn't be.
- **Sends don't wait.** The browser queues them, and they return `Err(Closed)` on a socket that isn't open.
