//! The RP2040 platform: programs for the Vicharak Shrike-Lite board.
//!
//! The RP2040 has two Cortex-M0+ cores (the runtime uses the first), 264 KB
//! of RAM and, on the Shrike-Lite, 2 MB of flash that code runs from in
//! place. Booting goes:
//!
//! 1. The chip's ROM copies the 256-byte second-stage boot loader
//!    ([`AETHER_BOOT2`], from `rp2040-boot2`) to RAM and runs it. It sets up
//!    the flash for execute-in-place and jumps through the vector table at
//!    `0x1000_0100` ([`AETHER_VECTORS`]).
//! 2. `aether_reset` (assembly, below) zeroes `.bss`, copies `.data` from
//!    flash and calls [`aether_board_start`].
//! 3. That starts the clocks (12 MHz crystal, 125 MHz system clock), takes
//!    the GPIO and the timer out of reset and calls the program's `main`,
//!    which calls [`aether_rt_main`] with the program's tables.
//!
//! The linker script is `rp2040.ld` next to `Cargo.toml`; the compiler
//! links with it.
//!
//! Peripherals are handles, as on SimSat (`board.rs`), numbered by the
//! compiler: `adc1` is 1, `usb` 4, and `pins.gpio0` … `gpio29` are 64 … 93.
//! An `OutputPin` is its pin's handle plus [`OUTPUT`].
//!
//! # As of sitting 51
//!
//! Time comes from the RP2040's 1 MHz timer. Tasks run one at a time, to
//! completion, highest rank first ([`sched`]): no preemption or deadlines
//! yet (sittings 52–53). Pins work; the ADC always times out and `usb`
//! always reports `Disconnected` until sitting 54, and log lines go nowhere
//! until then. A panic or a hard fault blinks the LED on GPIO 4 quickly.

use core::arch::global_asm;

use crate::abi::Program;

mod sched;

// ---- boot ---------------------------------------------------------------

/// The second-stage boot loader. `GENERIC_03H` reads the flash with the
/// plain `03h` command, which every flash chip supports; faster loaders
/// need the exact chip.
#[unsafe(link_section = ".boot2")]
#[used]
#[unsafe(no_mangle)]
pub static AETHER_BOOT2: [u8; 256] = rp2040_boot2::BOOT_LOADER_GENERIC_03H;

type Handler = unsafe extern "C" fn() -> !;

unsafe extern "C" {
    fn aether_reset() -> !;
}

/// The Cortex-M exception vectors after the initial stack pointer, which
/// the linker script puts first: reset, NMI, hard fault, then reserved
/// entries, SVCall, PendSV and SysTick.
#[unsafe(link_section = ".vector_table.exceptions")]
#[used]
#[unsafe(no_mangle)]
pub static AETHER_VECTORS: [Handler; 15] = [
    aether_reset,
    hard_fault,
    hard_fault,
    hard_fault,
    hard_fault,
    hard_fault,
    hard_fault,
    hard_fault,
    hard_fault,
    hard_fault,
    hard_fault,
    hard_fault,
    hard_fault,
    hard_fault,
    hard_fault,
];

// Zeroes `.bss`, copies `.data` and calls `aether_board_start`. In
// assembly so that no Rust code runs before statics are set up.
global_asm!(
    ".section .text.aether_reset, \"ax\"",
    ".global aether_reset",
    ".type aether_reset, %function",
    ".thumb_func",
    "aether_reset:",
    "    ldr r0, =__sbss",
    "    ldr r1, =__ebss",
    "    movs r2, #0",
    "1:  cmp r0, r1",
    "    beq 2f",
    "    stm r0!, {{r2}}",
    "    b 1b",
    "2:  ldr r0, =__sdata",
    "    ldr r1, =__edata",
    "    ldr r2, =__sidata",
    "3:  cmp r0, r1",
    "    beq 4f",
    "    ldm r2!, {{r3}}",
    "    stm r0!, {{r3}}",
    "    b 3b",
    "4:  bl aether_board_start",
    "    b .",
    ".ltorg",
);

/// The timer's value when the program started: time 0.
static mut START_US: u64 = 0;

/// Starts the board and runs the program.
#[unsafe(no_mangle)]
extern "C" fn aether_board_start() -> ! {
    clocks();
    unreset(RESET_IO_BANK0 | RESET_PADS_BANK0 | RESET_TIMER);
    unsafe { START_US = micros() };
    unsafe extern "C" {
        fn main(argc: i32, argv: *const *const u8) -> i32;
    }
    unsafe { main(0, core::ptr::null()) };
    halt()
}

/// The crystal and PLLs: 125 MHz system clock, and a 1 MHz tick for the
/// timer.
fn clocks() {
    use rp2040_hal as hal;
    let Some(mut p) = hal::pac::Peripherals::take() else {
        return;
    };
    let mut watchdog = hal::Watchdog::new(p.WATCHDOG);
    let _ = hal::clocks::init_clocks_and_plls(
        12_000_000,
        p.XOSC,
        p.CLOCKS,
        p.PLL_SYS,
        p.PLL_USB,
        &mut p.RESETS,
        &mut watchdog,
    );
}

