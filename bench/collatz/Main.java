// The start below 3,000,000 with the longest Collatz chain, and its length.
public class Main {
    static final long LIMIT = 3000000;

    static long steps(long n) {
        long count = 0;
        while (n != 1) {
            n = n % 2 == 0 ? n / 2 : 3 * n + 1;
            count++;
        }
        return count;
    }

    public static void main(String[] args) {
        long best = 0, bestStart = 0;
        for (long start = 1; start < LIMIT; start++) {
            long s = steps(start);
            if (s > best) {
                best = s;
                bestStart = start;
            }
        }
        System.out.println(bestStart + " " + best);
    }
}
