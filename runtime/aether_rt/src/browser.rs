//! The browser platform: programs for `@profile(wasm_browser)`, as
//! WebAssembly in a web page (feature `browser`, target
//! `wasm32-unknown-unknown`).
//!
//! A web page's main thread must never wait, so the runtime never loops
//! waiting for time to pass. The page drives it instead, through the
//! loader `aether build` writes beside the `.wasm` file (`<name>.js`):
//!
//! 1. it instantiates the module and calls the program's `main`, which
//!    calls [`aether_rt_main`]: that takes each task's peripherals (none,
//!    in a web page) and makes its state;
//! 2. it calls [`aether_step`], which runs every task released by now and
//!    returns how many milliseconds until the next release;
//! 3. it calls `aether_step` again after that long, with `setTimeout`, so
//!    the page stays free in between.
//!
//! Releases follow SPEC 7: a periodic task at multiples of its period, a
//! task released by a channel when the channel holds a message and its
//! `min_interval` has passed. Released tasks run one at a time to
//! completion, the earliest release first and then in declaration order:
//! there are no priorities or deadlines in a web page.
//!
//! Async tasks (SPEC D.4) are the executor's other half. Each is started
//! once, at start, and is then polled: a poll runs the body until it
//! returns, raises or suspends at an `.await` that can't finish yet. The
//! waiting operation has said what it waits for, in [`crate::Wait`]: a
//! time, or a message on a channel. The task is polled again when that
//! happens, in the same loop as the other releases, so a message a
//! periodic task sends wakes a waiting async task in the same step.
//!
//! The module imports its functions from the loader, in the import module
//! `aether`: `now()`, milliseconds since the page started as a `Float64`
//! (`performance.now()`); `write(ptr, len)`, a line of output (UTF-8 in
//! linear memory), which the loader passes to `console.log` or to the
//! page's own handler; and `sin(x)` and `cos(x)`, `Math.sin` and
//! `Math.cos`, imported only by programs that use them.

mod alloc;

use core::cell::UnsafeCell;
use core::fmt::Write as _;

use crate::abi::{self, Program, Task};
use crate::fmt::{Line, duration};
use crate::{Wait, state};

#[link(wasm_import_module = "aether")]
unsafe extern "C" {
    /// Milliseconds since the page started.
    #[link_name = "now"]
    fn js_now() -> f64;
    /// A line of output: `len` bytes of UTF-8 at `ptr`.
    #[link_name = "write"]
    fn js_write(ptr: *const u8, len: usize);
    /// `Math.sin` and `Math.cos`.
    #[link_name = "sin"]
    fn js_sin(x: f64) -> f64;
    #[link_name = "cos"]
    fn js_cos(x: f64) -> f64;
}

// `x.sin()` and `x.cos()` become calls to these. Taking them from the page
// instead of the Rust math library keeps its argument-reduction tables
// (about 3 KiB after gzip) out of the download. `sqrt` and `abs` are
// WebAssembly instructions and need nothing.

#[unsafe(no_mangle)]
pub extern "C" fn sin(x: f64) -> f64 {
    // SAFETY: the loader always provides `aether.sin`.
    unsafe { js_sin(x) }
}

#[unsafe(no_mangle)]
pub extern "C" fn cos(x: f64) -> f64 {
    // SAFETY: the loader always provides `aether.cos`.
    unsafe { js_cos(x) }
}

#[unsafe(no_mangle)]
pub extern "C" fn sinf(x: f32) -> f32 {
    // SAFETY: as for `sin`.
    unsafe { js_sin(f64::from(x)) as f32 }
}

#[unsafe(no_mangle)]
pub extern "C" fn cosf(x: f32) -> f32 {
    // SAFETY: as for `cos`.
    unsafe { js_cos(f64::from(x)) as f32 }
}

/// The most tasks a system may have in a web page.
const MAX_TASKS: usize = 32;

struct Sched {
    tasks: &'static [Task],
    /// The next release of each periodic task.
    next: [i64; MAX_TASKS],
    /// The last release of each task released by a channel.
    last: [Option<i64>; MAX_TASKS],
    /// Each async task: polled next as soon as possible (just started), or
    /// what it waits for, or finished.
    run: [Run; MAX_TASKS],
    /// Each async task: the signal from JavaScript that woke it (0 for
    /// none), and how many times it came before the task took them.
    fired: [(u32, u32); MAX_TASKS],
    /// The time `main` ran: time 0.
    start_ms: f64,
    /// How many times `aether_step` has run.
    steps: u64,
    /// A fault stopped the program.
    stopped: bool,
}

