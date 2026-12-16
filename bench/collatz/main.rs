// The start below 3,000,000 with the longest Collatz chain, and its length.
const LIMIT: u64 = 3_000_000;

fn steps(mut n: u64) -> u64 {
    let mut count = 0;
    while n != 1 {
        n = if n % 2 == 0 { n / 2 } else { 3 * n + 1 };
        count += 1;
    }
    count
}

fn main() {
    let (mut best, mut best_start) = (0, 0);
    for start in 1..LIMIT {
        let s = steps(start);
        if s > best {
            best = s;
            best_start = start;
        }
    }
    println!("{best_start} {best}");
}
