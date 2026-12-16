// Inserts 1,000,000 keys from a linear congruential sequence into a
// HashMap, then looks each one up and sums the values. Java's HashMap,
// with boxed Long keys and values.
import java.util.HashMap;

public class Main {
    static final int COUNT = 1000000;

    static long next(long x) {
        return (x * 1103515245L + 12345L) % 2147483648L;
    }

    public static void main(String[] args) {
        HashMap<Long, Long> map = new HashMap<>();
        long x = 1;
        for (long i = 0; i < COUNT; i++) {
            x = next(x);
            map.put(x, i);
        }
        long sum = 0;
        x = 1;
        for (int i = 0; i < COUNT; i++) {
            x = next(x);
            Long v = map.get(x);
            if (v != null) sum += v;
        }
        System.out.println(map.size() + " " + sum);
    }
}
