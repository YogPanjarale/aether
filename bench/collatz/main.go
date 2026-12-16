// The start below 3,000,000 with the longest Collatz chain, and its length.
package main

import "fmt"

const limit = 3000000

func steps(n uint64) uint64 {
	var count uint64
	for n != 1 {
		if n%2 == 0 {
			n /= 2
		} else {
			n = 3*n + 1
		}
		count++
	}
	return count
}

func main() {
	var best, bestStart uint64
	for start := uint64(1); start < limit; start++ {
		if s := steps(start); s > best {
			best, bestStart = s, start
		}
	}
	fmt.Println(bestStart, best)
}
