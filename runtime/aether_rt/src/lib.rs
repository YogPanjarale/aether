//! The Aether runtime.
//!
//! Compiled programs link against this library. It has two layers:
//!
//! - **The portable core** (`no_std`, no allocator): channels, pools,
//!   faults, the scheduler, log formatting and CCSDS helpers. It works only
//!   on the tables the compiler emits ([`abi`]), so all memory is static.
//! - **The platform layer.** In M1 that's the simulator ([`sim`], feature
//!   `sim`): it runs on the host with `std`, prints log lines to stdout and
//!   provides `aether_rt_main`, which the program's `main` calls. Native
//!   programs' heaps ([`heap`]) are only here: they use the host's
//!   allocator.
//!
//! The functions compiled code calls are the `aether_rt_*` functions below.
//! Their signatures are documented in `compiler/aether_llvm`, which emits
//! the calls.
//!
//! # The simulator, as of sitting 39
//!
//! Time is simulated and starts at 0. Periodic tasks are released at
//! multiples of their period. A task released by a channel is released
//! when the channel holds a message and its `min_interval` has passed
//! since its last release. Released tasks run one at a time, highest rank
//! first. An activation takes simulated time: compiled code counts cycles
//! ([`aether_rt_cycles`], 10 ns each) and an ADC read takes 50 us. A task
//! of higher rank preempts at the next loop iteration, `send` or ADC read
//! (see `sched`). An activation still running at its deadline raises
//! `TimingFault`. The sensor models behind `Adc` and the UART link come in
//! sittings 40–41.

#![no_std]

#[cfg(any(feature = "sim", feature = "os"))]
extern crate std;
// Heaps, maps and text writes need an allocator: the system's in the
// simulator, the runtime's own in a web page (`browser::alloc`).
#[cfg(any(feature = "sim", feature = "browser", feature = "os"))]
extern crate alloc;

pub mod abi;
#[cfg(not(any(feature = "rp2040", feature = "browser", feature = "os")))]
mod board;
#[cfg(feature = "sim")]
mod bridge;
#[cfg(feature = "browser")]
mod browser;
mod ccsds;
mod channel;
#[cfg(feature = "os")]
mod cores;
#[cfg(any(feature = "browser", feature = "os"))]
mod events;
mod fmt;
#[cfg(any(feature = "sim", feature = "os"))]
mod fs;
#[cfg(any(feature = "sim", feature = "browser", feature = "os"))]
pub mod heap;
#[cfg(not(any(feature = "rp2040", feature = "browser", feature = "os")))]
mod link;
#[cfg(any(feature = "sim", feature = "browser", feature = "os"))]
pub mod map;
#[cfg(any(feature = "sim", feature = "os"))]
mod net;
#[cfg(feature = "os")]
mod os;
mod par;
#[cfg(any(feature = "sim", feature = "os"))]
mod replies;
#[cfg(feature = "os")]
mod spawn;

/// The simulator runs only the tasks a system declares: `TaskGroup.spawn`
/// says the group is full, and a group has no tasks (SPEC E.19).
#[cfg(feature = "sim")]
mod spawn_sim {
    #[unsafe(no_mangle)]
    pub extern "C" fn aether_rt_group_spawn(
        _group: *mut *mut u8,
        _capacity: u64,
        _poll: unsafe extern "C" fn(*mut u8) -> u8,
        _size: u64,
        _align: u64,
    ) -> *mut u8 {
        core::ptr::null_mut()
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn aether_rt_group_len(_group: *const *mut u8) -> u64 {
        0
    }
}
#[cfg(feature = "rp2040")]
mod rp2040;
#[cfg(feature = "sim")]
mod sched;
#[cfg(feature = "sim")]
mod script;
#[cfg(feature = "sim")]
pub mod sim;
#[cfg(feature = "sim")]
mod trace;
#[cfg(any(feature = "sim", feature = "os"))]
mod ws;

use core::cell::UnsafeCell;

use abi::{Program, Task};

/// The runtime's state. In the simulator each task has a thread, but only
/// one thread runs at a time (see `sched`), handing over through a mutex.
// The simulated clock's fields are unused on the board.
#[cfg_attr(
    any(feature = "rp2040", feature = "browser", feature = "os"),
    allow(dead_code)
)]
struct State {
    program: *const Program,
    /// The simulated time when the cycle count was last read into it.
    base_time: i64,
    /// [`aether_rt_cycles`] at `base_time`.
    base_cycles: u64,
    /// The running task, for log lines.
    task: *const Task,
    /// Faults recorded since start, and how many were `TimingFault`.
    faults: u32,
    deadline_misses: u32,
    /// The fault the running activation raised: kind and variant.
    raised: Option<(u32, u32)>,
    /// Set when something compiled code did must stop the simulation.
    stop: Option<&'static str>,
    /// What the async task being polled waits for, when it suspends.
    wait: Wait,
    line: fmt::Line,
    /// A `Text.write` in progress: the pieces go here instead of `line`.
    #[cfg(any(feature = "sim", feature = "browser", feature = "os"))]
    // Boxed, so `None` is all zeros and the state stays out of a web
    // page's data (a `Vec`'s `None` isn't).
    capture: Option<alloc::boxed::Box<heap::Capture>>,
    #[cfg(not(any(feature = "rp2040", feature = "browser", feature = "os")))]
    board: board::Board,
    sequences: [u16; 2048],
}

