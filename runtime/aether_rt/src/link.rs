//! The simulated UART links, and the ground station at the far end.
//!
//! A write queues its bytes in the UART's 1 KiB transmit buffer, all or
//! nothing: if they don't fit, the write returns `Busy`. The buffer drains
//! at [`BAUD`], one byte every [`BYTE_NS`]. Each byte reaches the ground
//! when it has been sent, at a known simulated time.
//!
//! The ground side reads the bytes as CCSDS packets (SPEC 3.10): a primary
//! header, then as many bytes as its length says. It checks the CRC, finds
//! the packet type by APID in the program's packet table, and prints the
//! fields, timed at the packet's last byte:
//!
//! ```text
//! [1.0014 s] ground uart1: Housekeeping seq=1 op_mode=Nominal temp=21.48 °C …
//! ```
//!
//! The other way, the ground sends bytes up (from a script's `send`, or a
//! page through the bridge). They travel at the same rate, are printed as
//! they're sent, and wait in the UART until `Uart.read` takes them. A byte
//! that arrives while the link is down is lost.

use core::fmt::Write;

use crate::abi::{PacketField, PacketType, Program};
use crate::fmt::{Line, decimals, duration};

/// The simulated UARTs' rate, 8N1: ten bits a byte.
pub const BAUD: i64 = 115_200;
pub const BYTE_NS: i64 = 1_000_000_000 * 10 / BAUD;
/// The transmit buffer of each UART (SPEC appendix B).
pub const TX_BUFFER: usize = 1024;
/// The longest packet the ground side reassembles.
const RX_MAX: usize = 1024;
/// Bytes on their way up, or arrived and not yet read.
pub const UP_BUFFER: usize = 256;

/// What a write did.
pub const WRITE_OK: u8 = 0;
pub const WRITE_BUSY: u8 = 1;
pub const WRITE_DISCONNECTED: u8 = 2;

pub struct Link {
    /// Bytes queued or on the wire, oldest first, and when each arrives.
    bytes: [u8; TX_BUFFER],
    at: [i64; TX_BUFFER],
    head: usize,
    len: usize,
    /// When the last queued byte arrives.
    busy_until: i64,
    /// The packet the ground side is reassembling.
    rx: [u8; RX_MAX],
    rx_len: usize,
    /// Bytes of an over-long packet still to skip.
    skip: usize,
    /// Packets the ground side decoded, and writes refused as `Busy`.
    pub received: u64,
    pub busy: u64,
    /// Bytes the ground sent up, oldest first, and when each arrives.
    up: [u8; UP_BUFFER],
    up_at: [i64; UP_BUFFER],
    up_head: usize,
    up_len: usize,
    /// When the last byte sent up arrives.
    up_until: i64,
}

impl Link {
    pub const fn new() -> Link {
        Link {
            bytes: [0; TX_BUFFER],
            at: [0; TX_BUFFER],
            head: 0,
            len: 0,
            busy_until: 0,
            rx: [0; RX_MAX],
            rx_len: 0,
            skip: 0,
            received: 0,
            busy: 0,
            up: [0; UP_BUFFER],
            up_at: [0; UP_BUFFER],
            up_head: 0,
            up_len: 0,
            up_until: 0,
        }
    }

    /// The ground sends `data` up at `t`, and prints it. False, sending
    /// nothing, if the bytes waiting in the UART and on the way leave no
    /// room for it.
    pub fn send_up(&mut self, data: &[u8], t: i64, name: &str, program: &Program) -> bool {
        if self.up_len + data.len() > UP_BUFFER {
            let mut line = start(t, name);
            let _ = write!(line, "can't send {} bytes: the uplink is full", data.len());
            crate::emit(line.as_str());
            return false;
        }
        let mut at = self.up_until.max(t);
        for &b in data {
            at += BYTE_NS;
            let i = (self.up_head + self.up_len) % UP_BUFFER;
            self.up[i] = b;
            self.up_at[i] = at;
            self.up_len += 1;
        }
        self.up_until = at;
        if data.len() < 8 {
            let mut line = start(t, name);
            let _ = write!(line, "sent {} bytes, too few for a packet", data.len());
            crate::emit(line.as_str());
        } else {
            decode(data, t, name, program, "sent ");
        }
        true
    }

