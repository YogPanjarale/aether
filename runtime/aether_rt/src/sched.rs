//! The scheduler, on simulated time (SPEC 11.1).
//!
//! Each task runs on its own host thread, but only one thread runs at a
//! time: a baton (a mutex and a condition variable) says whose turn it is,
//! the scheduler's or one task's. That keeps the simulation deterministic.
//!
//! Simulated time moves on while a task runs, by the cycles its compiled
//! code counts ([`crate::aether_rt_cycles`]) and by what runtime operations
//! charge. The running task offers to give way at each loop iteration and
//! after each `send` and ADC read ([`preemption_point`]). If a task of
//! higher priority is due by then, it hands the baton back and the
//! scheduler runs the other task first. So a preemption happens at the
//! first such point after the release, not at the release itself.
//!
//! An activation still running at its deadline (its release plus the
//! task's deadline) raises `TimingFault` at its next loop iteration
//! ([`overdue`]), or when it ends if it has no loop iteration left.
//!
//! Each task's time on the processor is measured, activation by
//! activation; `--timing` prints the longest ([`print_timing`]). Less the
//! time spent blocked in an ADC read, it's what `@wcet` declares, and an
//! activation that passes its task's `@wcet` is reported ([`Slot::measure`]).
//!
//! Async tasks (native programs, SPEC E.11) have a thread too. Their body
//! is started at start, and each turn is one poll instead of an
//! activation: it runs until the body waits, returns or raises. A task
//! that waits is polled again when its channel holds a message or its
//! time comes ([`AsyncRun`]). Async tasks rank below every real-time task,
//! so they run when no real-time task is ready, and are preempted like any
//! task.

use core::fmt::Write;
use std::sync::{Condvar, Mutex};
use std::vec::Vec;

use crate::abi::{self, Program, Task};
use crate::fmt::{Line, duration};
use crate::{FAULT_TIMING, Wait, emit, now, set_now, state};

/// Why the simulation stopped early.
#[derive(Clone, Copy, Debug)]
pub enum Stopped {
    /// A fault in a task without `on fault`, or one raised at start.
    Fault,
    /// Something the simulator can't go on from.
    Error,
}

/// What a task thread is asked to do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Command {
    /// Take the task's peripherals and make its state.
    Start,
    /// Run one activation.
    Activate,
    /// Carry on after being preempted.
    Resume,
}

/// What a task thread reports when it hands the baton back.
#[derive(Clone, Copy)]
enum Report {
    /// The activation finished (or the start did), with this outcome.
    Done(Result<(), Stopped>),
    /// It stopped at a preemption point and waits to be resumed.
    Preempted,
}

/// Whose turn it is.
struct Turn {
    /// `None`: the scheduler's. `Some(i)`: task `i`'s.
    who: Option<usize>,
    command: Command,
    report: Report,
}

struct Baton {
    turn: Mutex<Turn>,
    changed: Condvar,
}

static BATON: Baton = Baton {
    turn: Mutex::new(Turn {
        who: None,
        command: Command::Start,
        report: Report::Preempted,
    }),
    changed: Condvar::new(),
};

/// The scheduler's view of one task.
struct Slot {
    task: *const Task,
    /// The next release of a periodic task.
    next: i64,
    /// The last release of a task released by a channel.
    last: Option<i64>,
    /// Released and not yet started.
    pending: bool,
    /// Started and preempted.
    preempted: bool,
    /// The release of the activation that's pending or running.
    released_at: i64,
    /// Time on the processor in the current activation so far.
    used: i64,
    /// How much of `used` was spent blocked, in an ADC read.
    blocked: i64,
    /// The longest activation so far, and how many have finished.
    longest: i64,
    activations: u64,
    /// The longest own execution so far: an activation's time on the
    /// processor less the time it was blocked, as `@wcet` declares it.
    longest_own: i64,
    /// An activation has run for longer than the task's `@wcet`.
    over_wcet: bool,
    /// Where an async task is; `Done` for every other task.
    run: AsyncRun,
}

impl Slot {
    /// Takes the current activation's own execution time into account, at
    /// its end or the run's. The first to pass the task's `@wcet` is
    /// reported: the schedule was proved with that figure.
    fn measure(&mut self, t: i64) {
        let task = unsafe { &*self.task };
        let own = self.used - self.blocked;
        self.longest_own = self.longest_own.max(own);
        if self.over_wcet || task.wcet_ns <= 0 || own <= task.wcet_ns {
            return;
        }
        self.over_wcet = true;
        let mut line = Line::new();
        let _ = line.write_str("[");
        duration(&mut line, t);
        let _ = write!(line, "] warning {}: ran for ", task.name.as_str());
        duration(&mut line, own);
        let _ = line.write_str(", longer than its @wcet(");
        duration(&mut line, task.wcet_ns);
        let _ = line.write_str(")");
        emit(line.as_str());
    }
}