struct Global(UnsafeCell<State>);

// One thread at a time uses it, and threads hand over through a mutex.
unsafe impl Sync for Global {}

static STATE: Global = Global(UnsafeCell::new(State {
    program: core::ptr::null(),
    base_time: 0,
    base_cycles: 0,
    task: core::ptr::null(),
    faults: 0,
    deadline_misses: 0,
    raised: None,
    stop: None,
    wait: Wait::NONE,
    line: fmt::Line::new(),
    #[cfg(any(feature = "sim", feature = "browser", feature = "os"))]
    capture: None,
    #[cfg(not(any(feature = "rp2040", feature = "browser", feature = "os")))]
    board: board::Board::new(),
    sequences: [0; 2048],
}));

/// What a suspended async task waits for: a time, a message on a
/// channel, a signal from JavaScript (in a web page), or more than one
/// (the first wakes it).
#[derive(Clone, Copy)]
pub(crate) struct Wait {
    pub until: Option<i64>,
    pub channel: *const abi::Channel,
    /// A key JavaScript or `epoll` signals; 0 for none.
    #[cfg_attr(not(any(feature = "browser", feature = "os")), allow(dead_code))]
    pub signal: u32,
}

impl Wait {
    pub const NONE: Wait = Wait {
        until: None,
        channel: core::ptr::null(),
        signal: 0,
    };
}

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

/// The work compiled code has done, in cycles: each block of AIR adds its
/// statement count when it starts. Simulated time moves on by
/// [`NS_PER_CYCLE`] per cycle while a task runs.
#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static mut aether_rt_cycles: u64 = 0;

/// The simulated processor: 100 MHz, one AIR statement per cycle.
pub const NS_PER_CYCLE: i64 = 10;

#[cfg(not(any(feature = "rp2040", feature = "browser", feature = "os")))]
fn cycles() -> u64 {
    unsafe { core::ptr::read_volatile(&raw const aether_rt_cycles) }
}

/// Charges `ns` of simulated time to the running task, for runtime
/// operations that take time on the board (an ADC conversion).
#[cfg(not(any(feature = "rp2040", feature = "browser", feature = "os")))]
fn charge(ns: i64) {
    let c = (ns / NS_PER_CYCLE) as u64;
    unsafe { core::ptr::write_volatile(&raw mut aether_rt_cycles, cycles() + c) };
}

/// The time now, in nanoseconds since start: simulated, or from the
/// board's timer.
#[cfg(feature = "rp2040")]
fn now() -> i64 {
    rp2040::now()
}

/// The time now in a web page or on an operating system: from the
/// platform's clock.
#[cfg(any(feature = "browser", feature = "os"))]
fn now() -> i64 {
    events::now()
}

/// The simulated time now, in nanoseconds since start.
#[cfg(not(any(feature = "rp2040", feature = "browser", feature = "os")))]
fn now() -> i64 {
    let s = unsafe { state() };
    s.base_time + (cycles() - s.base_cycles) as i64 * NS_PER_CYCLE
}

/// Sets the simulated time, with the cycle count as it is now.
#[cfg(not(any(feature = "rp2040", feature = "browser", feature = "os")))]
fn set_now(t: i64) {
    let s = unsafe { state() };
    s.base_time = t;
    s.base_cycles = cycles();
}

/// The `kind` of a runtime fault (`aether_llvm::FAULT_ARITHMETIC`, …).
pub const FAULT_ARITHMETIC: u32 = 0xFFFF_FF01;
pub const FAULT_CONTRACT: u32 = 0xFFFF_FF02;
pub const FAULT_TIMING: u32 = 0xFFFF_FF03;
/// `MemoryFault.Exhausted`: a heap with `exhausted = raise` at its limit.
pub const FAULT_MEMORY: u32 = 0xFFFF_FF04;

