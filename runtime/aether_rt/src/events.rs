//! The event loop shared by the platforms that run on a real clock without
//! preemption: web pages (`browser`) and operating systems (`os`).
//!
//! The platform calls [`start`] once, then [`step`] again and again,
//! waiting in between for as long as `step` says. A step runs every task
//! released by then, one at a time to completion, and polls async tasks
//! that can go on.
//!
//! Releases follow SPEC 7: a periodic task at multiples of its period, a
//! task released by a channel when the channel holds a message and its
//! `min_interval` has passed. A release the platform was too busy to run
//! is skipped, as in the simulator.
//!
//! Which released task runs first:
//! - in a web page, the earliest release, then declaration order: there
//!   are no priorities or deadlines in a page;
//! - on an operating system, the highest priority (`rank`), then the
//!   earliest release, then declaration order. Nothing preempts a running
//!   activation, and an activation still running at its deadline raises
//!   `TimingFault`, at its next loop iteration ([`overdue`]) or when it
//!   ends.
//!
//! Async tasks (SPEC D.4) are started once, at start, and are then polled:
//! a poll runs the body until it returns, raises or suspends at an
//! `.await` that can't finish yet. The waiting operation has said what it
//! waits for, in [`crate::Wait`]: a time, a message on a channel or (in a
//! page) a signal from JavaScript, or (on Linux) from `epoll` that a socket
//! is ready. The task is polled again when that
//! happens, in the same loop as the other releases.

use core::cell::UnsafeCell;
use core::fmt::Write as _;

use crate::abi::{self, Program, Task};
use crate::fmt::{Line, duration};
use crate::{Wait, emit, state};

/// The most tasks a system may have.
const MAX_TASKS: usize = 32;

pub(crate) struct Sched {
    pub tasks: &'static [Task],
    /// The next release of each periodic task.
    next: [i64; MAX_TASKS],
    /// The last release of each task released by a channel.
    last: [Option<i64>; MAX_TASKS],
    /// Each async task: polled next as soon as possible (just started), or
    /// what it waits for, or finished.
    pub run: [Run; MAX_TASKS],
    /// Each async task: the signal that woke it (0 for none), and how many
    /// times it came before the task took them.
    pub fired: [(u32, u32); MAX_TASKS],
    /// The platform's clock when the program started: time 0.
    start_ns: i64,
    /// How many times [`step`] has run.
    steps: u64,
    /// The running activation's deadline, if it has one.
    #[cfg_attr(not(feature = "os"), allow(dead_code))]
    deadline: Option<i64>,
    /// A fault stopped the program.
    pub stopped: bool,
}

/// Where an async task is.
#[derive(Clone, Copy)]
pub(crate) enum Run {
    /// To be polled now.
    Ready,
    /// Restarted after a fault in step `n`: polled from the next step on,
    /// so that a task that faults at once doesn't keep the loop busy.
    Restarted(u64),
    Waiting(Wait),
    /// Its body has returned, or it isn't async.
    Done,
}

struct Shared(UnsafeCell<Sched>);

// One thread runs the loop and every task.
unsafe impl Sync for Shared {}

static SCHED: Shared = Shared(UnsafeCell::new(Sched {
    tasks: &[],
    next: [0; MAX_TASKS],
    last: [None; MAX_TASKS],
    run: [Run::Done; MAX_TASKS],
    fired: [(0, 0); MAX_TASKS],
    start_ns: 0,
    steps: 0,
    deadline: None,
    stopped: false,
}));

/// The loop's state.
///
/// Compiled code calls back into the runtime (`overdue`, `wait_signal`,
/// channels), and those take this again. So no reference from it is held
/// across a call into compiled code: a task's body, `poll`, `setup` or
/// `init`. Take it again after the call instead. `tasks` is `'static`, so a
/// task can be held across the call.
#[allow(clippy::mut_from_ref)]
pub(crate) fn sched() -> &'static mut Sched {
    unsafe { &mut *SCHED.0.get() }
}

