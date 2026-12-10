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
//! # As of sitting 53
//!
//! Time comes from the RP2040's 1 MHz timer. Tasks are preempted by tasks
//! of higher rank as soon as those are released, and raise `TimingFault`
//! at their deadlines as in the simulator ([`sched`]). Pins and the ADC
//! work. Log lines and packets go to the PC over the USB serial port
//! ([`usb`]). A panic or a hard fault blinks the LED on GPIO 4 quickly.

use core::arch::global_asm;

use crate::abi::Program;

mod sched;
mod usb;

// ---- boot ---------------------------------------------------------------

/// The second-stage boot loader. `GENERIC_03H` reads the flash with the
/// plain `03h` command, which every flash chip supports; faster loaders
/// need the exact chip.
#[unsafe(link_section = ".boot2")]
#[used]
#[unsafe(no_mangle)]
pub static AETHER_BOOT2: [u8; 256] = rp2040_boot2::BOOT_LOADER_GENERIC_03H;

type Handler = unsafe extern "C" fn();

unsafe extern "C" {
    fn aether_reset();
}

/// The Cortex-M exception vectors after the initial stack pointer, which
/// the linker script puts first: reset, NMI, hard fault, then reserved
/// entries, SVCall, PendSV and SysTick; then the RP2040's 32 interrupts,
/// of which the timer's alarm 0 (0) and the USB controller's (5) are used.
#[unsafe(link_section = ".vector_table.exceptions")]
#[used]
#[unsafe(no_mangle)]
pub static AETHER_VECTORS: [Handler; 15 + 32] = {
    let mut v: [Handler; 47] = [hard_fault; 47];
    v[0] = aether_reset;
    v[10] = sched::aether_svc;
    v[13] = sched::aether_pendsv;
    v[15] = sched::ALARM;
    v[15 + 5] = usb::interrupt;
    v
};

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
    unreset(RESET_IO_BANK0 | RESET_PADS_BANK0 | RESET_TIMER);
    // The LED stays on until the program's first task changes it: steady
    // on means start-up got stuck.
    output(LED);
    write(GPIO_OUT_SET, 1 << LED);
    unsafe { START_US = micros() };
    if !peripherals() {
        halt();
    }
    // Only now: the ADC's reset can't finish without its clock, which
    // `peripherals` starts.
    unreset(RESET_ADC);
    start_adc();
    unsafe extern "C" {
        fn main(argc: i32, argv: *const *const u8) -> i32;
    }
    unsafe { main(0, core::ptr::null()) };
    halt()
}

/// The crystal and PLLs (125 MHz system clock, 48 MHz for USB and the
/// ADC, a 1 MHz tick for the timer), then the USB serial port. False if
/// the clocks didn't start.
fn peripherals() -> bool {
    use rp2040_hal as hal;
    let Some(mut p) = hal::pac::Peripherals::take() else {
        return false;
    };
    let mut watchdog = hal::Watchdog::new(p.WATCHDOG);
    let Ok(clocks) = hal::clocks::init_clocks_and_plls(
        12_000_000,
        p.XOSC,
        p.CLOCKS,
        p.PLL_SYS,
        p.PLL_USB,
        &mut p.RESETS,
        &mut watchdog,
    ) else {
        return false;
    };
    usb::start(hal::usb::UsbBus::new(
        p.USBCTRL_REGS,
        p.USBCTRL_DPRAM,
        clocks.usb_clock,
        true,
        &mut p.RESETS,
    ));
    true
}

// ---- registers (RP2040 datasheet, chapter 2) -------------------------------

fn read(addr: usize) -> u32 {
    unsafe { core::ptr::read_volatile(addr as *const u32) }
}

fn write(addr: usize, value: u32) {
    unsafe { core::ptr::write_volatile(addr as *mut u32, value) }
}

const RESETS: usize = 0x4000_c000;
const RESET_ADC: u32 = 1 << 0;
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

