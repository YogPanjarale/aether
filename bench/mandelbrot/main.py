# Counts the points of a 1000 x 1000 grid that stay in the Mandelbrot set for 50 iterations.
SIZE = 1000
ITERATIONS = 50


def inside(cr, ci):
    zr = 0.0
    zi = 0.0
    for _ in range(ITERATIONS):
        r2 = zr * zr
        i2 = zi * zi
        if r2 + i2 > 4.0:
            return False
        zi = 2.0 * zr * zi + ci
        zr = r2 - i2 + cr
    return True


count = 0
for y in range(SIZE):
    ci = y * 3.0 / SIZE - 1.5
    for x in range(SIZE):
        cr = x * 3.0 / SIZE - 2.0
        if inside(cr, ci):
            count += 1
print(count)
