//! The scheduler on the board: fixed priorities, preemptive, one stack.
//!
//! Releases follow SPEC 7 as in the simulator: a periodic task at multiples
//! of its period, a task released by a channel when the channel holds a
//! message and its `min_interval` has passed. Of the released tasks, the
//! one of highest rank runs.
//!
//! # Preemption
//!
//! A released task of higher rank than the running activation preempts it
//! straight away, not at its next loop iteration as in the simulator. The
//! timer's alarm 0 is set for the next release; its interrupt, and any
//! `send`, pend PendSV. PendSV has the lowest exception priority, so it
//! runs only when the processor is about to return to a task (thread
//! mode), never in the middle of the USB or timer interrupt. If a task of
//! higher rank is released, PendSV pushes a second exception frame that
//! returns into [`preempt`] instead of the interrupted code. That runs the
//! released activations, nested on the same stack, then executes `svc`,
//! whose handler drops its own frame and returns through the interrupted
//! one: the preempted activation carries on exactly where it was.
//!
//! Activations run to completion and a task never waits for one of lower
//! rank, so nesting them on one stack is enough (the scheme RTIC and the
//! stack resource policy use): the stack holds at most one activation per
//! rank, the deepest chain of which `report memory` adds up. There is no
//! guard below the stack yet: an overflow runs into `.bss`.
//!
//! Runtime operations on shared state (channels, pools, log lines, CCSDS
//! sequence counts) hold off preemption while they run ([`lock`]); a
//! preemption due meanwhile happens when they finish.
//!
//! # Measured times
//!
//! Each activation's time on the processor is measured, less the time of
//! the activations that preempted it (but not of interrupt handlers, such
//! as USB's). Every 10 s the idle loop sends each task's longest so far as
//! a line `timing <system> <task> <activations> <longest ns>`, as the
//! simulator's `--timing` prints it; `aether monitor` saves them for
//! `aether report schedule`.
//!
//! # Deadlines
//!
//! As in the simulator, an activation still running at its deadline (its
//! release plus the task's deadline) raises `TimingFault` at its next loop
//! iteration ([`overdue`]), or when it ends if it has no loop iteration
//! left; then its `on fault` applies.

use core::arch::global_asm;
use core::cell::UnsafeCell;
use core::fmt::Write as _;
use core::sync::atomic::{AtomicU32, Ordering};

use crate::abi::{self, Program, Task};
use crate::fmt::{Line, duration};
use crate::{FAULT_TIMING, emit, now, state};

/// The most tasks a system may have on the board.
const MAX_TASKS: usize = 32;

struct Sched {
    tasks: &'static [Task],
    /// The next release of each periodic task.
    next: [i64; MAX_TASKS],
    /// The last release of each task released by a channel.
    last: [Option<i64>; MAX_TASKS],
    /// When the task's current (or last) activation was released.
    released_at: [i64; MAX_TASKS],
    /// Whether the task has an activation running or preempted.
    active: [bool; MAX_TASKS],
    /// The innermost running activation.
    running: Option<usize>,
    /// Time taken by activations that preempted the task's current one.
    stolen: [i64; MAX_TASKS],
    /// Activations finished, and the longest time one took.
    activations: [u64; MAX_TASKS],
    longest: [i64; MAX_TASKS],
}

struct Shared(UnsafeCell<Sched>);

// Changed only with interrupts masked ([`critical`]).
unsafe impl Sync for Shared {}

static SCHED: Shared = Shared(UnsafeCell::new(Sched {
    tasks: &[],
    next: [0; MAX_TASKS],
    last: [None; MAX_TASKS],
    released_at: [0; MAX_TASKS],
    active: [false; MAX_TASKS],
    running: None,
    stolen: [0; MAX_TASKS],
    activations: [0; MAX_TASKS],
    longest: [0; MAX_TASKS],
}));

/// How often the measured times are sent.
const TIMING_EVERY: i64 = 10_000_000_000;

/// Runs `f` with interrupts masked, on the scheduler's state.
fn critical<R>(f: impl FnOnce(&mut Sched) -> R) -> R {
    cortex_m::interrupt::free(|_| f(unsafe { &mut *SCHED.0.get() }))
}

