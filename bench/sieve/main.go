// Counts the primes below 100,000 with the sieve of Eratosthenes, 200 times over.
package main

import "fmt"

const n = 100000
const rounds = 200

func countPrimes(sieve []bool) int {
	for i := range sieve {
		sieve[i] = true
	}
	sieve[0], sieve[1] = false, false
	for i := 2; i*i < n; i++ {
		if sieve[i] {
			for j := i * i; j < n; j += i {
				sieve[j] = false
			}
		}
	}
	count := 0
	for _, b := range sieve {
		if b {
			count++
		}
	}
	return count
}

func main() {
	sieve := make([]bool, n)
	total := 0
	for r := 0; r < rounds; r++ {
		total += countPrimes(sieve)
	}
	fmt.Println(total)
}
