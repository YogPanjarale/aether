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
//! The module imports two functions from the loader, in the import module
//! `aether`: `now()`, milliseconds since the page started as a `Float64`
//! (`performance.now()`), and `write(ptr, len)`, a line of output (UTF-8 in
//! linear memory), which the loader passes to `console.log` or to the
//! page's own handler.

use core::cell::UnsafeCell;
use core::fmt::Write as _;

use crate::abi::{self, Program, Task};
use crate::fmt::{Line, duration};
use crate::state;

#[link(wasm_import_module = "aether")]
unsafe extern "C" {
    /// Milliseconds since the page started.
    #[link_name = "now"]
    fn js_now() -> f64;
    /// A line of output: `len` bytes of UTF-8 at `ptr`.
    #[link_name = "write"]
    fn js_write(ptr: *const u8, len: usize);
}

/// The most tasks a system may have in a web page.
const MAX_TASKS: usize = 32;

struct Sched {
    tasks: &'static [Task],
    /// The next release of each periodic task.
    next: [i64; MAX_TASKS],
    /// The last release of each task released by a channel.
    last: [Option<i64>; MAX_TASKS],
    /// The time `main` ran: time 0.
    start_ms: f64,
    /// A fault stopped the program.
    stopped: bool,
}

struct Shared(UnsafeCell<Sched>);

// WebAssembly in the page runs on one thread.
unsafe impl Sync for Shared {}

static SCHED: Shared = Shared(UnsafeCell::new(Sched {
    tasks: &[],
    next: [0; MAX_TASKS],
    last: [None; MAX_TASKS],
    start_ms: 0.0,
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
    for task in sc.tasks {
        enter(task);
        if unsafe { (task.setup)(task.owns) } || unsafe { (task.init)(task.state) } {
            report(task, "at start; stopping");
            sc.stopped = true;
            return 1;
        }
    }
    0
}

/// Runs every task released by now, then returns the milliseconds until
/// the next release (at least 0), or -1 when nothing will run again: the
/// program stopped, or no task is periodic and no channel holds a message.
#[unsafe(no_mangle)]
pub extern "C" fn aether_step() -> f64 {
    loop {
        let sc = sched();
        if sc.stopped {
            return -1.0;
        }
        let t = now();
        let Some(i) = released(sc, t) else { break };
        let task = &sc.tasks[i];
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
            _ if !task.channel.is_null() && unsafe { (*task.channel).len } > 0 => {
                Some(sc.last[i].map_or(t, |l| l + task.interval_ns))
            }
            _ => None,
        })
        .min()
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
