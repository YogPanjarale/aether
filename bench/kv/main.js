// The `kv` benchmark's server: a key-value store on port 7312 for one
// connection, with fixed-size binary requests (see `client.rs`), kept in
// a Map. Keys and values stay below 2^32, so each is read as two 32-bit
// halves into a plain number.
const net = require("net");

const map = new Map();
const server = net.createServer((conn) => {
  server.close(); // one connection only
  let pending = Buffer.alloc(0);
  conn.on("data", (data) => {
    pending = pending.length ? Buffer.concat([pending, data]) : data;
    const count = Math.floor(pending.length / 16);
    const out = Buffer.alloc(count * 8);
    for (let i = 0; i < count; i++) {
      const at = i * 16;
      const key = pending.readUInt32LE(at) + pending.readUInt32LE(at + 4) * 2 ** 32;
      const value = pending.readUInt32LE(at + 8) + pending.readUInt32LE(at + 12) * 2 ** 32;
      const old = map.get(key);
      if (value !== 0) map.set(key, value);
      const r = old === undefined ? 0 : old;
      out.writeUInt32LE(r % 2 ** 32, i * 8);
      out.writeUInt32LE(Math.floor(r / 2 ** 32), i * 8 + 4);
    }
    pending = pending.subarray(count * 16);
    if (count) conn.write(out);
  });
  conn.on("end", () => conn.end());
});
server.listen(7312);