/// Runtime operations under way that preemption must wait for, and
/// whether one was due meanwhile. The Cortex-M0+ has no atomic
/// read-modify-write, so they change with interrupts masked.
static LOCKS: AtomicU32 = AtomicU32::new(0);
static DEFERRED: AtomicU32 = AtomicU32::new(0);

/// Holds off preemption until the matching [`unlock`].
pub fn lock() {
    cortex_m::interrupt::free(|_| LOCKS.store(LOCKS.load(Ordering::Relaxed) + 1, Ordering::Relaxed));
}

pub fn unlock() {
    let due = cortex_m::interrupt::free(|_| {
        let n = LOCKS.load(Ordering::Relaxed).saturating_sub(1);
        LOCKS.store(n, Ordering::Relaxed);
        let due = n == 0 && DEFERRED.load(Ordering::Relaxed) != 0;
        if due {
            DEFERRED.store(0, Ordering::Relaxed);
        }
        due
    });
    if due {
        pend();
    }
}

// ---- registers ----------------------------------------------------------

const ICSR: usize = 0xE000_ED04;
const PENDSVSET: u32 = 1 << 28;
/// System handler priorities 14 and 15 (PendSV, SysTick).
const SHPR3: usize = 0xE000_ED20;

const TIMER: usize = 0x4005_4000;
const ALARM0: usize = TIMER + 0x10;
const INTR: usize = TIMER + 0x34;
const INTE: usize = TIMER + 0x38;

fn read(addr: usize) -> u32 {
    unsafe { core::ptr::read_volatile(addr as *const u32) }
}

fn write(addr: usize, value: u32) {
    unsafe { core::ptr::write_volatile(addr as *mut u32, value) }
}

/// Asks for PendSV, which preempts if a task of higher rank is released.
pub fn pend() {
    write(ICSR, PENDSVSET);
}

// ---- releases -----------------------------------------------------------

/// The released task of highest rank, among those without an activation
/// under way and of rank above `above`.
fn released(sc: &Sched, t: i64, above: Option<u32>) -> Option<usize> {
    sc.tasks
        .iter()
        .enumerate()
        .filter(|&(i, task)| {
            !sc.active[i]
                && above.is_none_or(|r| task.rank > r)
                && match task.release {
                    abi::RELEASE_EVERY => sc.next[i] <= t,
                    _ => {
                        let waiting = !task.channel.is_null() && unsafe { (*task.channel).len } > 0;
                        waiting && sc.last[i].is_none_or(|l| t - l >= task.interval_ns)
                    }
                }
        })
        .max_by_key(|(_, task)| task.rank)
        .map(|(i, _)| i)
}

/// The rank of the innermost running activation.
fn running_rank(sc: &Sched) -> Option<u32> {
    sc.running.map(|r| sc.tasks[r].rank)
}

/// Sets alarm 0 for the next release (or pends PendSV, if it's due).
fn arm(sc: &Sched) {
    let t = now();
    let mut soonest: Option<i64> = None;
    for (i, task) in sc.tasks.iter().enumerate() {
        if sc.active[i] {
            continue;
        }
        let at = match task.release {
            abi::RELEASE_EVERY => sc.next[i],
            _ if !task.channel.is_null() && unsafe { (*task.channel).len } > 0 => {
                sc.last[i].map_or(t, |l| l + task.interval_ns)
            }
            _ => continue,
        };
        soonest = Some(soonest.map_or(at, |s| s.min(at)));
    }
    let Some(at) = soonest else { return };
    if at <= t {
        pend();
        return;
    }
    // The alarm compares the low 32 bits of the microsecond count. Round
    // up, so the release has come when it fires.
    let us = super::start_us() + (at as u64).div_ceil(1000);
    write(ALARM0, us as u32);
    // It may have been due before the write armed it.
    if now() >= at {
        pend();
    }
}

/// The timer's alarm 0.
unsafe extern "C" fn alarm() {
    write(INTR, 1);
    pend();
}

// ---- running ------------------------------------------------------------

