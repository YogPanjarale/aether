// The `conns` benchmark's server: accepts 100 connections on port 7313 and
// serves each on a thread of its own, sending back whatever it's sent
// until the client closes it; exits when all 100 have closed.
import java.io.InputStream;
import java.io.OutputStream;
import java.net.ServerSocket;
import java.net.Socket;
import java.util.ArrayList;

public class Main {
    public static void main(String[] args) throws Exception {
        ServerSocket l = new ServerSocket(7313);
        ArrayList<Thread> threads = new ArrayList<>();
        for (int i = 0; i < 100; i++) {
            Socket c = l.accept();
            Thread t = new Thread(() -> {
                try (c) {
                    InputStream in = c.getInputStream();
                    OutputStream out = c.getOutputStream();
                    byte[] buf = new byte[4096];
                    for (;;) {
                        int n = in.read(buf);
                        if (n <= 0) break;
                        out.write(buf, 0, n);
                    }
                } catch (Exception e) {
                }
            });
            t.start();
            threads.add(t);
        }
        l.close();
        for (Thread t : threads) t.join();
    }
}