// ---- registers (RP2040 datasheet, chapter 2) -------------------------------

fn read(addr: usize) -> u32 {
    unsafe { core::ptr::read_volatile(addr as *const u32) }
}

fn write(addr: usize, value: u32) {
    unsafe { core::ptr::write_volatile(addr as *mut u32, value) }
}

const RESETS: usize = 0x4000_c000;
const RESET_IO_BANK0: u32 = 1 << 5;
const RESET_PADS_BANK0: u32 = 1 << 8;
const RESET_TIMER: u32 = 1 << 21;
/// Writes here clear bits (the atomic clear alias).
const CLEAR: usize = 0x3000;

/// Takes blocks out of reset and waits until they're ready.
fn unreset(bits: u32) {
    write(RESETS + CLEAR, bits);
    while read(RESETS + 0x8) & bits != bits {}
}

const TIMER: usize = 0x4005_4000;

/// Microseconds since boot, from the timer's raw registers.
fn micros() -> u64 {
    loop {
        let hi = read(TIMER + 0x24);
        let lo = read(TIMER + 0x28);
        if read(TIMER + 0x24) == hi {
            return (u64::from(hi) << 32) | u64::from(lo);
        }
    }
}

/// Nanoseconds since the program started.
pub fn now() -> i64 {
    ((micros() - unsafe { START_US }) * 1000) as i64
}

const SIO: usize = 0xd000_0000;
const GPIO_OUT_SET: usize = SIO + 0x14;
const GPIO_OUT_CLR: usize = SIO + 0x18;
const GPIO_OUT_XOR: usize = SIO + 0x1c;
const GPIO_OE_SET: usize = SIO + 0x24;
const IO_BANK0: usize = 0x4001_4000;
/// `FUNCSEL` 5: the pin is driven by the processor (SIO).
const FUNC_SIO: u32 = 5;

/// Makes a GPIO an output driven by the processor, low.
fn output(n: u32) {
    write(GPIO_OUT_CLR, 1 << n);
    write(GPIO_OE_SET, 1 << n);
    write(IO_BANK0 + 4 + 8 * n as usize, FUNC_SIO);
}

/// The Shrike-Lite's user LED.
const LED: u32 = 4;

/// Stops, blinking the LED about 8 times a second: a panic or a hard
/// fault.
fn halt() -> ! {
    output(LED);
    loop {
        write(GPIO_OUT_XOR, 1 << LED);
        // About 60 ms at 125 MHz (or longer, if the clocks didn't start).
        for _ in 0..2_000_000 {
            core::hint::spin_loop();
        }
    }
}

unsafe extern "C" fn hard_fault() -> ! {
    halt()
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    halt()
}

// ---- output -------------------------------------------------------------

/// A line of output. Nowhere to go until USB serial (sitting 54).
pub fn emit(_line: &str) {}

/// A loop iteration in compiled code. Preemption and deadlines come in
/// sittings 52–53.
pub fn tick() -> u8 {
    0
}

// ---- peripherals --------------------------------------------------------

/// An `OutputPin` handle is its pin's handle with this bit.
pub const OUTPUT: i64 = 0x100;

/// The first pin's handle: `pins.gpio0`.
const PIN_BASE: i64 = 64;

/// A peripheral taken from the board.
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_peripheral(id: u32) -> i64 {
    i64::from(id)
}

/// `Pin.into_output`.
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_pin_into_output(pin: i64) -> i64 {
    if let Ok(n) = u32::try_from(pin - PIN_BASE)
        && n < 30
    {
        output(n);
    }
    pin | OUTPUT
}

/// `OutputPin.set_low` (0), `set_high` (1) and `toggle` (2).
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_pin_set(pin: i64, op: u8) {
    let Ok(n) = u32::try_from((pin & 0xFF) - PIN_BASE) else {
        return;
    };
    if n >= 30 {
        return;
    }
    let reg = match op {
        0 => GPIO_OUT_CLR,
        1 => GPIO_OUT_SET,
        _ => GPIO_OUT_XOR,
    };
    write(reg, 1 << n);
}

/// `Adc.read`: 1, `Timeout`, until the ADC is supported (sitting 54).
///
/// # Safety
///
/// `value` points to a `UInt16`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_adc_read(_adc: i64, _ch: u8, _value: *mut u16) -> u8 {
    1
}

/// `Uart.write`: 2, `Disconnected`, until USB serial (sitting 54).
///
/// # Safety
///
/// `bytes` points to `len` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_uart_write(_uart: i64, _bytes: *const u8, _len: u64) -> u8 {
    2
}

/// Runs the program on the board; never returns.
///
/// # Safety
///
/// `program` is the program's table, as the compiler emits it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_main(_argc: i32, _argv: *const *const u8, program: *const Program) -> i32 {
    sched::run(unsafe { &*program })
}
