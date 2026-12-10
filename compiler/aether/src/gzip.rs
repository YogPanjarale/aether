//! A small gzip compressor (RFC 1951 and 1952), so the size report and the
//! `download` budget can say how big a page's files are once a server
//! compresses them, without a dependency.
//!
//! LZ77 with hash chains and one step of lazy matching, then a dynamic
//! Huffman block per 32768 symbols. Its output is a little larger than
//! `gzip -9`'s (SPEC D.9 says by how much on the examples).

/// `data` compressed as a gzip file.
pub fn gzip(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 2, 255];
    out.extend(deflate(data));
    out.extend(crc32(data).to_le_bytes());
    out.extend((data.len() as u32).to_le_bytes());
    out
}

/// CRC-32 (IEEE), as gzip's trailer needs.
pub fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (i, t) in table.iter_mut().enumerate() {
        let mut c = i as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
        }
        *t = c;
    }
    let mut c = !0u32;
    for &b in data {
        c = table[((c ^ u32::from(b)) & 0xFF) as usize] ^ (c >> 8);
    }
    !c
}

#[derive(Clone, Copy)]
enum Token {
    Literal(u8),
    Match { len: u16, dist: u16 },
}

const WINDOW: usize = 32768;
const MIN_MATCH: usize = 3;
const MAX_MATCH: usize = 258;
const MAX_CHAIN: usize = 256;
const BLOCK: usize = 32768;

const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195,
    227, 258,
];
const LEN_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073,
    4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13,
];
/// The order code-length code lengths are written in.
const CL_ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

/// The last index whose base is at most `v`.
fn code_of(bases: &[u16], v: u16) -> usize {
    bases.iter().rposition(|&b| b <= v).unwrap_or(0)
}

/// Raw DEFLATE.
fn deflate(data: &[u8]) -> Vec<u8> {
    let tokens = lz77(data);
    let mut w = Bits::default();
    if tokens.is_empty() {
        block(&mut w, &[], true);
    }
    let blocks: Vec<&[Token]> = tokens.chunks(BLOCK).collect();
    for (i, b) in blocks.iter().enumerate() {
        block(&mut w, b, i + 1 == blocks.len());
    }
    w.finish()
}

fn hash(data: &[u8], i: usize) -> usize {
    let v = (u32::from(data[i]) << 16) | (u32::from(data[i + 1]) << 8) | u32::from(data[i + 2]);
    (v.wrapping_mul(2_654_435_761) >> 17) as usize
}

fn lz77(data: &[u8]) -> Vec<Token> {
    let n = data.len();
    let mut head = vec![usize::MAX; 1 << 15];
    let mut prev = vec![usize::MAX; n];
    let mut tokens = Vec::new();
    let insert = |head: &mut Vec<usize>, prev: &mut Vec<usize>, i: usize| {
        if i + MIN_MATCH <= n {
            let h = hash(data, i);
            prev[i] = head[h];
            head[h] = i;
        }
    };
    let longest = |head: &Vec<usize>, prev: &Vec<usize>, i: usize| -> (usize, usize) {
        if i + MIN_MATCH > n {
            return (0, 0);
        }
        let max = MAX_MATCH.min(n - i);
        let (mut best, mut dist) = (0, 0);
        let mut j = head[hash(data, i)];
        let mut chain = 0;
        while j != usize::MAX && i - j <= WINDOW && chain < MAX_CHAIN {
            if data[j + best.min(max - 1)] == data[i + best.min(max - 1)] {
                let mut l = 0;
                while l < max && data[j + l] == data[i + l] {
                    l += 1;
                }
                if l > best {
                    best = l;
                    dist = i - j;
                    if l == max {
                        break;
                    }
                }
            }
            j = prev[j];
            chain += 1;
        }
        if best >= MIN_MATCH { (best, dist) } else { (0, 0) }
    };
    let mut i = 0;
    while i < n {
        let (len, dist) = longest(&head, &prev, i);
        if len == 0 {
            tokens.push(Token::Literal(data[i]));
            insert(&mut head, &mut prev, i);
            i += 1;
            continue;
        }
        // Lazy: a longer match one byte on wins.
        insert(&mut head, &mut prev, i);
        let (next, _) = longest(&head, &prev, i + 1);
        if next > len {
            tokens.push(Token::Literal(data[i]));
            i += 1;
            continue;
        }
        tokens.push(Token::Match {
            len: len as u16,
            dist: dist as u16,
        });
        for k in i + 1..i + len {
            insert(&mut head, &mut prev, k);
        }
        i += len;
    }
    tokens
}

