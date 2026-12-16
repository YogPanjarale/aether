# The `kv` benchmark's server: a key-value store on port 7312 for one
# connection, with fixed-size binary requests (see `client.rs`), kept in
# a dict.
import socket
import struct

listener = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
listener.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
listener.bind(("0.0.0.0", 7312))
listener.listen(128)
conn, _ = listener.accept()
store = {}
pending = b""
while True:
    data = conn.recv(4096)
    if not data:
        break
    pending += data
    count = len(pending) // 16
    out = bytearray()
    for key, value in struct.iter_unpack("<QQ", pending[: count * 16]):
        old = store.get(key, 0)
        if value:
            store[key] = value
        out += struct.pack("<Q", old)
    pending = pending[count * 16 :]
    conn.sendall(out)
conn.close()
listener.close()
