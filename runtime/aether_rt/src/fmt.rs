//! Log lines (SPEC 9.4).
//!
//! Compiled code builds a line piece by piece: `aether_rt_log_begin`, then
//! one call per piece of text or value, then `aether_rt_log_end`, which
//! prints it as `[time] level task: message`. Between
//! `aether_rt_text_begin` and `aether_rt_text_end` (native programs, in
//! [`crate::heap`]), the same pieces go to a `Text` instead.

use core::fmt::Write;

use crate::state;

/// A line being built, in a fixed buffer; longer lines are cut.
pub struct Line {
    buf: [u8; 1024],
    len: usize,
}

impl Line {
    pub const fn new() -> Line {
        Line {
            buf: [0; 1024],
            len: 0,
        }
    }

    pub fn clear(&mut self) {
        self.len = 0;
    }

    pub fn as_str(&self) -> &str {
        // Only `&str` pieces are written, but a cut may split a character.
        match core::str::from_utf8(&self.buf[..self.len]) {
            Ok(s) => s,
            Err(e) => unsafe { core::str::from_utf8_unchecked(&self.buf[..e.valid_up_to()]) },
        }
    }
}

impl Write for Line {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let n = s.len().min(self.buf.len() - self.len);
        self.buf[self.len..self.len + n].copy_from_slice(&s.as_bytes()[..n]);
        self.len += n;
        Ok(())
    }
}

/// A number with up to 3 decimals, trailing zeros trimmed.
pub fn decimals(w: &mut (impl Write + ?Sized), v: f64) {
    let mut tmp = Line::new();
    let _ = write!(tmp, "{v:.3}");
    let s = tmp.as_str();
    let s = if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.')
    } else {
        s
    };
    let s = if s == "-0" { "0" } else { s };
    let _ = w.write_str(s);
}

/// A duration in the largest of `ns`, `us`, `ms` and `s` that gives at
/// least 1; zero is `0`.
pub fn duration(w: &mut (impl Write + ?Sized), ns: i64) {
    if ns == 0 {
        let _ = w.write_str("0");
        return;
    }
    let a = ns.unsigned_abs();
    let (scale, unit) = if a >= 1_000_000_000 {
        (1e9, "s")
    } else if a >= 1_000_000 {
        (1e6, "ms")
    } else if a >= 1_000 {
        (1e3, "us")
    } else {
        (1.0, "ns")
    };
    decimals(w, ns as f64 / scale);
    let _ = write!(w, " {unit}");
}

/// Where the pieces go: the log line, or a text being written.
fn out() -> &'static mut dyn Write {
    let s = unsafe { state() };
    #[cfg(any(feature = "sim", feature = "browser", feature = "os"))]
    if let Some(c) = s.capture.as_mut() {
        return &mut **c;
    }
    &mut s.line
}

const LEVELS: [&str; 4] = ["debug", "info", "warn", "error"];

/// Starts a log line at `level`: 0 debug, 1 info, 2 warn, 3 error.
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_log_begin(level: u8) {
    // The line is shared: on the board, no preemption until it's emitted.
    #[cfg(feature = "rp2040")]
    crate::rp2040::lock();
    // `par` workers may log at once (SPEC E.16).
    #[cfg(any(feature = "sim", feature = "os"))]
    crate::par::lock_line();
    let now = crate::now();
    let s = unsafe { state() };
    s.line.clear();
    let _ = s.line.write_str("[");
    duration(&mut s.line, now);
    let level = LEVELS.get(usize::from(level)).copied().unwrap_or("info");
    let _ = write!(s.line, "] {level} ");
    if !s.task.is_null() {
        let _ = s.line.write_str(unsafe { &*s.task }.name.as_str());
    } else if cfg!(feature = "browser") {
        // In a call from JavaScript (SPEC D.5).
        let _ = s.line.write_str("js");
    }
    let _ = s.line.write_str(": ");
}

/// Ends and prints the line.
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_log_end() {
    let s = unsafe { state() };
    crate::emit(s.line.as_str());
    #[cfg(feature = "sim")]
    crate::script::log(crate::now(), s.line.as_str());
    #[cfg(feature = "sim")]
    crate::bridge::line(s.line.as_str());
    #[cfg(feature = "rp2040")]
    crate::rp2040::unlock();
    #[cfg(any(feature = "sim", feature = "os"))]
    crate::par::unlock_line();
}

/// Text, UTF-8.
///
/// # Safety
///
/// `ptr` points to `len` bytes of UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_log_text(ptr: *const u8, len: u64) {
    let bytes = unsafe { core::slice::from_raw_parts(ptr, len as usize) };
    let _ = out().write_str(core::str::from_utf8(bytes).unwrap_or("?"));
}

#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_log_i64(v: i64) {
    let _ = write!(out(), "{v}");
}

#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_log_u64(v: u64) {
    let _ = write!(out(), "{v}");
}

#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_log_f32(v: f32) {
    let _ = write!(out(), "{v}");
}

#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_log_f64(v: f64) {
    let _ = write!(out(), "{v}");
}

#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_log_bool(v: u8) {
    let _ = out().write_str(if v != 0 { "true" } else { "false" });
}

#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_log_char(c: u32) {
    let _ = out().write_char(char::from_u32(c).unwrap_or('\u{FFFD}'));
}

/// A quantity in its base unit: `3.95 V`.
///
/// # Safety
///
/// `unit` points to `len` bytes of UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_log_quantity(v: f64, unit: *const u8, len: u64) {
    let w = out();
    decimals(w, v);
    let unit = unsafe { core::slice::from_raw_parts(unit, len as usize) };
    let _ = write!(w, " {}", core::str::from_utf8(unit).unwrap_or("?"));
}

/// A `Duration` or `Instant`, in nanoseconds.
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_log_duration(ns: i64) {
    duration(out(), ns);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(ns: i64) -> Line {
        let mut l = Line::new();
        duration(&mut l, ns);
        l
    }

    #[test]
    fn durations_use_the_largest_unit_with_at_least_one() {
        assert_eq!(d(0).as_str(), "0");
        assert_eq!(d(100_000_000).as_str(), "100 ms");
        assert_eq!(d(1_500_000_000).as_str(), "1.5 s");
        assert_eq!(d(50_000).as_str(), "50 us");
        assert_eq!(d(999).as_str(), "999 ns");
        assert_eq!(d(1_234_567).as_str(), "1.235 ms");
    }

    #[test]
    fn quantities_trim_zeros() {
        let mut l = Line::new();
        decimals(&mut l, 3.950_000_047_683_716);
        let _ = l.write_str(" ");
        decimals(&mut l, 21.48);
        let _ = l.write_str(" ");
        decimals(&mut l, 2.0);
        assert_eq!(l.as_str(), "3.95 21.48 2");
    }
}
