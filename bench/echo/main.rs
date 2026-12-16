// The `echo` benchmark's server: accepts one connection on port 7311,
// sends back whatever it's sent until the client closes it, then exits.
use std::io::{Read, Write};
use std::net::TcpListener;

fn main() {
    let listener = TcpListener::bind("0.0.0.0:7311").unwrap();
    let (mut conn, _) = listener.accept().unwrap();
    let mut buf = [0u8; 4096];
    loop {
        let n = match conn.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        if conn.write_all(&buf[..n]).is_err() {
            break;
        }
    }
}