/// Runs the program's first system until the board loses power.
pub fn run(program: &Program) -> ! {
    let s = unsafe { state() };
    s.program = program;
    if program.system_count == 0 {
        super::halt();
    }
    let system = unsafe { &*program.systems };
    let count = (system.task_count as usize).min(MAX_TASKS);
    let tasks: &'static [Task] = unsafe { core::slice::from_raw_parts(system.tasks, count) };
    for task in tasks {
        enter(task);
        if unsafe { (task.setup)(task.owns) } || unsafe { (task.init)(task.state) } {
            report(task, "at start; stopping");
            super::halt();
        }
    }
    critical(|sc| sc.tasks = tasks);
    // PendSV lowest, so it waits for every other handler; alarm 0 on.
    write(SHPR3, (read(SHPR3) & !0x00FF_0000) | 0x00C0_0000);
    write(INTE, 1);
    unsafe { cortex_m::peripheral::NVIC::unmask(rp2040_hal::pac::Interrupt::TIMER_IRQ_0) };
    let mut timing_at = TIMING_EVERY;
    loop {
        dispatch(None);
        if now() >= timing_at {
            timing_at += TIMING_EVERY;
            send_timing(system.name.as_str());
        }
        critical(|sc| arm(sc));
        cortex_m::asm::wfi();
    }
}

/// Sends `timing <system> <task> <activations> <longest ns>` for each task.
fn send_timing(system: &str) {
    let count = critical(|sc| sc.tasks.len());
    for i in 0..count {
        let (task, n, longest) = critical(|sc| (&sc.tasks[i], sc.activations[i], sc.longest[i]));
        let mut line = Line::new();
        let _ = write!(line, "timing {system} {} {n} {longest}", task.name.as_str());
        emit(line.as_str());
    }
}

/// Runs released activations of rank above `above`, highest first, until
/// none is left.
fn dispatch(above: Option<u32>) {
    loop {
        let picked = critical(|sc| {
            let t = now();
            let i = released(sc, t, above)?;
            let task = &sc.tasks[i];
            match task.release {
                abi::RELEASE_EVERY => {
                    // Released at the last multiple of the period; next at
                    // the one after now. A release that came while the task
                    // was waiting or running is skipped, as in the
                    // simulator.
                    let period = task.interval_ns.max(1);
                    sc.released_at[i] = t / period * period;
                    sc.next[i] = (t / period + 1) * period;
                }
                _ => {
                    sc.released_at[i] = t;
                    sc.last[i] = Some(t);
                }
            }
            sc.active[i] = true;
            let outer = sc.running.replace(i);
            let tasks: &'static [Task] = sc.tasks;
            Some((i, outer, &tasks[i]))
        });
        let Some((i, outer, task)) = picked else { return };
        // The preempted activation's task and fault, put back after.
        let s = unsafe { state() };
        let saved = (s.task, s.raised);
        let start = now();
        let ok = activate(task);
        let elapsed = now() - start;
        let s = unsafe { state() };
        (s.task, s.raised) = saved;
        critical(|sc| {
            let own = elapsed - core::mem::take(&mut sc.stolen[i]);
            sc.activations[i] += 1;
            sc.longest[i] = sc.longest[i].max(own);
            if let Some(o) = outer {
                sc.stolen[o] += elapsed;
            }
            sc.active[i] = false;
            sc.running = outer;
            arm(sc);
        });
        if !ok {
            super::halt();
        }
    }
}

/// PendSV, before it returns: true to preempt the interrupted activation
/// (or the idle loop) through [`preempt`].
#[unsafe(no_mangle)]
extern "C" fn aether_pendsv_preempt() -> u32 {
    if LOCKS.load(Ordering::Relaxed) > 0 {
        DEFERRED.store(1, Ordering::Relaxed);
        return 0;
    }
    critical(|sc| u32::from(released(sc, now(), running_rank(sc)).is_some()))
}

/// Where a preemption starts, in thread mode: runs the released
/// activations of rank above the preempted one.
#[unsafe(no_mangle)]
extern "C" fn aether_preempted() {
    let above = critical(|sc| running_rank(sc));
    dispatch(above);
}

unsafe extern "C" {
    pub fn aether_pendsv();
    pub fn aether_svc();
}

