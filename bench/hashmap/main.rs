// Inserts 1,000,000 keys from a linear congruential sequence into a HashMap,
// then looks each one up and sums the values. Rust's std map (SipHash).
use std::collections::HashMap;

const COUNT: u64 = 1_000_000;

fn next(x: u64) -> u64 {
    (x * 1103515245 + 12345) % 2147483648
}

fn main() {
    let mut map = HashMap::new();
    let mut x = 1;
    for i in 0..COUNT {
        x = next(x);
        map.insert(x, i);
    }
    let mut sum = 0u64;
    x = 1;
    for _ in 0..COUNT {
        x = next(x);
        if let Some(v) = map.get(&x) {
            sum += v;
        }
    }
    println!("{} {sum}", map.len());
}