/// One dynamic-Huffman block.
fn block(w: &mut Bits, tokens: &[Token], last: bool) {
    let mut lit = [0u32; 286];
    let mut dist = [0u32; 30];
    for t in tokens {
        match *t {
            Token::Literal(b) => lit[usize::from(b)] += 1,
            Token::Match { len, dist: d } => {
                lit[257 + code_of(&LEN_BASE, len)] += 1;
                dist[code_of(&DIST_BASE, d)] += 1;
            }
        }
    }
    lit[256] += 1;
    if dist.iter().all(|&f| f == 0) {
        dist[0] = 1;
    }
    let lit_len = lengths(&lit, 15);
    let dist_len = lengths(&dist, 15);
    let hlit = 257.max(lit_len.iter().rposition(|&l| l > 0).map_or(0, |p| p + 1));
    let hdist = 1.max(dist_len.iter().rposition(|&l| l > 0).map_or(0, |p| p + 1));
    let mut all: Vec<u8> = lit_len[..hlit].to_vec();
    all.extend_from_slice(&dist_len[..hdist]);
    // Run-length code the lengths: (symbol, extra value, extra bits).
    let mut runs: Vec<(u8, u32, u32)> = Vec::new();
    let mut i = 0;
    while i < all.len() {
        let l = all[i];
        let mut run = 1;
        while i + run < all.len() && all[i + run] == l {
            run += 1;
        }
        let mut left = run;
        if l == 0 {
            while left >= 11 {
                let k = left.min(138);
                runs.push((18, (k - 11) as u32, 7));
                left -= k;
            }
            if left >= 3 {
                runs.push((17, (left - 3) as u32, 3));
                left = 0;
            }
        } else {
            runs.push((l, 0, 0));
            left -= 1;
            while left >= 3 {
                let k = left.min(6);
                runs.push((16, (k - 3) as u32, 2));
                left -= k;
            }
        }
        for _ in 0..left {
            runs.push((l, 0, 0));
        }
        i += run;
    }
    let mut cl = [0u32; 19];
    for &(s, _, _) in &runs {
        cl[usize::from(s)] += 1;
    }
    let cl_len = lengths(&cl, 7);
    let hclen = 4.max(CL_ORDER.iter().rposition(|&s| cl_len[s] > 0).map_or(0, |p| p + 1));

    w.put(u32::from(last), 1);
    w.put(2, 2);
    w.put((hlit - 257) as u32, 5);
    w.put((hdist - 1) as u32, 5);
    w.put((hclen - 4) as u32, 4);
    for &s in &CL_ORDER[..hclen] {
        w.put(u32::from(cl_len[s]), 3);
    }
    let cl_codes = codes(&cl_len);
    for &(s, extra, bits) in &runs {
        w.code(cl_codes[usize::from(s)], cl_len[usize::from(s)]);
        w.put(extra, bits);
    }
    let lit_codes = codes(&lit_len);
    let dist_codes = codes(&dist_len);
    for t in tokens {
        match *t {
            Token::Literal(b) => w.code(lit_codes[usize::from(b)], lit_len[usize::from(b)]),
            Token::Match { len, dist: d } => {
                let c = code_of(&LEN_BASE, len);
                w.code(lit_codes[257 + c], lit_len[257 + c]);
                w.put(u32::from(len - LEN_BASE[c]), u32::from(LEN_EXTRA[c]));
                let c = code_of(&DIST_BASE, d);
                w.code(dist_codes[c], dist_len[c]);
                w.put(u32::from(d - DIST_BASE[c]), u32::from(DIST_EXTRA[c]));
            }
        }
    }
    w.code(lit_codes[256], lit_len[256]);
}

/// Huffman code lengths no longer than `limit`: frequencies are halved
/// until the tree fits.
fn lengths(freq: &[u32], limit: u8) -> Vec<u8> {
    let mut f: Vec<u64> = freq.iter().map(|&x| u64::from(x)).collect();
    loop {
        let l = tree(&f);
        if l.iter().all(|&x| x <= limit) {
            return l;
        }
        for x in f.iter_mut().filter(|x| **x > 0) {
            *x = (*x / 2).max(1);
        }
    }
}

