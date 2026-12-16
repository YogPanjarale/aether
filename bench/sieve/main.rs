// Counts the primes below 100,000 with the sieve of Eratosthenes, 200 times over.
const N: usize = 100_000;
const ROUNDS: usize = 200;

fn count_primes(sieve: &mut [bool; N]) -> usize {
    for x in sieve.iter_mut() {
        *x = true;
    }
    sieve[0] = false;
    sieve[1] = false;
    let mut i = 2;
    while i * i < N {
        if sieve[i] {
            let mut j = i * i;
            while j < N {
                sieve[j] = false;
                j += i;
            }
        }
        i += 1;
    }
    sieve.iter().filter(|&&b| b).count()
}

fn main() {
    let mut sieve = [false; N];
    let mut total = 0;
    for _ in 0..ROUNDS {
        total += count_primes(&mut sieve);
    }
    println!("{total}");
}
