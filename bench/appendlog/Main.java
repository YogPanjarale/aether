// Appends 20,000 records of 64 bytes to `appendlog.dat`, syncing the file
// to disk after every 100 (group commit), then prints the record count and
// the file's size. The file is removed first, so every run starts empty.
import java.io.FileOutputStream;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;

public class Main {
    static final int RECORDS = 20000;
    static final int BATCH = 100;

    public static void main(String[] args) throws IOException {
        Files.deleteIfExists(Path.of("appendlog.dat"));
        try (FileOutputStream out = new FileOutputStream("appendlog.dat", true)) {
            byte[] record = new byte[64];
            int i = 0;
            while (i < RECORDS) {
                record[0] = (byte) (i & 255);
                record[1] = (byte) ((i >> 8) & 255);
                out.write(record);
                i++;
                if (i % BATCH == 0) out.getFD().sync(); // fsync
            }
            System.out.println(i + " " + Files.size(Path.of("appendlog.dat")));
        }
    }
}
