# Inserts 1,000,000 keys from a linear congruential sequence into a dict,
# then looks each one up and sums the values.
COUNT = 1000000


def next_key(x):
    return (x * 1103515245 + 12345) % 2147483648


m = {}
x = 1
for i in range(COUNT):
    x = next_key(x)
    m[x] = i
total = 0
x = 1
for _ in range(COUNT):
    x = next_key(x)
    v = m.get(x)
    if v is not None:
        total += v
print(len(m), total)
