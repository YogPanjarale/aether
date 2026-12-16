# The `echo` benchmark's server: accepts one connection on port 7311,
# sends back whatever it's sent until the client closes it, then exits.
import socket

listener = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
listener.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
listener.bind(("0.0.0.0", 7311))
listener.listen(128)
conn, _ = listener.accept()
while True:
    data = conn.recv(4096)
    if not data:
        break
    conn.sendall(data)
conn.close()
listener.close()
