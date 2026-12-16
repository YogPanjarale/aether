# The start below 3,000,000 with the longest Collatz chain, and its length.
LIMIT = 3000000


def steps(n):
    count = 0
    while n != 1:
        if n % 2 == 0:
            n //= 2
        else:
            n = 3 * n + 1
        count += 1
    return count


best = 0
best_start = 0
for start in range(1, LIMIT):
    s = steps(start)
    if s > best:
        best = s
        best_start = start
print(best_start, best)