/// Unlimited Huffman code lengths; one used symbol gets length 1.
fn tree(freq: &[u64]) -> Vec<u8> {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;
    let mut len = vec![0u8; freq.len()];
    let used: Vec<usize> = (0..freq.len()).filter(|&i| freq[i] > 0).collect();
    if used.len() == 1 {
        len[used[0]] = 1;
        return len;
    }
    // Nodes: leaves first, then internal nodes; `parent` links them.
    let mut parent: Vec<usize> = vec![usize::MAX; used.len()];
    let mut heap: BinaryHeap<Reverse<(u64, usize)>> = used
        .iter()
        .enumerate()
        .map(|(k, &i)| Reverse((freq[i], k)))
        .collect();
    while heap.len() > 1 {
        let Reverse((a, x)) = heap.pop().unwrap();
        let Reverse((b, y)) = heap.pop().unwrap();
        let node = parent.len();
        parent.push(usize::MAX);
        parent[x] = node;
        parent[y] = node;
        heap.push(Reverse((a + b, node)));
    }
    for (k, &i) in used.iter().enumerate() {
        let mut d = 0u8;
        let mut n = k;
        while parent[n] != usize::MAX {
            n = parent[n];
            d += 1;
        }
        len[i] = d;
    }
    len
}

/// Canonical codes from lengths (RFC 1951 3.2.2).
fn codes(len: &[u8]) -> Vec<u32> {
    let mut count = [0u32; 16];
    for &l in len {
        count[usize::from(l)] += 1;
    }
    count[0] = 0;
    let mut next = [0u32; 16];
    let mut code = 0;
    for bits in 1..16 {
        code = (code + count[bits - 1]) << 1;
        next[bits] = code;
    }
    len.iter()
        .map(|&l| {
            if l == 0 {
                0
            } else {
                let c = next[usize::from(l)];
                next[usize::from(l)] += 1;
                c
            }
        })
        .collect()
}

/// Bits, least significant first.
#[derive(Default)]
struct Bits {
    out: Vec<u8>,
    acc: u64,
    n: u32,
}

impl Bits {
    fn put(&mut self, v: u32, bits: u32) {
        self.acc |= u64::from(v) << self.n;
        self.n += bits;
        while self.n >= 8 {
            self.out.push(self.acc as u8);
            self.acc >>= 8;
            self.n -= 8;
        }
    }

    /// A Huffman code, most significant bit first.
    fn code(&mut self, code: u32, len: u8) {
        let rev = code.reverse_bits() >> (32 - u32::from(len));
        self.put(rev, u32::from(len));
    }

    fn finish(mut self) -> Vec<u8> {
        if self.n > 0 {
            self.out.push(self.acc as u8);
        }
        self.out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Decompresses with the system's `gzip`, where there is one.
    fn gunzip(z: &[u8]) -> Option<Vec<u8>> {
        use std::io::Write;
        let mut child = std::process::Command::new("gzip")
            .arg("-dc")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .ok()?;
        child.stdin.take()?.write_all(z).ok()?;
        let out = child.wait_with_output().ok()?;
        assert!(out.status.success(), "gzip refused the stream");
        Some(out.stdout)
    }

    #[test]
    fn crc32_of_known_values() {
        assert_eq!(crc32(b""), 0);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn gzip_round_trips() {
        let mut text = Vec::new();
        for i in 0..20000u32 {
            text.extend(format!("line {i} of some text, {} \n", i % 17).bytes());
        }
        // Bytes that don't repeat, for literals of every value.
        let mut noise = Vec::new();
        let mut x = 12345u32;
        for _ in 0..70000 {
            x = x.wrapping_mul(1_103_515_245).wrapping_add(12345);
            noise.push((x >> 16) as u8);
        }
        for data in [&b""[..], b"a", b"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", &text, &noise] {
            let z = gzip(data);
            if let Some(back) = gunzip(&z) {
                assert_eq!(back, data);
            }
        }
        // Repetitive text compresses well.
        assert!(gzip(&text).len() * 5 < text.len());
    }
}