/// Writes a line of output: stdout in the simulator.
fn emit(line: &str) {
    #[cfg(feature = "sim")]
    sim::emit(line);
    #[cfg(feature = "rp2040")]
    rp2040::emit(line);
    #[cfg(feature = "browser")]
    browser::emit(line);
    #[cfg(feature = "os")]
    os::emit(line);
    #[cfg(not(any(feature = "sim", feature = "rp2040", feature = "browser", feature = "os")))]
    {
        unsafe extern "C" {
            fn aether_platform_write(ptr: *const u8, len: usize);
        }
        unsafe { aether_platform_write(line.as_ptr(), line.len()) };
    }
}

// ---- faults and pools ---------------------------------------------------

/// Writes the name of a raised fault: `ArithmeticFault`,
/// `PowerFault.LowBattery`.
fn fault_name(line: &mut fmt::Line, raised: Option<(u32, u32)>) {
    use core::fmt::Write as _;
    match raised {
        Some((FAULT_ARITHMETIC, _)) => {
            let _ = line.write_str("ArithmeticFault");
        }
        Some((FAULT_CONTRACT, _)) => {
            let _ = line.write_str("ContractFault");
        }
        Some((FAULT_TIMING, _)) => {
            let _ = line.write_str("TimingFault");
        }
        // Heaps are in native programs and web pages.
        #[cfg(any(feature = "sim", feature = "browser", feature = "os"))]
        Some((FAULT_MEMORY, _)) => {
            let _ = line.write_str("MemoryFault.Exhausted");
        }
        Some((kind, variant)) => {
            let program = unsafe { state().program.as_ref() };
            // A module without systems has no fault table.
            if let Some(program) = program
                && kind < program.fault_count
            {
                let f = unsafe { &*program.faults.add(kind as usize) };
                let _ = line.write_str(f.name.as_str());
                if variant < f.variant_count {
                    let v = unsafe { &*f.variants.add(variant as usize) };
                    let _ = write!(line, ".{}", v.as_str());
                }
            } else {
                let _ = write!(line, "fault {kind}");
            }
        }
        None => {
            let _ = line.write_str("a fault");
        }
    }
}

/// Runs a runtime operation on state that tasks share: on the board, a
/// task of higher rank can't preempt it midway.
#[inline]
fn exclusive<R>(f: impl FnOnce() -> R) -> R {
    #[cfg(feature = "rp2040")]
    {
        rp2040::lock();
        let r = f();
        rp2040::unlock();
        r
    }
    // Elsewhere one task runs at a time.
    #[cfg(not(feature = "rp2040"))]
    f()
}

/// Records a fault raised by the running activation.
///
/// # Safety
///
/// Called by compiled code; `value` points to `size` bytes or is null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_raise(kind: u32, variant: u32, _value: *const u8, _size: u64) {
    // A `par` worker keeps its fault until they have all finished.
    #[cfg(any(feature = "sim", feature = "os"))]
    if par::caught(kind, variant) {
        return;
    }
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
    exclusive(|| {
        let s = unsafe { state() };
        if !unsafe { channel::free_slot(s.program, slot) } {
            s.stop = Some("internal error: a pool slot that no pool owns was dropped");
        }
    })
}

/// `pool.take`: a free slot, or null.
///
/// # Safety
///
/// `pool` is one of the program's pools.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_pool_take(pool: *mut abi::Pool) -> *mut u8 {
    exclusive(|| unsafe { channel::take_slot(&mut *pool) })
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
    let r = exclusive(|| unsafe { send(ch, value) });
    // The message may release a task of higher priority.
    #[cfg(feature = "sim")]
    sched::preemption_point();
    #[cfg(feature = "rp2040")]
    rp2040::sent();
    r
}

unsafe fn send(ch: *mut abi::Channel, value: *const u8) -> u8 {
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
    let r = exclusive(|| {
        let ch = unsafe { &mut *ch };
        if ch.len == ch.capacity {
            return 1;
        }
        unsafe { channel::push(ch, value) };
        0
    });
    #[cfg(feature = "sim")]
    sched::preemption_point();
    #[cfg(feature = "rp2040")]
    rp2040::sent();
    r
}

