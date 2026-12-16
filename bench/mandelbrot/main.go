// Counts the points of a 1000 x 1000 grid that stay in the Mandelbrot set for 50 iterations.
package main

import "fmt"

const size = 1000
const iterations = 50

func inside(cr, ci float64) bool {
	zr, zi := 0.0, 0.0
	for k := 0; k < iterations; k++ {
		r2, i2 := zr*zr, zi*zi
		if r2+i2 > 4.0 {
			return false
		}
		zi = 2.0*zr*zi + ci
		zr = r2 - i2 + cr
	}
	return true
}

func main() {
	count := 0
	for y := 0; y < size; y++ {
		ci := float64(y)*3.0/float64(size) - 1.5
		for x := 0; x < size; x++ {
			cr := float64(x)*3.0/float64(size) - 2.0
			if inside(cr, ci) {
				count++
			}
		}
	}
	fmt.Println(count)
}