// PendSV: asks `aether_pendsv_preempt`; to preempt, pushes a frame that
// returns to `aether_preempt_entry` in thread mode, below the interrupted
// code's frame. `aether_preempt_entry` runs `aether_preempted`, then `svc`,
// whose handler discards its own frame so that returning from it pops the
// interrupted code's.
//
// The frame: r0-r3, r12, lr, pc, xPSR. Only pc (the entry, Thumb) and
// xPSR (the Thumb bit, no alignment padding) matter. The interrupted
// frame starts 8-byte aligned, so neither new frame needs padding.
global_asm!(
    ".section .text.aether_pendsv, \"ax\"",
    ".global aether_pendsv",
    ".type aether_pendsv, %function",
    ".thumb_func",
    "aether_pendsv:",
    "    push {{r4, lr}}",
    "    bl aether_pendsv_preempt",
    "    pop {{r2, r3}}",
    "    cmp r0, #0",
    "    beq 1f",
    "    sub sp, #32",
    "    ldr r0, =aether_preempt_entry",
    // A stacked return address has bit 0 clear; the symbol's is set.
    "    movs r1, #1",
    "    bics r0, r1",
    "    str r0, [sp, #24]",
    "    ldr r0, =0x01000000",
    "    str r0, [sp, #28]",
    "1:  bx r3",
    ".ltorg",
    "",
    ".section .text.aether_preempt_entry, \"ax\"",
    ".global aether_preempt_entry",
    ".type aether_preempt_entry, %function",
    ".thumb_func",
    "aether_preempt_entry:",
    "    bl aether_preempted",
    "    svc #0",
    "    b .",
    "",
    ".section .text.aether_svc, \"ax\"",
    ".global aether_svc",
    ".type aether_svc, %function",
    ".thumb_func",
    "aether_svc:",
    "    add sp, #32",
    "    bx lr",
);

/// The timer's alarm 0 handler, for the vector table.
pub const ALARM: unsafe extern "C" fn() = alarm;

// ---- activations --------------------------------------------------------

fn enter(task: &Task) {
    let s = unsafe { state() };
    s.task = task;
    s.raised = None;
}

/// When the running activation's deadline is, if it has one.
fn deadline() -> Option<i64> {
    critical(|sc| {
        let i = sc.running?;
        // 0: no deadline (a task released by a channel without
        // `min_interval`).
        let d = sc.tasks[i].deadline_ns;
        (d > 0).then(|| sc.released_at[i] + d)
    })
}

/// At a loop iteration: whether the running activation has reached its
/// deadline. If so, `TimingFault` is raised.
pub fn overdue() -> bool {
    let late = deadline().is_some_and(|d| now() >= d);
    if late {
        unsafe { state() }.raised = Some((FAULT_TIMING, 0));
    }
    late
}

/// One activation, and what follows a fault. False when the program must
/// stop.
fn activate(task: &Task) -> bool {
    enter(task);
    let mut raised = unsafe { (task.body)(task.owns, task.state) };
    // Finished, but after its deadline: it was still running then.
    if !raised && deadline().is_some_and(|d| now() > d) {
        unsafe { state() }.raised = Some((FAULT_TIMING, 0));
        raised = true;
    }
    if !raised {
        return true;
    }
    match task.on_fault {
        abi::ON_FAULT_RESTART => {
            report(task, "restarting");
            if let Some(drop) = task.drop_state {
                unsafe { drop(task.state) };
            }
            if unsafe { (task.init)(task.state) } {
                report(task, "while restarting; stopping");
                return false;
            }
            true
        }
        abi::ON_FAULT_IGNORE => {
            report(task, "ignored");
            true
        }
        _ => {
            report(task, "no handler; stopping");
            false
        }
    }
}

/// Records the raised fault and emits `[time] fault task: Name, what`.
fn report(task: &Task, what: &str) {
    let t = now();
    lock();
    let s = unsafe { state() };
    s.faults = s.faults.saturating_add(1);
    if matches!(s.raised, Some((FAULT_TIMING, _))) {
        s.deadline_misses = s.deadline_misses.saturating_add(1);
    }
    let mut line = Line::new();
    let _ = line.write_str("[");
    duration(&mut line, t);
    let _ = write!(line, "] fault {}: ", task.name.as_str());
    crate::fault_name(&mut line, s.raised);
    let _ = write!(line, ", {what}");
    emit(line.as_str());
    unlock();
}