/// Where an async task is.
#[derive(Clone, Copy)]
enum Run {
    /// To be polled now.
    Ready,
    /// Restarted after a fault in step `n`: polled from the next step on,
    /// so that a task that faults at once doesn't keep the page from
    /// running.
    Restarted(u64),
    Waiting(Wait),
    /// Its body has returned, or it isn't async.
    Done,
}

struct Shared(UnsafeCell<Sched>);

// WebAssembly in the page runs on one thread.
unsafe impl Sync for Shared {}

static SCHED: Shared = Shared(UnsafeCell::new(Sched {
    tasks: &[],
    next: [0; MAX_TASKS],
    last: [None; MAX_TASKS],
    run: [Run::Done; MAX_TASKS],
    fired: [(0, 0); MAX_TASKS],
    start_ms: 0.0,
    steps: 0,
    stopped: false,
}));

#[allow(clippy::mut_from_ref)]
fn sched() -> &'static mut Sched {
    unsafe { &mut *SCHED.0.get() }
}

/// Nanoseconds since the program started.
pub fn now() -> i64 {
    ((unsafe { js_now() } - sched().start_ms) * 1e6) as i64
}

/// A line of output, to the loader.
pub fn emit(line: &str) {
    unsafe { js_write(line.as_ptr(), line.len()) };
}

/// Starts the program: each task's `owns` and `state`. Returns 0, or 1 if
/// a fault at start stopped it.
///
/// # Safety
///
/// `program` is the program's table, as the compiler emits it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_main(_argc: i32, _argv: *const *const u8, program: *const Program) -> i32 {
    let sc = sched();
    sc.start_ms = unsafe { js_now() };
    let s = unsafe { state() };
    s.program = program;
    let program = unsafe { &*program };
    if program.system_count == 0 {
        return 0;
    }
    let system = unsafe { &*program.systems };
    let count = (system.task_count as usize).min(MAX_TASKS);
    sc.tasks = unsafe { core::slice::from_raw_parts(system.tasks, count) };
    for (i, task) in sc.tasks.iter().enumerate() {
        enter(task);
        if unsafe { (task.setup)(task.owns) } || unsafe { (task.init)(task.state) } {
            report(task, "at start; stopping");
            sc.stopped = true;
            return 1;
        }
        if task.release == abi::RELEASE_ASYNC {
            start(sc, i);
        }
    }
    0
}

/// Starts an async task's body, to be polled next.
fn start(sc: &mut Sched, i: usize) {
    let task = &sc.tasks[i];
    unsafe { (task.body)(task.owns, task.state) };
    sc.run[i] = Run::Ready;
    sc.fired[i] = (0, 0);
}

/// Runs every task released by now, then returns the milliseconds until
/// the next release (at least 0), or -1 when nothing will run again: the
/// program stopped, or no task is periodic and no channel holds a message.
#[unsafe(no_mangle)]
pub extern "C" fn aether_step() -> f64 {
    sched().steps += 1;
    loop {
        let sc = sched();
        if sc.stopped {
            return -1.0;
        }
        let t = now();
        let Some(i) = released(sc, t) else { break };
        let task = &sc.tasks[i];
        if task.release == abi::RELEASE_ASYNC {
            if !poll(sc, i) {
                sched().stopped = true;
                return -1.0;
            }
            continue;
        }
        match task.release {
            abi::RELEASE_EVERY => {
                // The next multiple of the period after now: a release the
                // page was too busy to run is skipped, as in the simulator.
                let period = task.interval_ns.max(1);
                sc.next[i] = (t / period + 1) * period;
            }
            _ => sc.last[i] = Some(t),
        }
        if !activate(task) {
            sched().stopped = true;
            return -1.0;
        }
    }
    match next_release(sched(), now()) {
        Some(at) => ((at - now()).max(0) as f64) / 1e6,
        None => -1.0,
    }
}

/// The released task to run first: the earliest release, then the first
/// declared.
fn released(sc: &Sched, t: i64) -> Option<usize> {
    sc.tasks
        .iter()
        .enumerate()
        .filter_map(|(i, task)| {
            let at = match task.release {
                abi::RELEASE_EVERY => sc.next[i],
                abi::RELEASE_ASYNC => match sc.run[i] {
                    Run::Restarted(step) if step == sc.steps => return None,
                    run => wake(run, t)?,
                },
                _ => {
                    let waiting = !task.channel.is_null() && unsafe { (*task.channel).len } > 0;
                    if !waiting {
                        return None;
                    }
                    sc.last[i].map_or(0, |l| l + task.interval_ns)
                }
            };
            (at <= t).then_some((at, i))
        })
        .min()
        .map(|(_, i)| i)
}

