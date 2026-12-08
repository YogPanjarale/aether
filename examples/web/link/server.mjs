// A small WebSocket server for the example and the tests (RFC 6455: the
// handshake, unfragmented frames, close; no TLS). `serve(onConnect, port)`
// listens on 127.0.0.1 (port 0: a free one) and resolves to
// `{ port, close }`; `onConnect(peer)` gets `peer.send(data)` (a string or
// bytes), `peer.close()` and `peer.onmessage = (data) => ...`.
//
// Run directly (`node server.mjs`), it streams a simulated temperature to
// every page that connects, on port 8090: two bytes each half second, the
// temperature in tenths of a degree, big-endian.
import { createServer } from "node:http";
import { createHash } from "node:crypto";

const GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

function frame(opcode, payload) {
  const n = payload.length;
  const head = n < 126 ? Buffer.from([0x80 | opcode, n])
    : n < 65536 ? Buffer.from([0x80 | opcode, 126, n >> 8, n & 255])
    : (() => { const b = Buffer.alloc(10); b[0] = 0x80 | opcode; b[1] = 127; b.writeBigUInt64BE(BigInt(n), 2); return b; })();
  return Buffer.concat([head, payload]);
}

export function serve(onConnect, port = 0) {
  const server = createServer((_, res) => { res.writeHead(426); res.end(); });
  server.on("upgrade", (req, socket) => {
    const accept = createHash("sha1").update(req.headers["sec-websocket-key"] + GUID).digest("base64");
    socket.write(`HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${accept}\r\n\r\n`);
    const peer = {
      socket,
      onmessage: () => {},
      send(data) {
        socket.write(typeof data === "string" ? frame(1, Buffer.from(data)) : frame(2, Buffer.from(data)));
      },
      close() { socket.write(frame(8, Buffer.alloc(0))); socket.end(); },
    };
    let buf = Buffer.alloc(0);
    socket.on("data", (chunk) => {
      buf = Buffer.concat([buf, chunk]);
      while (buf.length >= 2) {
        const opcode = buf[0] & 15;
        let n = buf[1] & 127, at = 2;
        if (n === 126) { n = buf.readUInt16BE(2); at = 4; } else if (n === 127) { n = Number(buf.readBigUInt64BE(2)); at = 10; }
        if (buf.length < at + 4 + n) return;
        const mask = buf.subarray(at, at + 4);
        const data = Buffer.from(buf.subarray(at + 4, at + 4 + n).map((b, i) => b ^ mask[i % 4]));
        buf = buf.subarray(at + 4 + n);
        if (opcode === 8) { socket.end(); return; }
        if (opcode === 1) peer.onmessage(data.toString());
        else if (opcode === 2) peer.onmessage(new Uint8Array(data));
      }
    });
    socket.on("error", () => {});
    onConnect(peer);
  });
  return new Promise((resolve) => server.listen(port, "127.0.0.1", () => resolve({ port: server.address().port, close: () => server.close() })));
}

if (import.meta.url === `file://${process.argv[1]}`) {
  let tenths = 210;
  const peers = new Set();
  setInterval(() => {
    tenths = Math.max(150, Math.min(300, tenths + Math.round(Math.random() * 6 - 3)));
    for (const p of peers) p.send(new Uint8Array([(tenths >> 8) & 255, tenths & 255]));
  }, 500);
  const { port } = await serve((peer) => {
    peers.add(peer);
    peer.onmessage = (d) => console.log("from the page:", d);
    peer.socket.on("close", () => peers.delete(peer));
  }, 8090);
  console.log(`streaming on ws://127.0.0.1:${port}/`);
}
