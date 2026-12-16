// Counts the primes below 100,000 with the sieve of Eratosthenes, 200 times over.
public class Main {
    static final int N = 100000;
    static final int ROUNDS = 200;

    static int countPrimes(boolean[] sieve) {
        java.util.Arrays.fill(sieve, true);
        sieve[0] = false;
        sieve[1] = false;
        for (int i = 2; i * i < N; i++) {
            if (sieve[i]) {
                for (int j = i * i; j < N; j += i) sieve[j] = false;
            }
        }
        int count = 0;
        for (int k = 0; k < N; k++) if (sieve[k]) count++;
        return count;
    }

    public static void main(String[] args) {
        boolean[] sieve = new boolean[N];
        long total = 0;
        for (int r = 0; r < ROUNDS; r++) total += countPrimes(sieve);
        System.out.println(total);
    }
}