/// When the next task is released.
fn next_release(sc: &Sched, t: i64) -> Option<i64> {
    sc.tasks
        .iter()
        .enumerate()
        .filter_map(|(i, task)| match task.release {
            abi::RELEASE_EVERY => Some(sc.next[i]),
            abi::RELEASE_ASYNC => wake(sc.run[i], t),
            _ if !task.channel.is_null() && unsafe { (*task.channel).len } > 0 => {
                Some(sc.last[i].map_or(t, |l| l + task.interval_ns))
            }
            _ => None,
        })
        .min()
}

/// When an async task is to be polled: now if it is ready or its channel
/// holds a message, at its time if it waits for one, never if it is done.
fn wake(run: Run, t: i64) -> Option<i64> {
    match run {
        Run::Ready | Run::Restarted(_) => Some(t),
        Run::Done => None,
        Run::Waiting(w) => {
            if !w.channel.is_null() && unsafe { (*w.channel).len } > 0 {
                return Some(t);
            }
            w.until
        }
    }
}

/// Polls async task `i` once. False when the program must stop.
fn poll(sc: &mut Sched, i: usize) -> bool {
    let task = &sc.tasks[i];
    let Some(poll) = task.poll else {
        sc.run[i] = Run::Done;
        return true;
    };
    enter(task);
    let s = unsafe { state() };
    s.wait = Wait::NONE;
    match unsafe { poll() } {
        abi::POLL_READY => {
            sc.run[i] = Run::Done;
            true
        }
        abi::POLL_PENDING => {
            let w = unsafe { state() }.wait;
            if w.until.is_none() && w.channel.is_null() && w.signal == 0 {
                emit("internal error: an async task suspended without waiting for anything");
                return false;
            }
            sc.run[i] = Run::Waiting(w);
            true
        }
        _ => {
            // As for any task, then the body starts again unless the
            // program stops.
            let keep_going = after_fault(task);
            if keep_going {
                start(sc, i);
                sc.run[i] = Run::Restarted(sc.steps);
            }
            keep_going
        }
    }
}

fn enter(task: &Task) {
    let s = unsafe { state() };
    s.task = task;
    s.raised = None;
}

/// One activation, and what follows a fault. False when the program must
/// stop.
fn activate(task: &Task) -> bool {
    enter(task);
    if !unsafe { (task.body)(task.owns, task.state) } {
        return true;
    }
    after_fault(task)
}

/// What follows a fault in `task`: `on fault restart` makes its state
/// again, `ignore` goes on. False when the program must stop.
fn after_fault(task: &Task) -> bool {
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

// ---- signals from JavaScript (SPEC D.6) --------------------------------------

/// One try of `js_event(key).await`: 1 if JavaScript signalled `key` since
/// the polled task began waiting for it, taking one signal; otherwise 0,
/// and the task waits.
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_wait_signal(key: u32) -> u8 {
    let sc = sched();
    let s = unsafe { state() };
    let Some(i) = sc.tasks.iter().position(|t| core::ptr::eq(t, s.task)) else {
        return 0;
    };
    match sc.fired[i] {
        (k, n) if k == key && key != 0 && n > 0 => {
            sc.fired[i] = (k, n - 1);
            1
        }
        (k, _) => {
            // Signals for something it no longer waits for are missed.
            if k != key {
                sc.fired[i] = (0, 0);
            }
            s.wait.signal = key;
            0
        }
    }
}

/// JavaScript signals `key`: each task waiting for it is polled at the next
/// step. A task already woken by `key` counts it, so signals that come
/// together aren't lost. Called by the loader between steps, never while a
/// task runs.
#[unsafe(no_mangle)]
pub extern "C" fn aether_js_signal(key: u32) {
    if key == 0 {
        return;
    }
    let sc = sched();
    for i in 0..sc.tasks.len() {
        match sc.run[i] {
            Run::Waiting(w) if w.signal == key => {
                sc.fired[i] = (key, 1);
                sc.run[i] = Run::Ready;
            }
            Run::Ready | Run::Restarted(_) if sc.fired[i].0 == key => sc.fired[i].1 += 1,
            _ => {}
        }
    }
}

// ---- calls from JavaScript (SPEC D.5) ----------------------------------------

/// Where the loader copies strings and arrays given to `@export(js)`
/// functions. A call's arguments are freed when it returns.
const SCRATCH: usize = 64 * 1024;

/// How deep calls from JavaScript can nest: an export that calls JavaScript
/// that calls an export, and so on.
const DEPTH: usize = 16;

struct Scratch {
    bytes: [u8; SCRATCH],
    used: usize,
    /// For each call in progress: the scratch area's use and the running
    /// task when it began.
    saved: [(usize, *const Task); DEPTH],
    depth: usize,
    /// The fault the last call raised, as text; empty if it didn't.
    fault: Line,
}

struct ScratchCell(UnsafeCell<Scratch>);

// The page has one thread.
unsafe impl Sync for ScratchCell {}

static JS: ScratchCell = ScratchCell(UnsafeCell::new(Scratch {
    bytes: [0; SCRATCH],
    used: 0,
    saved: [(0, core::ptr::null()); DEPTH],
    depth: 0,
    fault: Line::new(),
}));

#[allow(clippy::mut_from_ref)]
fn js() -> &'static mut Scratch {
    unsafe { &mut *JS.0.get() }
}

