//! The WebSocket handshake (RFC 6455), for the simulator's bridge and for
//! `net.ws_server` (SPEC E.13): the answer to an HTTP upgrade request, with
//! SHA-1 and base64 for its `Sec-WebSocket-Accept`.

use std::string::String;
use std::vec::Vec;

/// The answer to `request`, a whole HTTP request with its blank line, and
/// whether it upgrades the connection: `101 Switching Protocols` for a
/// WebSocket request, `426 Upgrade Required` otherwise.
pub fn reply(request: &[u8]) -> (String, bool) {
    let key = core::str::from_utf8(request).ok().and_then(|text| {
        text.lines().find_map(|l| {
            let (name, value) = l.split_once(':')?;
            name.trim()
                .eq_ignore_ascii_case("sec-websocket-key")
                .then(|| value.trim())
        })
    });
    let Some(key) = key else {
        return (
            "HTTP/1.1 426 Upgrade Required\r\nContent-Length: 0\r\n\r\n".into(),
            false,
        );
    };
    let mut input = Vec::from(key.as_bytes());
    input.extend_from_slice(b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
    let accept = base64(&sha1(&input));
    (
        std::format!(
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
        ),
        true,
    )
}

/// `net.ws_server`'s handshake: if `request` (`len` bytes) holds a whole
/// HTTP request, writes the answer to `out` (`cap` bytes) and returns its
/// length: positive when it upgrades the connection, negative when it
/// refuses it. 0 while the request isn't whole yet, or if the answer
/// doesn't fit.
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_ws_upgrade(request: *const u8, len: i64, out: *mut u8, cap: i64) -> i64 {
    let request = unsafe { core::slice::from_raw_parts(request, len as usize) };
    let Some(end) = request.windows(4).position(|w| w == b"\r\n\r\n") else {
        return 0;
    };
    let (answer, upgraded) = reply(&request[..end + 4]);
    if answer.len() > cap as usize {
        return 0;
    }
    unsafe { core::ptr::copy_nonoverlapping(answer.as_ptr(), out, answer.len()) };
    let n = answer.len() as i64;
    if upgraded { n } else { -n }
}

/// The length of a string in bytes, for `net.ws_server`'s frame headers.
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_str_len(_text: *const u8, len: i64) -> i64 {
    len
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

    #[test]
    fn a_whole_request_is_answered() {
        let (answer, upgraded) = reply(b"GET / HTTP/1.1\r\nHost: x\r\n\r\n");
        assert!(!upgraded);
        assert!(answer.starts_with("HTTP/1.1 426"));
        let mut out = [0u8; 256];
        let req = b"GET / HTTP/1.1\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n";
        assert_eq!(
            aether_rt_ws_upgrade(req.as_ptr(), req.len() as i64, out.as_mut_ptr(), 256),
            0
        );
        let whole = [&req[..], b"\r\n"].concat();
        let n = aether_rt_ws_upgrade(whole.as_ptr(), whole.len() as i64, out.as_mut_ptr(), 256);
        let text = core::str::from_utf8(&out[..n as usize]).unwrap();
        assert!(
            text.contains("Sec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo="),
            "{text}"
        );
    }
}