    /// `Uart.read` at `now`: moves the bytes that have arrived into `buf`,
    /// as many as fit, and returns how many. `WRITE_DISCONNECTED` if the
    /// link is down now; bytes that arrived while it was down are lost.
    pub fn read(&mut self, buf: &mut [u8], now: i64, connected: impl Fn(i64) -> bool) -> Result<usize, u8> {
        if !connected(now) {
            return Err(WRITE_DISCONNECTED);
        }
        let mut n = 0;
        while self.up_len > 0 && self.up_at[self.up_head] <= now && n < buf.len() {
            let (b, at) = (self.up[self.up_head], self.up_at[self.up_head]);
            self.up_head = (self.up_head + 1) % UP_BUFFER;
            self.up_len -= 1;
            if connected(at) {
                buf[n] = b;
                n += 1;
            }
        }
        Ok(n)
    }

    /// Queues `data` at `now`, if the link is up then.
    pub fn write(&mut self, data: &[u8], now: i64, connected: bool) -> u8 {
        if !connected {
            return WRITE_DISCONNECTED;
        }
        if self.len + data.len() > TX_BUFFER {
            self.busy += 1;
            return WRITE_BUSY;
        }
        let mut t = self.busy_until.max(now);
        for &b in data {
            t += BYTE_NS;
            let i = (self.head + self.len) % TX_BUFFER;
            self.bytes[i] = b;
            self.at[i] = t;
            self.len += 1;
        }
        self.busy_until = t;
        WRITE_OK
    }

    /// When the queue empties, if anything is queued.
    pub fn next_arrival(&self) -> Option<i64> {
        (self.len > 0).then_some(self.busy_until)
    }

    /// Hands the ground every byte that has arrived by `now` (inclusive).
    /// A byte that arrives while the link is down is lost, and so is the
    /// packet it was part of.
    pub fn deliver(&mut self, now: i64, name: &str, program: &Program, connected: impl Fn(i64) -> bool) {
        while self.len > 0 && self.at[self.head] <= now {
            let (b, t) = (self.bytes[self.head], self.at[self.head]);
            self.head = (self.head + 1) % TX_BUFFER;
            self.len -= 1;
            if connected(t) {
                self.receive(b, t, name, program);
            } else {
                self.rx_len = 0;
                self.skip = 0;
            }
        }
    }

    /// The ground side takes one byte, which arrived at `t`.
    pub fn receive(&mut self, b: u8, t: i64, name: &str, program: &Program) {
        if self.skip > 0 {
            self.skip -= 1;
            return;
        }
        self.rx[self.rx_len] = b;
        self.rx_len += 1;
        if self.rx_len < 6 {
            return;
        }
        let total = 6 + usize::from(u16::from_be_bytes([self.rx[4], self.rx[5]])) + 1;
        if total > RX_MAX {
            let mut line = start(t, name);
            let _ = write!(
                line,
                "a packet of {total} bytes, longer than the ground side takes; skipping it"
            );
            crate::emit(line.as_str());
            self.skip = total - 6;
            self.rx_len = 0;
            return;
        }
        if self.rx_len == total {
            self.rx_len = 0;
            let mut packet = [0u8; RX_MAX];
            packet[..total].copy_from_slice(&self.rx[..total]);
            // As it arrived, damaged or not: the page checks it.
            #[cfg(feature = "sim")]
            crate::bridge::packet(&packet[..total]);
            if decode(&packet[..total], t, name, program, "") {
                self.received += 1;
                #[cfg(feature = "sim")]
                crate::script::frame(t);
            }
        }
    }
}

/// `[t] ground uart1: `.
fn start(t: i64, name: &str) -> Line {
    let mut line = Line::new();
    let _ = line.write_str("[");
    duration(&mut line, t);
    let _ = write!(line, "] ground {name}: ");
    line
}

