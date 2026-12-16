// The client for the `kv` benchmark, the same for every language's server.
// It connects to 127.0.0.1:<port>, SETs <count> keys, then GETs each one
// back, and checks every reply. One thread sends the requests, <batch> per
// write, without waiting; another reads the replies.
//
//     client <port> <count> <batch>
//
// A request is 16 bytes: the key and the value, each a little-endian
// 64-bit number. A value of 0 asks for the key (GET); any other sets it
// (SET). The reply is 8 bytes: the key's value before a SET, or its value
// for a GET, 0 meaning none. Keys come from a linear congruential sequence,
// all different and none 0. The GETs are sent once the SETs' replies are
// all in, so every GET finds its key.
//
// Prints `<requests> <sum of the GET replies>` on stdout, and the time on
// stderr as `time_ns 0 0`.
use std::io::{BufReader, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

fn next(x: u64) -> u64 {
    (x * 1103515245 + 12345) % 2147483648
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let port: u16 = args[1].parse().unwrap();
    let count: usize = args[2].parse().unwrap();
    let batch: usize = args[3].parse().unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let stream = loop {
        match TcpStream::connect(("127.0.0.1", port)) {
            Ok(s) => break s,
            Err(_) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(5)),
            Err(e) => panic!("can't connect: {e}"),
        }
    };
    stream.set_nodelay(true).unwrap();
    let mut sum = 0u64;
    let start = Instant::now();
    for phase in 0..2u64 {
        // Phase 0 sets key i to i + 1; phase 1 gets it back.
        let mut writer = stream.try_clone().unwrap();
        let sender = std::thread::spawn(move || {
            let mut req = vec![0u8; batch * 16];
            let mut x = 1u64;
            let mut i = 0;
            while i < count {
                let n = batch.min(count - i);
                for k in 0..n {
                    x = next(x);
                    let value = if phase == 0 { (i + k + 1) as u64 } else { 0 };
                    req[k * 16..k * 16 + 8].copy_from_slice(&(x + 1).to_le_bytes());
                    req[k * 16 + 8..k * 16 + 16].copy_from_slice(&value.to_le_bytes());
                }
                writer.write_all(&req[..n * 16]).unwrap();
                i += n;
            }
        });
        // Buffered, so the client reads many replies per system call.
        let mut replies = BufReader::with_capacity(1 << 16, &stream);
        let mut reply = [0u8; 8];
        for i in 0..count {
            replies.read_exact(&mut reply).unwrap();
            let v = u64::from_le_bytes(reply);
            let want = if phase == 0 { 0 } else { (i + 1) as u64 };
            assert_eq!(v, want, "phase {phase}, request {i}");
            sum += v;
        }
        sender.join().unwrap();
    }
    let total = start.elapsed().as_nanos();
    drop(stream);
    println!("{} {sum}", count * 2);
    eprintln!("{total} 0 0");
}
