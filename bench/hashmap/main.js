// Inserts 1,000,000 keys from a linear congruential sequence into a Map,
// then looks each one up and sums the values. The product can pass 2^53,
// so the step keeps only the low 31 bits through Math.imul, which is the
// same value as the other languages' 64-bit arithmetic modulo 2^31.
const COUNT = 1000000;

const next = (x) => (Math.imul(x, 1103515245) + 12345) & 0x7fffffff;

const map = new Map();
let x = 1;
for (let i = 0; i < COUNT; i++) {
  x = next(x);
  map.set(x, i);
}
let sum = 0;
x = 1;
for (let i = 0; i < COUNT; i++) {
  x = next(x);
  const v = map.get(x);
  if (v !== undefined) sum += v;
}
console.log(`${map.size} ${sum}`);