/// The platform's clock, in nanoseconds from any fixed point.
fn clock() -> i64 {
    #[cfg(feature = "browser")]
    return crate::browser::clock_ns();
    #[cfg(feature = "os")]
    return crate::os::clock_ns();
}

/// Nanoseconds since the program started.
pub fn now() -> i64 {
    clock() - sched().start_ns
}

/// Starts the program: each task's `owns` and `state`, then each async
/// task's body. False if a fault at start stopped it.
///
/// # Safety
///
/// `program` is the program's table, as the compiler emits it.
pub unsafe fn start(program: *const Program) -> bool {
    sched().start_ns = clock();
    let s = unsafe { state() };
    s.program = program;
    let program = unsafe { &*program };
    if program.system_count == 0 {
        return true;
    }
    let system = unsafe { &*program.systems };
    let count = (system.task_count as usize).min(MAX_TASKS);
    let tasks: &'static [Task] = unsafe { core::slice::from_raw_parts(system.tasks, count) };
    sched().tasks = tasks;
    for (i, task) in tasks.iter().enumerate() {
        enter(task);
        if unsafe { (task.setup)(task.owns) } || unsafe { (task.init)(task.state) } {
            report(task, "at start; stopping");
            sched().stopped = true;
            return false;
        }
        if task.release == abi::RELEASE_ASYNC {
            start_async(i);
        }
    }
    true
}

/// Starts an async task's body, to be polled next.
fn start_async(i: usize) {
    let task: &'static Task = &sched().tasks[i];
    unsafe { (task.body)(task.owns, task.state) };
    let sc = sched();
    sc.run[i] = Run::Ready;
    sc.fired[i] = (0, 0);
}

/// What a step leaves to do.
pub enum Next {
    /// Step again after this many nanoseconds (at least 0).
    In(i64),
    /// Nothing will run again: no task is periodic, no channel holds a
    /// message and no async task waits for a time.
    Idle,
    /// A fault stopped the program.
    Stopped,
}

/// Runs every task released by now.
pub fn step() -> Next {
    sched().steps += 1;
    loop {
        let sc = sched();
        if sc.stopped {
            return Next::Stopped;
        }
        let t = now();
        let Some(i) = released(sc, t) else {
            // Then the tasks `TaskGroup.spawn` started, when they can go on.
            #[cfg(feature = "os")]
            match crate::spawn::run(t) {
                crate::spawn::Ran::Some => continue,
                crate::spawn::Ran::None => {}
                crate::spawn::Ran::Stop => {
                    sched().stopped = true;
                    return Next::Stopped;
                }
            }
            break;
        };
        let task: &'static Task = &sc.tasks[i];
        if task.release == abi::RELEASE_ASYNC {
            if !poll(i) {
                sched().stopped = true;
                return Next::Stopped;
            }
            continue;
        }
        #[cfg_attr(not(feature = "os"), allow(unused_variables))]
        let at = match task.release {
            abi::RELEASE_EVERY => {
                // The next multiple of the period after now.
                let period = task.interval_ns.max(1);
                let at = sc.next[i];
                sc.next[i] = (t / period + 1) * period;
                at
            }
            _ => {
                sc.last[i] = Some(t);
                t
            }
        };
        // Only an operating system has deadlines; a page's tasks run when
        // the page gets to them.
        #[cfg(feature = "os")]
        let ticking = {
            sc.deadline = (task.deadline_ns > 0).then(|| at + task.deadline_ns);
            if sc.deadline.is_some() {
                crate::aether_rt_ticking.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            }
            sc.deadline.is_some()
        };
        let ok = activate(task);
        #[cfg(feature = "os")]
        {
            sched().deadline = None;
            if ticking {
                crate::aether_rt_ticking.fetch_sub(1, core::sync::atomic::Ordering::Relaxed);
            }
        }
        if !ok {
            sched().stopped = true;
            return Next::Stopped;
        }
    }
    match next_release(sched(), now()) {
        Some(at) => Next::In((at - now()).max(0)),
        None => Next::Idle,
    }
}