/// Where an async task is.
#[derive(Clone, Copy)]
enum AsyncRun {
    /// To be polled as soon as it's its turn.
    Ready,
    Waiting(Wait),
    /// Its body has returned, or it isn't async.
    Done,
}

impl AsyncRun {
    /// Whether the task is to be polled at `t`.
    fn ready(self, t: i64) -> bool {
        match self {
            AsyncRun::Ready => true,
            AsyncRun::Done => false,
            AsyncRun::Waiting(w) => {
                (!w.channel.is_null() && unsafe { (*w.channel).len } > 0) || w.until.is_some_and(|u| u <= t)
            }
        }
    }
}

/// The scheduler's state, shared with the running task's preemption
/// points. Only the thread holding the baton touches it.
struct Sched {
    slots: Vec<Slot>,
    /// The task whose activation is running, if any.
    running: Option<usize>,
    until: i64,
}

struct Shared(core::cell::UnsafeCell<Option<Sched>>);
unsafe impl Sync for Shared {}
static SCHED: Shared = Shared(core::cell::UnsafeCell::new(None));

#[allow(clippy::mut_from_ref)]
fn sched() -> &'static mut Sched {
    unsafe { (*SCHED.0.get()).as_mut().expect("the scheduler is running") }
}

/// A task's table entry, handed to its thread. The tables are static and
/// only the thread holding the baton reads or writes through them.
struct TaskRef(&'static Task);

unsafe impl Send for TaskRef {}

impl TaskRef {
    fn get(self) -> &'static Task {
        self.0
    }
}

/// How much host stack each task thread gets.
const THREAD_STACK: usize = 8 << 20;

/// Gives the baton to task `i` with `command` and waits until it comes
/// back.
fn hand_to(i: usize, command: Command) -> Report {
    let mut turn = BATON.turn.lock().unwrap();
    turn.who = Some(i);
    turn.command = command;
    BATON.changed.notify_all();
    while turn.who.is_some() {
        turn = BATON.changed.wait(turn).unwrap();
    }
    turn.report
}

/// On a task thread: hands the baton back with `report`, then waits for
/// the next turn and returns its command.
fn hand_back(i: usize, report: Report) -> Command {
    let mut turn = BATON.turn.lock().unwrap();
    turn.who = None;
    turn.report = report;
    BATON.changed.notify_all();
    while turn.who != Some(i) {
        turn = BATON.changed.wait(turn).unwrap();
    }
    turn.command
}

/// A task thread: waits for its turn, does what it's told, reports.
fn worker(i: usize, task: &'static Task) {
    let mut command = {
        let mut turn = BATON.turn.lock().unwrap();
        while turn.who != Some(i) {
            turn = BATON.changed.wait(turn).unwrap();
        }
        turn.command
    };
    loop {
        let outcome = match command {
            Command::Start => start(task),
            Command::Activate if task.release == abi::RELEASE_ASYNC => poll_async(i, task),
            Command::Activate => activate(task),
            Command::Resume => unreachable!("a task is resumed inside its activation"),
        };
        command = hand_back(i, Report::Done(outcome));
    }
}

/// Whether a task of higher priority than the running one is due at `t`,
/// or the simulation's time is up.
fn should_yield(t: i64) -> bool {
    let sc = sched();
    if t >= sc.until {
        return true;
    }
    let Some(r) = sc.running else { return false };
    let rank = unsafe { &*sc.slots[r].task }.rank;
    sc.slots.iter().enumerate().any(|(j, slot)| {
        let task = unsafe { &*slot.task };
        j != r && task.rank > rank && (slot.pending || slot.preempted || released(slot, t))
    })
}

/// Whether a task is released by `t`.
fn released(slot: &Slot, t: i64) -> bool {
    let task = unsafe { &*slot.task };
    match task.release {
        abi::RELEASE_EVERY => slot.next <= t,
        abi::RELEASE_ASYNC => slot.run.ready(t),
        _ => sporadic_ready(slot, t),
    }
}

/// A task released by a channel is ready when the channel has a message
/// and `min_interval` has passed since its last release, at most once per
/// instant.
fn sporadic_ready(slot: &Slot, t: i64) -> bool {
    let task = unsafe { &*slot.task };
    let ch = unsafe { &*task.channel };
    ch.len > 0 && slot.last.is_none_or(|l| l != t && t - l >= task.interval_ns)
}

