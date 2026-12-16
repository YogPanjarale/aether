// The `kv` benchmark's server: a key-value store on port 7312 for one
// connection, with fixed-size binary requests (see `client.rs`), kept in
// a HashMap with boxed Long keys and values.
import java.io.InputStream;
import java.io.OutputStream;
import java.net.InetSocketAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.HashMap;

public class Main {
    public static void main(String[] args) throws Exception {
        try (ServerSocket listener = new ServerSocket()) {
            listener.setReuseAddress(true);
            listener.bind(new InetSocketAddress(7312));
            try (Socket conn = listener.accept()) {
                InputStream in = conn.getInputStream();
                OutputStream out = conn.getOutputStream();
                HashMap<Long, Long> map = new HashMap<>();
                byte[] pending = new byte[4096 + 16];
                ByteBuffer req = ByteBuffer.wrap(pending).order(ByteOrder.LITTLE_ENDIAN);
                byte[] reply = new byte[2056];
                ByteBuffer rep = ByteBuffer.wrap(reply).order(ByteOrder.LITTLE_ENDIAN);
                int have = 0;
                while (true) {
                    int n = in.read(pending, have, 4096);
                    if (n <= 0) break;
                    have += n;
                    int at = 0, o = 0;
                    for (; at + 16 <= have; at += 16) {
                        long key = req.getLong(at), value = req.getLong(at + 8);
                        Long r = value == 0 ? map.get(key) : map.put(key, value);
                        rep.putLong(o, r == null ? 0 : r);
                        o += 8;
                    }
                    System.arraycopy(pending, at, pending, 0, have - at);
                    have -= at;
                    out.write(reply, 0, o);
                }
            }
        }
    }
}
