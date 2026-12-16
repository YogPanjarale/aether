// Counts the points of a 1000 x 1000 grid that stay in the Mandelbrot set for 50 iterations.
const SIZE: i32 = 1000;
const ITERATIONS: i32 = 50;

fn inside(cr: f64, ci: f64) -> bool {
    let (mut zr, mut zi) = (0.0f64, 0.0f64);
    for _ in 0..ITERATIONS {
        let (r2, i2) = (zr * zr, zi * zi);
        if r2 + i2 > 4.0 {
            return false;
        }
        zi = 2.0 * zr * zi + ci;
        zr = r2 - i2 + cr;
    }
    true
}

fn main() {
    let mut count = 0;
    for y in 0..SIZE {
        let ci = y as f64 * 3.0 / SIZE as f64 - 1.5;
        for x in 0..SIZE {
            let cr = x as f64 * 3.0 / SIZE as f64 - 2.0;
            if inside(cr, ci) {
                count += 1;
            }
        }
    }
    println!("{count}");
}
