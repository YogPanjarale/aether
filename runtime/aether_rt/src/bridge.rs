//! The WebSocket bridge (`--bridge <port>`): the simulator runs in real
//! time, and every packet the ground side receives goes, as it arrived, to
//! each WebSocket client on `127.0.0.1:<port>` as a binary message. The
//! program's log and fault lines go to them too, as text messages of at
//! most [`LINE_MAX`] bytes. The other way, each binary message a client
//! sends goes up `uart2` (SimSat's uplink), as the ground station would
//! send it.
//!
//! The server is small: the RFC 6455 handshake (SHA-1 and base64 below),
//! unmasked binary frames to clients, and masked frames from them, read
//! whole. Text messages, pings and fragmented messages are ignored. A client
//! that goes away is dropped at the next packet.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Mutex;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use std::vec::Vec;

/// The connected clients.
static CLIENTS: Mutex<Vec<TcpStream>> = Mutex::new(Vec::new());

/// Binary messages from clients, oldest first, until the simulator takes
/// them.
static INBOX: Mutex<Vec<Vec<u8>>> = Mutex::new(Vec::new());

/// The longest message taken from a client: the uplink's buffer. A longer
/// one closes the connection.
const MESSAGE_MAX: u64 = crate::link::UP_BUFFER as u64;

/// The longest line sent to clients, in bytes; a longer one is cut at a
/// character boundary. Pages can receive lines into a buffer this size.
pub const LINE_MAX: usize = 256;

/// When the simulation started, in wall time: set when the bridge runs.
static START: OnceLock<Instant> = OnceLock::new();

/// Starts the server on `127.0.0.1:port`, and real-time pacing.
pub fn start(port: u16) -> std::io::Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    let _ = START.set(Instant::now());
    std::thread::Builder::new()
        .name("aether-bridge".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                std::thread::spawn(move || {
                    let Some(s) = handshake(stream) else { return };
                    let Ok(writer) = s.try_clone() else { return };
                    if let Ok(mut clients) = CLIENTS.lock() {
                        clients.push(writer);
                    }
                    read_messages(s);
                });
            }
        })?;
    Ok(())
}

/// Whether the bridge is running.
pub fn running() -> bool {
    START.get().is_some()
}

/// Waits until wall time catches up with simulated time `t` (ns).
pub fn pace(t: i64) {
    let Some(start) = START.get() else { return };
    let at = *start + Duration::from_nanos(t.max(0) as u64);
    let now = Instant::now();
    if at > now {
        std::thread::sleep(at - now);
    }
}

/// Sends a packet to every client, as a binary message.
pub fn packet(bytes: &[u8]) {
    send(0x82, bytes);
}

/// Sends one of the program's log or fault lines to every client, as a
/// text message.
pub fn line(text: &str) {
    send(0x81, cut(text).as_bytes());
}