/// `ch.rx.try_recv()`: 1 and the oldest item moved to `out`, or 0.
///
/// # Safety
///
/// `ch` is one of the program's channels; `out` has room for an item.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_try_recv(ch: *mut abi::Channel, out: *mut u8) -> u8 {
    u8::from(exclusive(|| unsafe { channel::pop(&mut *ch, out) }))
}

/// One try of `ch.rx.recv().await`: as [`aether_rt_try_recv`], but an empty
/// channel is what the polled task waits for.
///
/// # Safety
///
/// As [`aether_rt_try_recv`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_recv(ch: *mut abi::Channel, out: *mut u8) -> u8 {
    let got = exclusive(|| unsafe { channel::pop(&mut *ch, out) });
    if !got {
        unsafe { state() }.wait.channel = ch;
    }
    u8::from(got)
}

// ---- channels between cores (SPEC E.21) --------------------------------
//
// Only native programs have them: on Linux, and on the simulator.

/// Core `core`'s copy of a `PerCore` channel. With one core, as on the
/// simulator, the template is the channel; compiled code checks `core`
/// against [`aether_rt_core_count`] first.
#[cfg(any(feature = "os", feature = "sim"))]
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_core_channel(template: *mut abi::Channel, core: u64) -> *mut abi::Channel {
    #[cfg(feature = "os")]
    if let Some(p) = cores::channel(template, core) {
        return p;
    }
    if core == 0 {
        template
    } else {
        core::ptr::null_mut()
    }
}

/// `ch.of(i).tx.send(x)`: as [`aether_rt_send`].
///
/// # Safety
///
/// `ch` came from [`aether_rt_core_channel`]; `value` points to an item.
#[cfg(any(feature = "os", feature = "sim"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_core_send(ch: *mut abi::Channel, value: *const u8) -> u8 {
    #[cfg(feature = "os")]
    if let Some(r) = cores::send(ch, value, false) {
        return r;
    }
    unsafe { aether_rt_send(ch, value) }
}

/// `ch.of(i).tx.try_send(x)`: as [`aether_rt_try_send`].
///
/// # Safety
///
/// As [`aether_rt_core_send`].
#[cfg(any(feature = "os", feature = "sim"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_core_try_send(ch: *mut abi::Channel, value: *const u8) -> u8 {
    #[cfg(feature = "os")]
    if let Some(r) = cores::send(ch, value, true) {
        return r;
    }
    unsafe { aether_rt_try_send(ch, value) }
}

/// `ch.mine().rx.try_recv()`: as [`aether_rt_try_recv`].
///
/// # Safety
///
/// `ch` came from [`aether_rt_core_channel`]; `out` has room for an item.
#[cfg(any(feature = "os", feature = "sim"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_core_try_recv(ch: *mut abi::Channel, out: *mut u8) -> u8 {
    #[cfg(feature = "os")]
    if let Some(got) = cores::recv(ch, out) {
        return u8::from(got);
    }
    unsafe { aether_rt_try_recv(ch, out) }
}

/// One try of `ch.mine().rx.recv().await`: as [`aether_rt_recv`].
///
/// # Safety
///
/// As [`aether_rt_core_try_recv`].
#[cfg(any(feature = "os", feature = "sim"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_core_recv(ch: *mut abi::Channel, out: *mut u8) -> u8 {
    #[cfg(feature = "os")]
    if let Some(got) = cores::recv(ch, out) {
        if !got {
            unsafe { state() }.wait.channel = ch;
        }
        return u8::from(got);
    }
    unsafe { aether_rt_recv(ch, out) }
}

/// `answers.reserve()` on reply slots (SPEC E.22): a ticket, or 0 when
/// every slot of this core's is out.
#[cfg(any(feature = "os", feature = "sim"))]
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_reply_reserve(template: *const abi::Channel) -> u64 {
    replies::reserve(template)
}

/// `answers.answer(ticket, value)`: 1 if the answer went in.
///
/// # Safety
///
/// `template` is reply slots' record; `value` points to an answer.
#[cfg(any(feature = "os", feature = "sim"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_reply_answer(
    template: *const abi::Channel,
    ticket: u64,
    value: *const u8,
) -> u8 {
    u8::from(replies::answer(template, ticket, value))
}

/// 1 if `ticket` is a reserved slot of this core's, which
/// `aether_rt_reply_wait` needs.
#[cfg(any(feature = "os", feature = "sim"))]
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_reply_owns(template: *const abi::Channel, ticket: u64) -> u8 {
    u8::from(replies::owns(template, ticket))
}

