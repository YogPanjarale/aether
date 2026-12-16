// Counts the primes below 100,000 with the sieve of Eratosthenes, 200 times over.
const N = 100000;
const ROUNDS = 200;

function countPrimes(sieve) {
  sieve.fill(1);
  sieve[0] = 0;
  sieve[1] = 0;
  for (let i = 2; i * i < N; i++) {
    if (sieve[i]) {
      for (let j = i * i; j < N; j += i) sieve[j] = 0;
    }
  }
  let count = 0;
  for (let k = 0; k < N; k++) if (sieve[k]) count++;
  return count;
}

const sieve = new Uint8Array(N);
let total = 0;
for (let r = 0; r < ROUNDS; r++) total += countPrimes(sieve);
console.log(total);
