// The `kv` benchmark's server: a key-value store on port 7312 for one
// connection, with fixed-size binary requests (see `client.rs`), kept in
// the standard `HashMap` with its default hasher.
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpListener;

fn main() {
    let listener = TcpListener::bind("0.0.0.0:7312").unwrap();
    let (mut conn, _) = listener.accept().unwrap();
    let mut map: HashMap<u64, u64> = HashMap::new();
    let mut pending = vec![0u8; 4096 + 16];
    let mut out = Vec::with_capacity(2056);
    let mut have = 0;
    loop {
        let n = match conn.read(&mut pending[have..have + 4096]) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        have += n;
        let mut at = 0;
        out.clear();
        while at + 16 <= have {
            let key = u64::from_le_bytes(pending[at..at + 8].try_into().unwrap());
            let value = u64::from_le_bytes(pending[at + 8..at + 16].try_into().unwrap());
            let reply = if value == 0 { map.get(&key).copied() } else { map.insert(key, value) };
            out.extend_from_slice(&reply.unwrap_or(0).to_le_bytes());
            at += 16;
        }
        pending.copy_within(at..have, 0);
        have -= at;
        if conn.write_all(&out).is_err() {
            break;
        }
    }
}
