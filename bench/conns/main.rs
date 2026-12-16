// The `conns` benchmark's server: accepts 100 connections on port 7313 and
// serves each on a thread of its own, sending back whatever it's sent
// until the client closes it; exits when all 100 have closed.
use std::io::{Read, Write};
use std::net::TcpListener;

fn main() {
    let l = TcpListener::bind("0.0.0.0:7313").unwrap();
    let mut threads = Vec::new();
    for _ in 0..100 {
        let (mut c, _) = l.accept().unwrap();
        threads.push(std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            loop {
                let n = match c.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => n,
                };
                if c.write_all(&buf[..n]).is_err() {
                    break;
                }
            }
        }));
    }
    for t in threads {
        t.join().unwrap();
    }
}
