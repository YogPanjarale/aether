# Counts the primes below 100,000 with the sieve of Eratosthenes, 200 times over.
N = 100000
ROUNDS = 200


def count_primes(sieve):
    for i in range(N):
        sieve[i] = True
    sieve[0] = False
    sieve[1] = False
    i = 2
    while i * i < N:
        if sieve[i]:
            for j in range(i * i, N, i):
                sieve[j] = False
        i += 1
    count = 0
    for k in range(N):
        if sieve[k]:
            count += 1
    return count


sieve = [False] * N
total = 0
for _ in range(ROUNDS):
    total += count_primes(sieve)
print(total)
