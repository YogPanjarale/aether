// Inserts 1,000,000 keys from a linear congruential sequence into a map,
// then looks each one up and sums the values. Go's built-in map.
package main

import "fmt"

const count = 1000000

func next(x uint64) uint64 {
	return (x*1103515245 + 12345) % 2147483648
}

func main() {
	m := make(map[uint64]uint64)
	x := uint64(1)
	for i := uint64(0); i < count; i++ {
		x = next(x)
		m[x] = i
	}
	var sum uint64
	x = 1
	for i := 0; i < count; i++ {
		x = next(x)
		if v, ok := m[x]; ok {
			sum += v
		}
	}
	fmt.Println(len(m), sum)
}