/// Called by the running task: gives way if a task of higher priority is
/// due, or the time is up. Returns when it's this task's turn again.
pub fn preemption_point() {
    if unsafe { (*SCHED.0.get()).is_none() } {
        return;
    }
    let Some(i) = sched().running else { return };
    let t = now();
    crate::board::deliver(t);
    if !should_yield(t) {
        return;
    }
    let task = unsafe { state() }.task;
    set_now(t);
    let command = hand_back(i, Report::Preempted);
    debug_assert_eq!(command, Command::Resume);
    enter(task);
}

/// The running activation spent `ns` blocked. That's the task's blocking
/// term in the schedule (SPEC 10.2), not part of its `@wcet`.
pub fn blocked(ns: i64) {
    let Some(sc) = (unsafe { (*SCHED.0.get()).as_mut() }) else {
        return;
    };
    if let Some(i) = sc.running {
        sc.slots[i].blocked += ns;
    }
}

/// When the running activation's deadline is, if a task is running and has
/// one.
fn deadline() -> Option<i64> {
    if unsafe { (*SCHED.0.get()).is_none() } {
        return None;
    }
    let sc = sched();
    let slot = &sc.slots[sc.running?];
    // 0: no deadline (a task released by a channel without `min_interval`).
    let d = unsafe { &*slot.task }.deadline_ns;
    (d > 0).then(|| slot.released_at + d)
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

/// The summary line `aether sim` ends with:
/// `[t] stopped|finished · N deadline misses · N faults · N packets received · N writes refused`,
/// and ` · N tasks over their @wcet` if there are any.
pub fn print_summary(stopped: bool) {
    let t = now();
    let s = unsafe { state() };
    let received: u64 = s.board.links.iter().map(|l| l.received).sum();
    let refused: u64 = s.board.links.iter().map(|l| l.busy).sum();
    let plural = |n: u64, one: &str, many: &str| {
        if n == 1 {
            std::format!("1 {one}")
        } else {
            std::format!("{n} {many}")
        }
    };
    let mut line = Line::new();
    let _ = line.write_str("[");
    duration(&mut line, t);
    let _ = write!(
        line,
        "] {} · {} · {} · {} · {}",
        if stopped { "stopped early" } else { "finished" },
        plural(u64::from(s.deadline_misses), "deadline miss", "deadline misses"),
        plural(u64::from(s.faults), "fault", "faults"),
        plural(received, "packet received", "packets received"),
        plural(refused, "write refused as busy", "writes refused as busy"),
    );
    let over = unsafe { (*SCHED.0.get()).as_ref() }
        .map_or(0, |sc| sc.slots.iter().filter(|s| s.over_wcet).count() as u64);
    if over > 0 {
        let _ = write!(
            line,
            " · {}",
            plural(over, "task over its @wcet", "tasks over their @wcet")
        );
    }
    emit(line.as_str());
}

/// Prints each task's measured time, one line each:
/// `timing <system> <task> <activations> <longest in ns> <longest own in ns>`.
pub fn print_timing() {
    let Some(sc) = (unsafe { (*SCHED.0.get()).as_ref() }) else {
        return;
    };
    let program = unsafe { &*state().program };
    let mut k = 0;
    for i in 0..program.system_count as usize {
        let system = unsafe { &*program.systems.add(i) };
        for _ in 0..system.task_count {
            let slot = &sc.slots[k];
            let task = unsafe { &*slot.task };
            let mut line = Line::new();
            let _ = write!(
                line,
                "timing {} {} {} {} {}",
                system.name.as_str(),
                task.name.as_str(),
                slot.activations,
                slot.longest,
                slot.longest_own
            );
            emit(line.as_str());
            k += 1;
        }
    }
}

/// Runs a program from time 0 until `until_ns` (exclusive).
///
/// # Safety
///
/// `program` is the table the compiler emitted for this program.
pub unsafe fn run(program: *const Program, until_ns: i64) -> Result<(), Stopped> {
    let s = unsafe { state() };
    s.program = program;
    let program = unsafe { &*program };
    let mut slots = Vec::new();
    for i in 0..program.system_count as usize {
        let system = unsafe { &*program.systems.add(i) };
        for t in 0..system.task_count as usize {
            slots.push(Slot {
                task: unsafe { system.tasks.add(t) },
                next: 0,
                last: None,
                pending: false,
                preempted: false,
                released_at: 0,
                used: 0,
                blocked: 0,
                longest: 0,
                activations: 0,
                longest_own: 0,
                over_wcet: false,
                run: AsyncRun::Done,
            });
        }
    }
    let tasks: Vec<&'static Task> = slots.iter().map(|s| unsafe { &*s.task }).collect();
    crate::trace::tasks(tasks.iter().map(|t| t.name.as_str().into()).collect());
    unsafe {
        *SCHED.0.get() = Some(Sched {
            slots,
            running: None,
            until: until_ns,
        })
    };
    for (i, task) in tasks.iter().copied().enumerate() {
        let task = TaskRef(task);
        let spawned = std::thread::Builder::new()
            .name(std::format!("aether-task-{i}"))
            .stack_size(THREAD_STACK)
            .spawn(move || worker(i, task.get()));
        if spawned.is_err() {
            emit("error: the simulator couldn't start a thread for a task");
            return Err(Stopped::Error);
        }
    }

    // Start: each task takes its peripherals, then makes its state, in
    // declaration order. It takes no simulated time.
    for (i, task) in tasks.iter().enumerate() {
        if let Report::Done(Err(e)) = hand_to(i, Command::Start) {
            return Err(e);
        }
        if task.release == abi::RELEASE_ASYNC {
            sched().slots[i].run = AsyncRun::Ready;
        }
        set_now(0);
    }

    loop {
        let t = now();
        // With the bridge, simulated time keeps to wall time.
        crate::bridge::pace(t);
        if t >= until_ns {
            // What arrived before the end.
            crate::board::deliver(until_ns - 1);
            // Activations cut off by the end may have passed their
            // `@wcet` already.
            for slot in sched().slots.iter_mut().filter(|s| s.preempted) {
                slot.measure(t);
            }
            return Ok(());
        }
        crate::board::deliver(t);
        let sc = sched();
        // Mark what's released by now.
        for slot in sc.slots.iter_mut() {
            let task = unsafe { &*slot.task };
            if task.release == abi::RELEASE_EVERY && slot.next <= t {
                // A release while the last one is still waiting or running
                // is skipped.
                let busy = slot.pending || slot.preempted;
                let period = task.interval_ns.max(1);
                while slot.next <= t {
                    if !busy {
                        slot.released_at = slot.next;
                    }
                    slot.next += period;
                }
                if !slot.preempted {
                    slot.pending = true;
                }
            }
        }
        // The highest priority that is ready.
        let mut best: Option<usize> = None;
        for (i, slot) in sc.slots.iter().enumerate() {
            let task = unsafe { &*slot.task };
            let ready = slot.pending
                || slot.preempted
                || (task.release == abi::RELEASE_ON && sporadic_ready(slot, t))
                || (task.release == abi::RELEASE_ASYNC && slot.run.ready(t));
            if ready && best.is_none_or(|b| unsafe { &*sc.slots[b].task }.rank < task.rank) {
                best = Some(i);
            }
        }
        let Some(i) = best else {
            // Idle until the next release, or until a link's queue has
            // been sent.
            let mut next = until_ns.min(crate::board::next_arrival().unwrap_or(until_ns));
            for slot in &sc.slots {
                let task = unsafe { &*slot.task };
                match task.release {
                    abi::RELEASE_EVERY => next = next.min(slot.next),
                    abi::RELEASE_ASYNC => {
                        if let AsyncRun::Waiting(Wait { until: Some(u), .. }) = slot.run {
                            next = next.min(u.max(t + 1));
                        }
                    }
                    _ if unsafe { &*task.channel }.len > 0 => {
                        let at = slot.last.map_or(t, |l| l + task.interval_ns.max(1));
                        next = next.min(at.max(t + 1));
                    }
                    _ => {}
                }
            }
            set_now(next);
            continue;
        };
        let slot = &mut sc.slots[i];
        let command = if slot.preempted {
            slot.preempted = false;
            Command::Resume
        } else {
            if slot.pending {
                slot.pending = false;
            } else {
                slot.last = Some(t);
                slot.released_at = t;
            }
            Command::Activate
        };
        let released = slot.released_at;
        sc.running = Some(i);
        set_now(t);
        match command {
            Command::Resume => crate::trace::resumed(i, t),
            _ => crate::trace::start(i, t, released),
        }
        let report = hand_to(i, command);
        let sc = sched();
        sc.running = None;
        let slot = &mut sc.slots[i];
        let end = now();
        slot.used += end - t;
        let how = match report {
            Report::Done(_) => crate::trace::Stop::Ended(released),
            Report::Preempted if end >= sc.until => crate::trace::Stop::TimeUp,
            Report::Preempted => crate::trace::Stop::Preempted,
        };
        crate::trace::ran(i, t, end, how);
        match report {
            Report::Preempted => slot.preempted = true,
            Report::Done(done) => {
                slot.measure(end);
                slot.longest = slot.longest.max(slot.used);
                slot.activations += 1;
                slot.used = 0;
                slot.blocked = 0;
                done?;
            }
        }
    }
}

fn enter(task: *const Task) {
    let s = unsafe { state() };
    s.task = task;
}

fn check_stop() -> Result<(), Stopped> {
    let t = now();
    let s = unsafe { state() };
    if let Some(why) = s.stop.take() {
        let mut line = Line::new();
        let _ = line.write_str("[");
        duration(&mut line, t);
        let _ = write!(line, "] error: {why}");
        emit(line.as_str());
        return Err(Stopped::Error);
    }
    Ok(())
}

/// At start: `owns`, then `state`, then an async task's body starts.
fn start(task: &Task) -> Result<(), Stopped> {
    enter(task);
    unsafe { state() }.raised = None;
    let raised = unsafe { (task.setup)(task.owns) } || unsafe { (task.init)(task.state) };
    if raised {
        report(task, "at start; stopping");
        return Err(Stopped::Fault);
    }
    if task.release == abi::RELEASE_ASYNC {
        unsafe { (task.body)(task.owns, task.state) };
    }
    check_stop()
}

/// One poll of async task `i`: its body runs until it waits, returns or
/// raises. After a fault that doesn't stop the program, the body starts
/// again.
fn poll_async(i: usize, task: &Task) -> Result<(), Stopped> {
    enter(task);
    let s = unsafe { state() };
    s.raised = None;
    s.wait = Wait::NONE;
    let Some(poll) = task.poll else {
        sched().slots[i].run = AsyncRun::Done;
        return Ok(());
    };
    let outcome = unsafe { poll() };
    check_stop()?;
    match outcome {
        abi::POLL_READY => {
            sched().slots[i].run = AsyncRun::Done;
            Ok(())
        }
        abi::POLL_PENDING => {
            let w = unsafe { state() }.wait;
            if w.until.is_none() && w.channel.is_null() {
                unsafe { state() }.stop =
                    Some("internal error: an async task suspended without waiting for anything");
                return check_stop();
            }
            sched().slots[i].run = AsyncRun::Waiting(w);
            Ok(())
        }
        _ => {
            after_fault(task)?;
            unsafe { (task.body)(task.owns, task.state) };
            sched().slots[i].run = AsyncRun::Ready;
            Ok(())
        }
    }
}

/// One activation, and what follows a fault.
fn activate(task: &Task) -> Result<(), Stopped> {
    enter(task);
    unsafe { state() }.raised = None;
    let mut raised = unsafe { (task.body)(task.owns, task.state) };
    check_stop()?;
    // Finished, but after its deadline: it was still running then.
    if !raised && deadline().is_some_and(|d| now() > d) {
        unsafe { state() }.raised = Some((FAULT_TIMING, 0));
        raised = true;
    }
    if !raised {
        return Ok(());
    }
    after_fault(task)
}

/// What follows a fault in `task`: `on fault restart` makes its state
/// again, `ignore` goes on, and otherwise the simulation stops.
fn after_fault(task: &Task) -> Result<(), Stopped> {
    match task.on_fault {
        abi::ON_FAULT_RESTART => {
            report(task, "restarting");
            if let Some(drop) = task.drop_state {
                unsafe { drop(task.state) };
            }
            if unsafe { (task.init)(task.state) } {
                report(task, "while restarting; stopping");
                return Err(Stopped::Fault);
            }
            Ok(())
        }
        abi::ON_FAULT_IGNORE => {
            report(task, "ignored");
            Ok(())
        }
        _ => {
            report(task, "no handler; stopping");
            Err(Stopped::Fault)
        }
    }
}

/// Records the raised fault and prints `[time] fault task: Name, what`.
fn report(task: &Task, what: &str) {
    let t = now();
    let s = unsafe { state() };
    s.faults = s.faults.saturating_add(1);
    let mut line = Line::new();
    let _ = line.write_str("[");
    duration(&mut line, t);
    let _ = write!(line, "] fault {}: ", task.name.as_str());
    let name_at = line.as_str().len();
    crate::fault_name(&mut line, s.raised);
    let name_end = line.as_str().len();
    if matches!(s.raised, Some((FAULT_TIMING, _))) {
        s.deadline_misses = s.deadline_misses.saturating_add(1);
    }
    crate::script::fault(t, &line.as_str()[name_at..name_end]);
    crate::trace::fault(task.name.as_str(), t, &line.as_str()[name_at..name_end]);
    let _ = write!(line, ", {what}");
    emit(line.as_str());
    #[cfg(feature = "sim")]
    crate::bridge::line(line.as_str());
}
