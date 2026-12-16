// The client for the echo benchmarks, the same for every language's server.
// It connects to 127.0.0.1:<port>, sends <rounds> messages, checks that
// every byte comes back, then closes.
//
//     client <port> <rounds> latency|bulk
//
// `latency` sends 64 bytes and waits for them to come back before sending
// the next, so each round trip waits on the network stack as much as on
// the server. `bulk` sends 4 KiB messages from one thread while another
// reads the echo, so the server's read and write loop is the work.
//
// Prints `<rounds> <bytes>` on stdout, and the time and round-trip
// latencies (median, 99th percentile; 0 for `bulk`) on stderr as
// `time_ns p50_ns p99_ns`.
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

fn fill(msg: &mut [u8], i: usize) {
    for (k, m) in msg.chunks_mut(64).enumerate() {
        m[..8].copy_from_slice(&((i * 64 + k) as u64).to_le_bytes());
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let port: u16 = args[1].parse().unwrap();
    let rounds: usize = args[2].parse().unwrap();
    let bulk = args[3] == "bulk";
    let size = if bulk { 4096 } else { 64 };
    // The server may still be starting.
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut stream = loop {
        match TcpStream::connect(("127.0.0.1", port)) {
            Ok(s) => break s,
            Err(_) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(5)),
            Err(e) => panic!("can't connect: {e}"),
        }
    };
    stream.set_nodelay(true).unwrap();
    let mut msg = vec![0u8; size];
    let mut back = vec![0u8; size];
    let mut lat = vec![0u64];
    let start = Instant::now();
    if bulk {
        let mut writer = stream.try_clone().unwrap();
        let sender = std::thread::spawn(move || {
            let mut msg = vec![0u8; size];
            for i in 0..rounds {
                fill(&mut msg, i);
                writer.write_all(&msg).unwrap();
            }
        });
        for i in 0..rounds {
            stream.read_exact(&mut back).unwrap();
            fill(&mut msg, i);
            assert!(msg == back, "message {i} came back different");
        }
        sender.join().unwrap();
    } else {
        lat.clear();
        for i in 0..rounds {
            fill(&mut msg, i);
            let t = Instant::now();
            stream.write_all(&msg).unwrap();
            stream.read_exact(&mut back).unwrap();
            lat.push(t.elapsed().as_nanos() as u64);
            assert!(msg == back, "round {i} came back different");
        }
    }
    let total = start.elapsed().as_nanos();
    drop(stream);
    lat.sort_unstable();
    println!("{rounds} {}", rounds * size);
    eprintln!("{total} {} {}", lat[lat.len() / 2], lat[lat.len() * 99 / 100]);
}
