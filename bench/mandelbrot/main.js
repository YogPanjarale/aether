// Counts the points of a 1000 x 1000 grid that stay in the Mandelbrot set for 50 iterations.
const SIZE = 1000;
const ITERATIONS = 50;

function inside(cr, ci) {
  let zr = 0.0, zi = 0.0;
  for (let k = 0; k < ITERATIONS; k++) {
    const r2 = zr * zr, i2 = zi * zi;
    if (r2 + i2 > 4.0) return false;
    zi = 2.0 * zr * zi + ci;
    zr = r2 - i2 + cr;
  }
  return true;
}

let count = 0;
for (let y = 0; y < SIZE; y++) {
  const ci = (y * 3.0) / SIZE - 1.5;
  for (let x = 0; x < SIZE; x++) {
    const cr = (x * 3.0) / SIZE - 2.0;
    if (inside(cr, ci)) count++;
  }
}
console.log(count);
