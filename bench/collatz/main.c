// The start below 3,000,000 with the longest Collatz chain, and its length.
#include <stdint.h>
#include <stdio.h>

#define LIMIT 3000000

static uint64_t steps(uint64_t n) {
    uint64_t count = 0;
    while (n != 1) {
        n = n % 2 == 0 ? n / 2 : 3 * n + 1;
        count++;
    }
    return count;
}

int main(void) {
    uint64_t best = 0, best_start = 0;
    for (uint64_t start = 1; start < LIMIT; start++) {
        uint64_t s = steps(start);
        if (s > best) {
            best = s;
            best_start = start;
        }
    }
    printf("%llu %llu\n", (unsigned long long)best_start, (unsigned long long)best);
    return 0;
}
