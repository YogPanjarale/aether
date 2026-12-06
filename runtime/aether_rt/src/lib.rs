//! The Aether runtime.
//!
//! Compiled programs link against this library. It has two layers:
//!
//! - **The portable core** (`no_std`, no allocator): channels, pools,
//!   faults, the scheduler, log formatting and CCSDS helpers. It works only
//!   on the tables the compiler emits ([`abi`]), so all memory is static.
//! - **The platform layer.** In M1 that's the simulator ([`sim`], feature
//!   `sim`): it runs on the host with `std`, prints log lines to stdout and
//!   provides `aether_rt_main`, which the program's `main` calls.
//!
//! The functions compiled code calls are the `aether_rt_*` functions below.
//! Their signatures are documented in `compiler/aether_llvm`, which emits
//! the calls.
//!
//! # The simulator, as of sitting 34
//!
//! Time is simulated and starts at 0. Periodic tasks are released at
//! multiples of their period. A task released by a channel is released
//! when the channel holds a message and its `min_interval` has passed
//! since its last release. Released tasks run one at a time, highest rank
//! first, and **each activation takes no simulated time**: execution times,
//! deadlines and `TimingFault` come with the runtime row (sittings 38–42),
//! as do the sensor models behind `Adc` and the UART link.

#![no_std]

#[cfg(feature = "sim")]
extern crate std;

pub mod abi;
mod board;
mod ccsds;
mod channel;
mod fmt;
mod sched;
#[cfg(feature = "sim")]
pub mod sim;

use core::cell::UnsafeCell;

use abi::{Program, Task};

/// The runtime's state. The simulator is single-threaded.
struct State {
    program: *const Program,
    now: i64,
    /// The running task, for log lines.
    task: *const Task,
    /// Faults recorded since start.
    faults: u32,
    /// The fault the running activation raised: kind and variant.
    raised: Option<(u32, u32)>,
    /// Set when something compiled code did must stop the simulation.
    stop: Option<&'static str>,
    line: fmt::Line,
    board: board::Board,
    sequences: [u16; 2048],
}

struct Global(UnsafeCell<State>);

// The simulator runs on one thread.
unsafe impl Sync for Global {}

static STATE: Global = Global(UnsafeCell::new(State {
    program: core::ptr::null(),
    now: 0,
    task: core::ptr::null(),
    faults: 0,
    raised: None,
    stop: None,
    line: fmt::Line::new(),
    board: board::Board::new(),
    sequences: [0; 2048],
}));

/// The runtime's state.
///
/// # Safety
///
/// One thread, and no two of these references alive at once: each runtime
/// function takes it once.
#[allow(clippy::mut_from_ref)]
unsafe fn state() -> &'static mut State {
    unsafe { &mut *STATE.0.get() }
}

/// The `kind` of a runtime fault (`aether_llvm::FAULT_ARITHMETIC`, …).
pub const FAULT_ARITHMETIC: u32 = 0xFFFF_FF01;
pub const FAULT_CONTRACT: u32 = 0xFFFF_FF02;

/// Writes a line of output: stdout in the simulator.
fn emit(line: &str) {
    #[cfg(feature = "sim")]
    sim::emit(line);
    #[cfg(not(feature = "sim"))]
    {
        unsafe extern "C" {
            fn aether_platform_write(ptr: *const u8, len: usize);
        }
        unsafe { aether_platform_write(line.as_ptr(), line.len()) };
    }
}

// ---- faults and pools ---------------------------------------------------

/// Records a fault raised by the running activation.
///
/// # Safety
///
/// Called by compiled code; `value` points to `size` bytes or is null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_raise(kind: u32, variant: u32, _value: *const u8, _size: u64) {
    let s = unsafe { state() };
    s.raised = Some((kind, variant));
}

