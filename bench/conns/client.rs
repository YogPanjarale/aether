// The client for the `conns` benchmark, the same for every language's
// server. It opens <conns> connections to 127.0.0.1:<port>, then a thread
// for each sends <rounds> messages of 64 bytes, each waiting for its echo
// before the next, all at once. Every byte must come back.
//
//     client <port> <conns> <rounds>
//
// Prints `<messages> <bytes>` on stdout, and the time and round-trip
// latencies (median, 99th percentile) on stderr as `time_ns p50_ns p99_ns`.
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::{Arc, Barrier};
use std::time::{Duration, Instant};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let port: u16 = args[1].parse().unwrap();
    let conns: usize = args[2].parse().unwrap();
    let rounds: usize = args[3].parse().unwrap();
    // The server may still be starting.
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut streams = Vec::new();
    for _ in 0..conns {
        let s = loop {
            match TcpStream::connect(("127.0.0.1", port)) {
                Ok(s) => break s,
                Err(_) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(5)),
                Err(e) => panic!("can't connect: {e}"),
            }
        };
        s.set_nodelay(true).unwrap();
        streams.push(s);
    }
    let go = Arc::new(Barrier::new(conns + 1));
    let threads: Vec<_> = streams
        .into_iter()
        .enumerate()
        .map(|(c, mut stream)| {
            let go = go.clone();
            std::thread::spawn(move || {
                let mut msg = [0u8; 64];
                let mut back = [0u8; 64];
                let mut lat = Vec::with_capacity(rounds);
                go.wait();
                for i in 0..rounds {
                    msg[..8].copy_from_slice(&((c * rounds + i) as u64).to_le_bytes());
                    let t = Instant::now();
                    stream.write_all(&msg).unwrap();
                    stream.read_exact(&mut back).unwrap();
                    lat.push(t.elapsed().as_nanos() as u64);
                    assert!(msg == back, "connection {c}, round {i} came back different");
                }
                lat
            })
        })
        .collect();
    go.wait();
    let start = Instant::now();
    let mut lat: Vec<u64> = threads.into_iter().flat_map(|t| t.join().unwrap()).collect();
    let total = start.elapsed().as_nanos();
    lat.sort_unstable();
    println!("{} {}", conns * rounds, conns * rounds * 64);
    eprintln!("{total} {} {}", lat[lat.len() / 2], lat[lat.len() * 99 / 100]);
}
