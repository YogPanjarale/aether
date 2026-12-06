//! The SimSat board (SPEC appendix B), as stand-ins until the runtime row.
//!
//! Peripherals are handles: the compiler numbers them (`adc1` is 1,
//! `uart1` 2, `uart2` 3, `pins.pa0` … `pa15` 16 … 31 and `pins.pb0` …
//! `pb15` 32 … 47), and an `OutputPin` is its pin's handle plus
//! [`OUTPUT`].
//!
//! The ADC reads a fixed, slowly changing level per channel and takes 50 us,
//! and the UARTs accept every write. Sensor models and the simulated link
//! come later in the runtime row (sittings 40–41).

use crate::state;

pub const OUTPUT: i64 = 0x100;

/// How long an ADC conversion takes.
pub const ADC_CONVERSION_NS: i64 = 50_000;

pub struct Board {
    /// Each pin's level.
    pins: [bool; 48],
    /// Bytes written to each UART.
    pub uart_bytes: [u64; 4],
}

impl Board {
    pub const fn new() -> Board {
        Board {
            pins: [false; 48],
            uart_bytes: [0; 4],
        }
    }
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
    let now = crate::now();
    // A step every 100 ms that repeats each 1.6 s, so readings vary a
    // little.
    let step = (now / 100_000_000).rem_euclid(16) as u16;
    unsafe { *value = (adc_level(ch) + step) & 0x0FFF };
    #[cfg(feature = "sim")]
    crate::sched::preemption_point();
    0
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
pub unsafe extern "C" fn aether_rt_uart_write(uart: i64, _bytes: *const u8, len: u64) -> u8 {
    let s = unsafe { state() };
    if let Some(n) = s.board.uart_bytes.get_mut(uart as usize) {
        *n += len;
    }
    0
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