/// The released task to run first.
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
            // A page has no priorities: the earliest release goes first.
            #[cfg(feature = "os")]
            let first = core::cmp::Reverse(task.rank);
            #[cfg(not(feature = "os"))]
            let first = ();
            (at <= t).then_some((first, at, i))
        })
        .min()
        .map(|(_, _, i)| i)
}

/// When the next task is released.
fn next_release(sc: &Sched, t: i64) -> Option<i64> {
    let declared = sc
        .tasks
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
        .min();
    // And the tasks `TaskGroup.spawn` started.
    #[cfg(feature = "os")]
    let declared = match (declared, crate::spawn::next_wake(t)) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    };
    declared
}

/// Whether a task waits for a message: on several cores, another core may
/// still send one, so the loop goes on waiting (SPEC E.21).
#[cfg(feature = "os")]
pub(crate) fn waits_on_channel() -> bool {
    let sc = sched();
    sc.run[..sc.tasks.len()]
        .iter()
        .any(|r| matches!(r, Run::Waiting(w) if !w.channel.is_null()))
        || crate::spawn::waits_on_channel()
}

/// When an async task is to be polled: now if it is ready or its channel
/// holds a message, at its time if it waits for one, never if it is done.
pub(crate) fn wake(run: Run, t: i64) -> Option<i64> {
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
fn poll(i: usize) -> bool {
    let task: &'static Task = &sched().tasks[i];
    let Some(poll) = task.poll else {
        sched().run[i] = Run::Done;
        return true;
    };
    enter(task);
    let s = unsafe { state() };
    s.wait = Wait::NONE;
    let result = unsafe { poll() };
    let sc = sched();
    match result {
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
                start_async(i);
                let sc = sched();
                sc.run[i] = Run::Restarted(sc.steps);
            }
            keep_going
        }
    }
}

pub(crate) fn enter(task: &Task) {
    let s = unsafe { state() };
    s.task = task;
    s.raised = None;
}

/// One activation, and what follows a fault. False when the program must
/// stop.
fn activate(task: &Task) -> bool {
    enter(task);
    let raised = unsafe { (task.body)(task.owns, task.state) };
    // On an operating system, an activation that ends after its deadline
    // without reaching a loop iteration raises `TimingFault` as it ends.
    #[cfg(feature = "os")]
    let raised = raised || overdue();
    if !raised {
        return true;
    }
    after_fault(task)
}

/// At a loop iteration, and as an activation ends: whether the running
/// activation has reached its deadline. If so, `TimingFault` is raised.
/// Only an operating system has deadlines.
#[cfg(feature = "os")]
pub fn overdue() -> bool {
    let late = sched().deadline.is_some_and(|d| now() >= d);
    if late {
        unsafe { state() }.raised = Some((crate::FAULT_TIMING, 0));
        sched().deadline = None;
    }
    late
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

/// Records the raised fault and emits `[time] fault task: Name, what`.
pub(crate) fn report(task: &Task, what: &str) {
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

// ---- signals: from JavaScript in a page (SPEC D.6), from `epoll` on Linux ---

/// One try of `js_event(key).await` or `io_event(key).await`: 1 if `key`
/// was signalled since the polled task began waiting for it, taking one
/// signal; otherwise 0, and the task waits.
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_wait_signal(key: u32) -> u8 {
    #[cfg(feature = "os")]
    if let Some(r) = crate::spawn::wait_signal(key) {
        return r;
    }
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

/// `key` is signalled (by JavaScript in a page, by `epoll` on Linux): each
/// task waiting for it is polled at the next step. A task already woken by
/// `key` counts it, so signals that come together aren't lost. Called
/// between steps, never while a task runs.
// Not called on Windows until sockets and cores come (WINDOWS.md).
#[cfg_attr(windows, allow(dead_code))]
pub(crate) fn signal(key: u32) {
    if key == 0 {
        return;
    }
    #[cfg(feature = "os")]
    crate::spawn::signal(key);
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
