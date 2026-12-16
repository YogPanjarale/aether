// The start below 3,000,000 with the longest Collatz chain, and its length.
// Every value stays below 2^53, so plain numbers are exact.
const LIMIT = 3000000;

function steps(n) {
  let count = 0;
  while (n !== 1) {
    n = n % 2 === 0 ? n / 2 : 3 * n + 1;
    count++;
  }
  return count;
}

let best = 0, bestStart = 0;
for (let start = 1; start < LIMIT; start++) {
  const s = steps(start);
  if (s > best) {
    best = s;
    bestStart = start;
  }
}
console.log(`${bestStart} ${best}`);