/// `text`, cut to at most [`LINE_MAX`] bytes without splitting a character.
fn cut(text: &str) -> &str {
    let mut end = text.len().min(LINE_MAX);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// Sends one unmasked frame with the FIN bit and this opcode byte.
fn send(first: u8, bytes: &[u8]) {
    if !running() {
        return;
    }
    let mut frame = Vec::with_capacity(bytes.len() + 4);
    frame.push(first);
    if bytes.len() < 126 {
        frame.push(bytes.len() as u8);
    } else {
        frame.push(126);
        frame.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
    }
    frame.extend_from_slice(bytes);
    if let Ok(mut clients) = CLIENTS.lock() {
        clients.retain_mut(|c| c.write_all(&frame).is_ok());
    }
}

/// The messages clients have sent since the last call.
pub fn commands() -> Vec<Vec<u8>> {
    if !running() {
        return Vec::new();
    }
    INBOX
        .lock()
        .map(|mut m| core::mem::take(&mut *m))
        .unwrap_or_default()
}

/// Reads a client's frames until it closes or breaks the protocol, putting
/// each binary message in the inbox.
fn read_messages(mut s: TcpStream) {
    while let Some((op, data)) = frame(&mut s) {
        match op {
            0x2 => {
                if let Ok(mut inbox) = INBOX.lock() {
                    inbox.push(data);
                }
            }
            0x8 => return,
            _ => {}
        }
    }
}

/// One whole frame from a client: its opcode and unmasked payload. `None`
/// at the end of the stream, or for a frame that isn't masked, is
/// fragmented, or is longer than [`MESSAGE_MAX`].
fn frame(s: &mut TcpStream) -> Option<(u8, Vec<u8>)> {
    let mut head = [0u8; 2];
    s.read_exact(&mut head).ok()?;
    let (fin, op, masked) = (head[0] & 0x80 != 0, head[0] & 0x0F, head[1] & 0x80 != 0);
    let len = match head[1] & 0x7F {
        126 => {
            let mut b = [0u8; 2];
            s.read_exact(&mut b).ok()?;
            u64::from(u16::from_be_bytes(b))
        }
        127 => {
            let mut b = [0u8; 8];
            s.read_exact(&mut b).ok()?;
            u64::from_be_bytes(b)
        }
        n => u64::from(n),
    };
    if !fin || !masked || len > MESSAGE_MAX {
        return None;
    }
    let mut mask = [0u8; 4];
    s.read_exact(&mut mask).ok()?;
    let mut data = std::vec![0u8; len as usize];
    s.read_exact(&mut data).ok()?;
    for (i, b) in data.iter_mut().enumerate() {
        *b ^= mask[i % 4];
    }
    Some((op, data))
}

/// Reads the HTTP upgrade request and answers it. `None` if it isn't one.
fn handshake(mut s: TcpStream) -> Option<TcpStream> {
    s.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let mut req = Vec::new();
    let mut buf = [0u8; 1024];
    while !req.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = s.read(&mut buf).ok()?;
        if n == 0 || req.len() > 16 * 1024 {
            return None;
        }
        req.extend_from_slice(&buf[..n]);
    }
    let text = core::str::from_utf8(&req).ok()?;
    let key = text.lines().find_map(|l| {
        let (name, value) = l.split_once(':')?;
        name.trim()
            .eq_ignore_ascii_case("sec-websocket-key")
            .then(|| value.trim())
    });
    let Some(key) = key else {
        let _ = s.write_all(b"HTTP/1.1 426 Upgrade Required\r\nContent-Length: 0\r\n\r\n");
        return None;
    };
    let mut input = Vec::from(key.as_bytes());
    input.extend_from_slice(b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
    let accept = base64(&sha1(&input));
    let reply = std::format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
    );
    s.write_all(reply.as_bytes()).ok()?;
    s.set_read_timeout(None).ok()?;
    Some(s)
}

/// SHA-1 (FIPS 180-4), for the handshake only.
fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let mut msg = Vec::from(data);
    let bits = (data.len() as u64) * 8;
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bits.to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[4 * i], chunk[4 * i + 1], chunk[4 * i + 2], chunk[4 * i + 3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5A827999),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let t = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = t;
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e]) {
            *x = x.wrapping_add(y);
        }
    }
    let mut out = [0u8; 20];
    for (i, x) in h.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&x.to_be_bytes());
    }
    out
}

/// Standard base64 with padding.
fn base64(data: &[u8]) -> std::string::String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = std::string::String::new();
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for k in 0..4 {
            if k <= chunk.len() {
                out.push(ABC[((n >> (18 - 6 * k)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_lines_are_cut_between_characters() {
        assert_eq!(
            cut("[1 s] info uplink: command: mode Safe"),
            "[1 s] info uplink: command: mode Safe"
        );
        // 255 ASCII bytes and then a 2-byte `°`: the cut comes before it.
        let long = "x".repeat(255) + "°C and more";
        assert_eq!(cut(&long).len(), 255);
        let exact = "y".repeat(LINE_MAX + 10);
        assert_eq!(cut(&exact).len(), LINE_MAX);
    }

    #[test]
    fn the_handshake_answer_matches_rfc_6455() {
        // The example in RFC 6455, section 1.3.
        let mut input = Vec::from(&b"dGhlIHNhbXBsZSBub25jZQ=="[..]);
        input.extend_from_slice(b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
        assert_eq!(base64(&sha1(&input)), "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
    }

    #[test]
    fn sha1_and_base64_of_known_values() {
        assert_eq!(base64(&sha1(b"abc")), "qZk+NkcGgWq6PiVxeFDCbJzQ2J0=");
        assert_eq!(base64(b"ab"), "YWI=");
        assert_eq!(base64(b"a"), "YQ==");
    }
}
