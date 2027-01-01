//! The SimSat board (SPEC appendix B), as stand-ins until the runtime row.
//!
//! Peripherals are handles: the compiler numbers them (`adc1` is 1,
//! `uart1` 2, `uart2` 3, `pins.pa0` … `pa15` 16 … 31 and `pins.pb0` …
//! `pb15` 32 … 47), and an `OutputPin` is its pin's handle plus
//! [`OUTPUT`].
//!
//! The ADC reads a fixed, slowly changing level per channel and takes 50 us
//! (sensor models come in sitting 41). The UARTs are simulated links to a
//! ground station (see `link`).

use crate::link::Link;
use crate::state;

pub const OUTPUT: i64 = 0x100;

/// How long an ADC conversion takes.
pub const ADC_CONVERSION_NS: i64 = 50_000;

pub struct Board {
    /// Each pin's level.
    pins: [bool; 48],
    /// `uart1` and `uart2`.
    pub links: [Link; 2],
}

impl Board {
    pub const fn new() -> Board {
        Board {
            pins: [false; 48],
            links: [Link::new(), Link::new()],
        }
    }
}

/// The UARTs' names, by link.
pub const UARTS: [&str; 2] = ["uart1", "uart2"];

/// The link that messages from the bridge's clients go up: `uart2`,
/// SimSat's uplink.
#[cfg(feature = "sim")]
pub const UPLINK: usize = 1;

/// The link behind a UART handle: `uart1` is 2, `uart2` 3.
fn link_of(uart: i64) -> Option<usize> {
    match uart {
        2 => Some(0),
        3 => Some(1),
        _ => None,
    }
}

/// Hands the ground every byte that has arrived by `now`.
pub fn deliver(now: i64) {
    let s = unsafe { state() };
    if s.program.is_null() {
        return;
    }
    let program = unsafe { &*s.program };
    for (i, (link, name)) in s.board.links.iter_mut().zip(UARTS).enumerate() {
        link.deliver(now, name, program, |t| connected(i, t));
    }
    // What the ground sends up by now: a script's `send`s, then what the
    // bridge's clients sent.
    #[cfg(feature = "sim")]
    {
        for (i, at, bytes) in crate::script::sends(now, program) {
            s.board.links[i].send_up(&bytes, at, UARTS[i], program);
        }
        for bytes in crate::bridge::commands() {
            s.board.links[UPLINK].send_up(&bytes, now, UARTS[UPLINK], program);
        }
    }
}

/// Whether a UART's link is up at `t` (a script can take it down).
fn connected(_uart: usize, _t: i64) -> bool {
    #[cfg(feature = "sim")]
    return crate::script::connected(_uart, _t);
    #[cfg(not(feature = "sim"))]
    true
}

/// When the next link's queue empties, if any has bytes queued.
pub fn next_arrival() -> Option<i64> {
    let s = unsafe { state() };
    s.board.links.iter().filter_map(Link::next_arrival).min()
}

/// A peripheral taken from the board.
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_peripheral(id: u32) -> i64 {
    i64::from(id)
}

/// `Adc.read`: 0 and the raw 12-bit value, or 1 for `Timeout`.
///
/// # Safety
///
/// `value` points to a `UInt16`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_adc_read(_adc: i64, ch: u8, value: *mut u16) -> u8 {
    // A conversion takes 50 us, the bound `Adc.read` declares.
    crate::charge(ADC_CONVERSION_NS);
    #[cfg(feature = "sim")]
    crate::sched::blocked(ADC_CONVERSION_NS);
    let Some((now, level)) = scripted(ch, crate::now()) else {
        // `adc1 fail`: a timeout.
        #[cfg(feature = "sim")]
        crate::sched::preemption_point();
        return 1;
    };
    // A step every 100 ms that repeats each 1.6 s, so readings vary a
    // little.
    let step = (now / 100_000_000).rem_euclid(16) as u16;
    unsafe { *value = (level.unwrap_or_else(|| adc_level(ch)) + step).min(0x0FFF) };
    #[cfg(feature = "sim")]
    crate::sched::preemption_point();
    0
}

/// What a simulation script says about a read at `now`: the time to read
/// the level at (`adc1 stuck` repeats the reading from the window's start)
/// and the level it sets, if any. `None`: `adc1 fail`.
#[cfg(feature = "sim")]
fn scripted(ch: u8, now: i64) -> Option<(i64, Option<u16>)> {
    let now = match crate::script::adc_window(now) {
        Some((_, true)) => return None,
        Some((start, false)) => start,
        None => now,
    };
    Some((now, crate::script::adc_level(ch, now).map(counts)))
}

#[cfg(not(feature = "sim"))]
fn scripted(_ch: u8, now: i64) -> Option<(i64, Option<u16>)> {
    Some((now, None))
}

/// A voltage at the pin in counts, of 4095 at 3.3 V.
#[cfg(feature = "sim")]
fn counts(volts: f64) -> u16 {
    (volts / 3.3 * 4095.0).round().clamp(0.0, 4095.0) as u16
}

/// A channel's level before a script sets it, in volts.
#[cfg(feature = "sim")]
pub fn default_volts(ch: u8) -> f64 {
    f64::from(adc_level(ch)) * 3.3 / 4095.0
}

/// Each channel's level in counts, of 4095 at 3.3 V. Channel 0 is about
/// 1.97 V, a 3.95 V battery behind a 1:2 divider, and channel 1 about
/// 1.62 V, 22 °C on a 10 mV/K sensor centred on 1.65 V at 25 °C; the
/// others sit at half scale.
fn adc_level(ch: u8) -> u16 {
    match ch {
        0 => 2440,
        1 => 2005,
        _ => 2048,
    }
}

/// `Uart.write`: 0, or 1 for `Busy` and 2 for `Disconnected`.
///
/// # Safety
///
/// `bytes` points to `len` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_uart_write(uart: i64, bytes: *const u8, len: u64) -> u8 {
    let now = crate::now();
    deliver(now);
    let Some(i) = link_of(uart) else { return 0 };
    let data = if len == 0 {
        &[][..]
    } else {
        unsafe { core::slice::from_raw_parts(bytes, len as usize) }
    };
    unsafe { state() }.board.links[i].write(data, now, connected(i, now))
}

/// `Uart.read`: 0 with the number of bytes read in `n` (0 if none have
/// arrived; it never waits), or 2 for `Disconnected`.
///
/// # Safety
///
/// `bytes` points to `len` writable bytes, and `n` to a `Size`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_uart_read(uart: i64, bytes: *mut u8, len: u64, n: *mut u64) -> u8 {
    let now = crate::now();
    deliver(now);
    unsafe { *n = 0 };
    let Some(i) = link_of(uart) else { return 0 };
    let buf = if len == 0 {
        &mut [][..]
    } else {
        unsafe { core::slice::from_raw_parts_mut(bytes, len as usize) }
    };
    match unsafe { state() }.board.links[i].read(buf, now, |t| connected(i, t)) {
        Ok(k) => {
            unsafe { *n = k as u64 };
            0
        }
        Err(status) => status,
    }
}

/// `Pin.into_output`.
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_pin_into_output(pin: i64) -> i64 {
    pin | OUTPUT
}

/// `OutputPin.set_low` (0), `set_high` (1) and `toggle` (2).
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_pin_set(pin: i64, op: u8) {
    let s = unsafe { state() };
    if let Some(level) = s.board.pins.get_mut((pin & 0xFF) as usize) {
        *level = match op {
            0 => false,
            1 => true,
            _ => !*level,
        };
    }
}