/// One try of `answers.wait(ticket).await`: 1 once the answer is in `out`.
///
/// # Safety
///
/// `template` is reply slots' record; `out` has room for an answer.
#[cfg(any(feature = "os", feature = "sim"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_reply_wait(
    template: *const abi::Channel,
    ticket: u64,
    out: *mut u8,
) -> u8 {
    u8::from(replies::wait(template, ticket, out))
}

/// `cores.id()`: this core's number, from 0.
#[cfg(any(feature = "os", feature = "sim"))]
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_core_id() -> u64 {
    #[cfg(feature = "os")]
    return u64::from(cores::core());
    #[cfg(not(feature = "os"))]
    0
}

/// `cores.count()`: how many cores the program runs on.
#[cfg(any(feature = "os", feature = "sim"))]
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_core_count() -> u64 {
    #[cfg(feature = "os")]
    return u64::from(cores::count());
    #[cfg(not(feature = "os"))]
    1
}

/// One try of `sleep(d).await`: 1 once the clock reads `until`; otherwise
/// 0, and `until` is when the polled task wakes.
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_wait_until(until: i64) -> u8 {
    if now() >= until {
        return 1;
    }
    let s = unsafe { state() };
    s.wait.until = Some(s.wait.until.map_or(until, |u| u.min(until)));
    0
}

/// `ch.rx.take()`, in the task the channel released.
///
/// # Safety
///
/// As [`aether_rt_try_recv`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_take(ch: *mut abi::Channel, out: *mut u8) {
    if !exclusive(|| unsafe { channel::pop(&mut *ch, out) }) {
        let s = unsafe { state() };
        s.stop = Some("internal error: `take()` on an empty channel");
    }
}

// ---- services -----------------------------------------------------------

/// `clock.now()`: nanoseconds since start.
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_clock_now() -> i64 {
    now()
}

/// Whether [`aether_rt_tick`] has anything to do: compiled code reads
/// this at each loop step and calls the tick only when it isn't 0, so a
/// loop that can't be late costs a load and a branch rather than a call
/// (which also kept LLVM from vectorising it). The simulator and the
/// RP2040 preempt at ticks, so it's always 1 there. On an operating system
/// it counts the activations running with a deadline; a web page has no
/// deadlines.
#[unsafe(no_mangle)]
pub static aether_rt_ticking: core::sync::atomic::AtomicU32 =
    core::sync::atomic::AtomicU32::new(if cfg!(any(feature = "sim", feature = "rp2040")) {
        1
    } else {
        0
    });

/// The start of each loop iteration: a point where the running task may be
/// preempted. Returns 1, having raised `TimingFault`, when the activation
/// has reached its deadline.
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_tick() -> u8 {
    // A `par` worker: its caller checks the deadline at its next tick.
    #[cfg(any(feature = "sim", feature = "os"))]
    if par::in_worker() {
        return 0;
    }
    #[cfg(feature = "sim")]
    {
        sched::preemption_point();
        u8::from(sched::overdue())
    }
    #[cfg(feature = "rp2040")]
    return rp2040::tick();
    #[cfg(feature = "os")]
    return u8::from(events::overdue());
    // A web page has no deadlines.
    #[cfg(not(any(feature = "sim", feature = "rp2040", feature = "os")))]
    0
}

/// `fault_log.count()`, saturating.
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_fault_count() -> u16 {
    u16::try_from(unsafe { state() }.faults).unwrap_or(u16::MAX)
}

/// The next CCSDS sequence count for an APID (14 bits, wrapping).
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_ccsds_sequence(apid: u16) -> u16 {
    exclusive(|| {
        let s = unsafe { state() };
        let c = &mut s.sequences[usize::from(apid & 0x7FF)];
        let now = *c;
        *c = (now + 1) & 0x3FFF;
        now
    })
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

#[cfg(not(any(feature = "rp2040", feature = "browser", feature = "os")))]
pub use board::{
    aether_rt_adc_read, aether_rt_peripheral, aether_rt_pin_into_output, aether_rt_pin_set,
    aether_rt_uart_read, aether_rt_uart_write,
};
pub use fmt::{
    aether_rt_log_begin, aether_rt_log_bool, aether_rt_log_char, aether_rt_log_duration, aether_rt_log_end,
    aether_rt_log_f32, aether_rt_log_f64, aether_rt_log_i64, aether_rt_log_quantity, aether_rt_log_text,
    aether_rt_log_u64,
};
#[cfg(feature = "sim")]
pub use sched::run;