/// The timer's count when the program started, in microseconds.
fn start_us() -> u64 {
    unsafe { START_US }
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

unsafe extern "C" fn hard_fault() {
    halt()
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    halt()
}

// ---- output -------------------------------------------------------------

/// A line of output, to the USB serial port.
pub fn emit(line: &str) {
    usb::line(line);
}

/// A loop iteration in compiled code: 1, having raised `TimingFault`, if
/// the activation has reached its deadline. Preemption needs no help from
/// compiled code on the board.
pub fn tick() -> u8 {
    u8::from(sched::overdue())
}

/// Holds off preemption while a runtime operation changes shared state.
pub use sched::{lock, unlock};

/// After a `send`: the message may release a task of higher rank.
pub fn sent() {
    sched::pend();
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

const ADC: usize = 0x4004_c000;
const ADC_CS: usize = ADC;
const ADC_RESULT: usize = ADC + 0x04;
const ADC_EN: u32 = 1 << 0;
/// Powers the temperature sensor, channel 4.
const ADC_TS_EN: u32 = 1 << 1;
const ADC_START_ONCE: u32 = 1 << 2;
const ADC_READY: u32 = 1 << 8;
const ADC_ERR: u32 = 1 << 9;
const PADS_BANK0: usize = 0x4001_c000;

/// Powers the ADC and the temperature sensor, and makes GPIO 26 to 29
/// analog inputs: no digital input or output on their pads.
fn start_adc() {
    write(ADC_CS, ADC_EN | ADC_TS_EN);
    for n in 26..30 {
        // `OD` (bit 7) set, `IE` (bit 6) clear.
        let pad = PADS_BANK0 + 4 + 4 * n;
        write(pad, (read(pad) | 1 << 7) & !(1 << 6));
    }
    while read(ADC_CS) & ADC_READY == 0 {}
}

/// `Adc.read`: 0 and the 12-bit result, or 1, `Timeout`, if the conversion
/// fails or doesn't finish in 100 us (it takes 2 us). Channels 0 to 3 are
/// GPIO 26 to 29, and 4 is the temperature sensor; others time out.
///
/// # Safety
///
/// `value` points to a `UInt16`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_adc_read(_adc: i64, ch: u8, value: *mut u16) -> u8 {
    if ch > 4 {
        return 1;
    }
    write(ADC_CS, ADC_EN | ADC_TS_EN | u32::from(ch) << 12 | ADC_START_ONCE);
    let start = micros();
    loop {
        let cs = read(ADC_CS);
        if cs & ADC_READY != 0 {
            if cs & ADC_ERR != 0 {
                return 1;
            }
            unsafe { *value = (read(ADC_RESULT) & 0xFFF) as u16 };
            return 0;
        }
        if micros() - start > 100 {
            return 1;
        }
    }
}

/// The handle of `usb`, the board's USB serial port.
const USB: i64 = 4;

/// `Uart.write`: on `usb`, the bytes go to the PC as a `#` line (see
/// `usb`); 1, `Busy`, if they don't fit in the buffer. Other handles are
/// 2, `Disconnected`.
///
/// # Safety
///
/// `bytes` points to `len` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_uart_write(uart: i64, bytes: *const u8, len: u64) -> u8 {
    if uart != USB {
        return 2;
    }
    let data = unsafe { core::slice::from_raw_parts(bytes, len as usize) };
    if usb::packet(now(), data) { 0 } else { 1 }
}

/// `Uart.read`: on `usb`, what the PC has sent (see `usb`), with the count
/// in `n`; it never waits. Other handles are 2, `Disconnected`.
///
/// # Safety
///
/// `bytes` points to `len` writable bytes, and `n` to a `Size`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_uart_read(uart: i64, bytes: *mut u8, len: u64, n: *mut u64) -> u8 {
    unsafe { *n = 0 };
    if uart != USB {
        return 2;
    }
    if len > 0 {
        let buf = unsafe { core::slice::from_raw_parts_mut(bytes, len as usize) };
        unsafe { *n = usb::read(buf) as u64 };
    }
    0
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