/// Begins a call from JavaScript: returns its depth, for
/// [`aether_js_leave`], or -1 if calls nest too deep. Log lines in the
/// call come from `js`.
#[unsafe(no_mangle)]
pub extern "C" fn aether_js_enter() -> i32 {
    let j = js();
    if j.depth == DEPTH {
        return -1;
    }
    let s = unsafe { state() };
    j.saved[j.depth] = (j.used, s.task);
    j.depth += 1;
    j.fault.clear();
    s.task = core::ptr::null();
    s.raised = None;
    (j.depth - 1) as i32
}

/// Ends the call that [`aether_js_enter`] began at `depth`, and any inside
/// it that JavaScript abandoned: frees their arguments and goes back to
/// the task that was running.
#[unsafe(no_mangle)]
pub extern "C" fn aether_js_leave(depth: i32) {
    let j = js();
    let Ok(d) = usize::try_from(depth) else { return };
    if d >= j.depth {
        return;
    }
    let (used, task) = j.saved[d];
    j.used = used;
    j.depth = d;
    unsafe { state() }.task = task;
}

/// `bytes` bytes of the scratch area, aligned to `align` (a power of two);
/// null if they don't fit.
#[unsafe(no_mangle)]
pub extern "C" fn aether_js_alloc(bytes: u32, align: u32) -> *mut u8 {
    let j = js();
    let base = j.bytes.as_mut_ptr() as usize;
    let align = (align.max(1)) as usize;
    let start = (base + j.used).next_multiple_of(align) - base;
    let Some(end) = start.checked_add(bytes as usize).filter(|&e| e <= SCRATCH) else {
        return core::ptr::null_mut();
    };
    j.used = end;
    unsafe { j.bytes.as_mut_ptr().add(start) }
}

/// Called by an export's entry after the function returns: `raised` is 1
/// if it raised, and the fault's name is kept for the loader to throw.
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_js_raised(raised: u8) {
    let j = js();
    j.fault.clear();
    if raised != 0 {
        let s = unsafe { state() };
        crate::fault_name(&mut j.fault, s.raised);
        s.raised = None;
    }
}

/// The length of the last call's fault text; 0 if it didn't raise.
#[unsafe(no_mangle)]
pub extern "C" fn aether_js_fault() -> u32 {
    js().fault.as_str().len() as u32
}

/// The last call's fault text.
#[unsafe(no_mangle)]
pub extern "C" fn aether_js_fault_text() -> *const u8 {
    js().fault.as_str().as_ptr()
}

/// Records the raised fault and emits `[time] fault task: Name, what`.
fn report(task: &Task, what: &str) {
    let t = now();
    let s = unsafe { state() };
    s.faults = s.faults.saturating_add(1);
    let mut line = Line::new();
    let _ = line.write_str("[");
    duration(&mut line, t);
    let _ = write!(line, "] fault {}: ", task.name.as_str());
    crate::fault_name(&mut line, s.raised);
    let _ = write!(line, ", {what}");
    emit(line.as_str());
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    emit("internal error: the Aether runtime panicked");
    core::arch::wasm32::unreachable()
}