/// Returns a pool slot.
///
/// # Safety
///
/// `slot` came from `aether_rt_pool_take`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_owned_drop(slot: *mut u8) {
    let s = unsafe { state() };
    if !unsafe { channel::free_slot(s.program, slot) } {
        s.stop = Some("internal error: a pool slot that no pool owns was dropped");
    }
}

/// `pool.take`: a free slot, or null.
///
/// # Safety
///
/// `pool` is one of the program's pools.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_pool_take(pool: *mut abi::Pool) -> *mut u8 {
    unsafe { channel::take_slot(&mut *pool) }
}

// ---- channels -----------------------------------------------------------

/// `ch.tx.send(x)`: 0 when `x` was moved into the channel, 1 when it's
/// full and the policy is `reject` (the caller keeps `x`).
///
/// # Safety
///
/// `ch` is one of the program's channels; `value` points to an item.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_send(ch: *mut abi::Channel, value: *const u8) -> u8 {
    let ch = unsafe { &mut *ch };
    if ch.len == ch.capacity {
        match ch.overflow {
            abi::OVERFLOW_DROP_OLDEST => unsafe { channel::drop_oldest(ch) },
            abi::OVERFLOW_REJECT => return 1,
            _ => {
                let s = unsafe { state() };
                s.stop = Some(
                    "`send` on a full channel with `overflow = block`, which the simulator doesn't model yet",
                );
                return 1;
            }
        }
    }
    unsafe { channel::push(ch, value) };
    0
}

/// `ch.tx.try_send(x)`: like `send` with `reject`.
///
/// # Safety
///
/// As [`aether_rt_send`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_try_send(ch: *mut abi::Channel, value: *const u8) -> u8 {
    let ch = unsafe { &mut *ch };
    if ch.len == ch.capacity {
        return 1;
    }
    unsafe { channel::push(ch, value) };
    0
}

/// `ch.rx.try_recv()`: 1 and the oldest item moved to `out`, or 0.
///
/// # Safety
///
/// `ch` is one of the program's channels; `out` has room for an item.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_try_recv(ch: *mut abi::Channel, out: *mut u8) -> u8 {
    u8::from(unsafe { channel::pop(&mut *ch, out) })
}

/// `ch.rx.take()`, in the task the channel released.
///
/// # Safety
///
/// As [`aether_rt_try_recv`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_take(ch: *mut abi::Channel, out: *mut u8) {
    if !unsafe { channel::pop(&mut *ch, out) } {
        let s = unsafe { state() };
        s.stop = Some("internal error: `take()` on an empty channel");
    }
}

// ---- services -----------------------------------------------------------

/// `clock.now()`: nanoseconds since start.
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_clock_now() -> i64 {
    unsafe { state() }.now
}

/// `fault_log.count()`, saturating.
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_fault_count() -> u16 {
    u16::try_from(unsafe { state() }.faults).unwrap_or(u16::MAX)
}

/// The next CCSDS sequence count for an APID (14 bits, wrapping).
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_ccsds_sequence(apid: u16) -> u16 {
    let s = unsafe { state() };
    let c = &mut s.sequences[usize::from(apid & 0x7FF)];
    let now = *c;
    *c = (now + 1) & 0x3FFF;
    now
}

/// CRC-16/CCITT-FALSE of `len` bytes.
///
/// # Safety
///
/// `ptr` points to `len` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_crc16(ptr: *const u8, len: u64) -> u16 {
    ccsds::crc16(unsafe { core::slice::from_raw_parts(ptr, len as usize) })
}

pub use board::{
    aether_rt_adc_read, aether_rt_peripheral, aether_rt_pin_into_output, aether_rt_pin_set,
    aether_rt_uart_write,
};
pub use fmt::{
    aether_rt_log_begin, aether_rt_log_bool, aether_rt_log_char, aether_rt_log_duration, aether_rt_log_end,
    aether_rt_log_f32, aether_rt_log_f64, aether_rt_log_i64, aether_rt_log_quantity, aether_rt_log_text,
    aether_rt_log_u64,
};
pub use sched::run;