/// Prints one packet, received or (`verb` "sent ") sent up. Returns
/// whether it was one the program declares, intact.
fn decode(p: &[u8], t: i64, name: &str, program: &Program, verb: &str) -> bool {
    let mut line = start(t, name);
    let _ = line.write_str(verb);
    let apid = (u32::from(p[0] & 0x07) << 8) | u32::from(p[1]);
    let telecommand = (p[0] >> 4) & 1;
    let seq = (u16::from(p[2] & 0x3F) << 8) | u16::from(p[3]);
    let n = p.len();
    if crate::ccsds::crc16(&p[..n - 2]) != u16::from_be_bytes([p[n - 2], p[n - 1]]) {
        let _ = write!(line, "a packet for APID {apid:#05x} with a bad CRC");
        crate::emit(line.as_str());
        return false;
    }
    let types: &[PacketType] = if program.packet_count == 0 {
        &[]
    } else {
        unsafe { core::slice::from_raw_parts(program.packets, program.packet_count as usize) }
    };
    let Some(ty) = types
        .iter()
        .find(|k| k.apid == apid && k.telecommand == telecommand)
    else {
        let _ = write!(
            line,
            "{n} bytes for APID {apid:#05x}, not a packet this program declares"
        );
        crate::emit(line.as_str());
        return false;
    };
    let fields: &[PacketField] = if ty.field_count == 0 {
        &[]
    } else {
        unsafe { core::slice::from_raw_parts(ty.fields, ty.field_count as usize) }
    };
    let data: usize = fields.iter().map(|f| usize::from(f.bits / 8)).sum();
    if 6 + data + 2 != n {
        let _ = write!(
            line,
            "{n} bytes for {}, which takes {}",
            ty.name.as_str(),
            6 + data + 2
        );
        crate::emit(line.as_str());
        return false;
    }
    let _ = write!(line, "{} seq={seq}", ty.name.as_str());
    #[cfg(feature = "sim")]
    if verb.is_empty() {
        crate::trace::packet(t, line.as_str().split("] ground ").nth(1).unwrap_or(""));
    }
    let mut at = 6;
    for f in fields {
        let size = usize::from(f.bits / 8);
        let mut raw: u64 = 0;
        for &b in &p[at..at + size] {
            raw = (raw << 8) | u64::from(b);
        }
        at += size;
        let value: i64 = if f.signed == 1 && size < 8 {
            let shift = 64 - 8 * size as u32;
            ((raw << shift) as i64) >> shift
        } else {
            raw as i64
        };
        let _ = write!(line, " {}=", f.name.as_str());
        field(&mut line, f, value, raw);
    }
    crate::emit(line.as_str());
    true
}

/// One field's value: a quantity with its unit, an enum's variant, or an
/// integer.
fn field(line: &mut Line, f: &PacketField, value: i64, raw: u64) {
    if f.per != 0.0 {
        decimals(line, value as f64 * f.per);
        let _ = write!(line, " {}", f.unit.as_str());
        return;
    }
    if f.name_count > 0 {
        let count = f.name_count as usize;
        let values = unsafe { core::slice::from_raw_parts(f.values, count) };
        let names = unsafe { core::slice::from_raw_parts(f.names, count) };
        if let Some(i) = values.iter().position(|&v| v == value) {
            let _ = line.write_str(names[i].as_str());
            return;
        }
    }
    if f.signed == 1 {
        let _ = write!(line, "{value}");
    } else {
        let _ = write!(line, "{raw}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_queue_at_the_baud_rate_and_busy_when_full() {
        assert_eq!(BYTE_NS, 86_805);
        let mut l = std::boxed::Box::new(Link::new());
        assert_eq!(l.write(&[0; 10], 1_000, true), WRITE_OK);
        // The queue empties after ten bytes' time.
        assert_eq!(l.next_arrival(), Some(1_000 + 10 * BYTE_NS));
        // A second write waits for the first.
        assert_eq!(l.write(&[0; 1014], 1_000, true), WRITE_OK);
        assert_eq!(l.next_arrival(), Some(1_000 + 1024 * BYTE_NS));
        assert_eq!(l.write(&[0], 1_000, true), WRITE_BUSY);
        assert_eq!(l.busy, 1);
        assert_eq!(l.write(&[0], 1_000, false), WRITE_DISCONNECTED);
    }

    #[test]
    fn bytes_sent_up_arrive_at_the_baud_rate_and_are_lost_while_down() {
        let program = Program {
            systems: core::ptr::null(),
            system_count: 0,
            faults: core::ptr::null(),
            fault_count: 0,
            packets: core::ptr::null(),
            packet_count: 0,
        };
        let mut l = std::boxed::Box::new(Link::new());
        assert!(l.send_up(&[1, 2, 3], 0, "uart2", &program));
        let mut buf = [0u8; 8];
        // Nothing has arrived yet, then the first byte, then all three.
        assert_eq!(l.read(&mut buf, BYTE_NS - 1, |_| true), Ok(0));
        assert_eq!(l.read(&mut buf, BYTE_NS, |_| true), Ok(1));
        assert_eq!(l.read(&mut buf, 10 * BYTE_NS, |_| true), Ok(2));
        assert_eq!(&buf[..2], &[2, 3]);
        // A read while the link is down fails, and a byte that arrived
        // while it was down is gone.
        assert!(l.send_up(&[4, 5], 20 * BYTE_NS, "uart2", &program));
        assert_eq!(
            l.read(&mut buf, 30 * BYTE_NS, |t| t > 30 * BYTE_NS),
            Err(WRITE_DISCONNECTED)
        );
        assert_eq!(l.read(&mut buf, 30 * BYTE_NS, |t| t != 21 * BYTE_NS), Ok(1));
        assert_eq!(buf[0], 5);
        // A full uplink takes nothing.
        assert!(!l.send_up(&[0; UP_BUFFER + 1], 0, "uart2", &program));
    }
}
