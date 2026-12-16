// Counts the primes below 100,000 with the sieve of Eratosthenes, 200 times over.
#include <stdbool.h>
#include <stdio.h>
#include <stddef.h>

#define N 100000
#define ROUNDS 200

static size_t count_primes(bool *sieve) {
    for (size_t i = 0; i < N; i++) sieve[i] = true;
    sieve[0] = false;
    sieve[1] = false;
    for (size_t i = 2; i * i < N; i++) {
        if (sieve[i]) {
            for (size_t j = i * i; j < N; j += i) sieve[j] = false;
        }
    }
    size_t count = 0;
    for (size_t k = 0; k < N; k++) count += sieve[k];
    return count;
}

int main(void) {
    static bool sieve[N];
    size_t total = 0;
    for (int r = 0; r < ROUNDS; r++) total += count_primes(sieve);
    printf("%zu\n", total);
    return 0;
}
