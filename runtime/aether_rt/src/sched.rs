//! The scheduler, on simulated time (see the crate documentation).

use core::fmt::Write;

use crate::abi::{self, Program, Task};
use crate::fmt::{Line, duration};
use crate::{FAULT_ARITHMETIC, FAULT_CONTRACT, emit, state};

/// How many tasks a program may have.
const MAX_TASKS: usize = 64;

/// Why the simulation stopped early.
pub enum Stopped {
    /// A fault in a task without `on fault`, or one raised at start.
    Fault,
    /// Something the simulator can't go on from.
    Error,
}

struct Slot {
    task: *const Task,
    /// The next release of a periodic task.
    next: i64,
    /// The last release of a task released by a channel.
    last: Option<i64>,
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
    let mut slots: [Slot; MAX_TASKS] = [const {
        Slot {
            task: core::ptr::null(),
            next: 0,
            last: None,
        }
    }; MAX_TASKS];
    let mut n = 0;
    for i in 0..program.system_count as usize {
        let system = unsafe { &*program.systems.add(i) };
        for t in 0..system.task_count as usize {
            if n == MAX_TASKS {
                emit("error: more than 64 tasks");
                return Err(Stopped::Error);
            }
            let task = unsafe { system.tasks.add(t) };
            slots[n].task = task;
            n += 1;
        }
    }
    let slots = &mut slots[..n];

    // Start: each task takes its peripherals, then gets its state, in
    // declaration order.
    for slot in slots.iter() {
        let task = unsafe { &*slot.task };
        enter(task);
        let raised = unsafe { (task.setup)(task.owns) } || unsafe { (task.init)(task.state) };
        if raised {
            report(task, "at start; stopping");
            return Err(Stopped::Fault);
        }
        check_stop()?;
    }

    let mut now = 0;
    while now < until_ns {
        unsafe { state() }.now = now;
        // Periodic releases due now.
        let mut pending = [false; MAX_TASKS];
        for (i, slot) in slots.iter_mut().enumerate() {
            let task = unsafe { &*slot.task };
            if task.release == abi::RELEASE_EVERY && slot.next <= now {
                pending[i] = true;
                slot.next += task.interval_ns.max(1);
            }
        }
        // Run what's released, highest rank first, until nothing is. A
        // message sent now can release a task now, once.
        let mut ran_on = [false; MAX_TASKS];
        loop {
            let mut best: Option<usize> = None;
            for (i, slot) in slots.iter().enumerate() {
                let task = unsafe { &*slot.task };
                let ready = pending[i]
                    || (task.release == abi::RELEASE_ON && !ran_on[i] && sporadic_ready(slot, now));
                if ready && best.is_none_or(|b| unsafe { &*slots[b].task }.rank < task.rank) {
                    best = Some(i);
                }
            }
            let Some(i) = best else { break };
            let task = unsafe { &*slots[i].task };
            if pending[i] {
                pending[i] = false;
            } else {
                ran_on[i] = true;
                slots[i].last = Some(now);
            }
            activate(task)?;
        }
        // The next time anything can be released.
        let mut next = until_ns;
        for slot in slots.iter() {
            let task = unsafe { &*slot.task };
            if task.release == abi::RELEASE_EVERY {
                next = next.min(slot.next);
            } else if unsafe { &*task.channel }.len > 0 {
                let at = slot.last.map_or(now, |l| l + task.interval_ns);
                next = next.min(at.max(now + 1));
            }
        }
        now = next;
    }
    Ok(())
}

fn sporadic_ready(slot: &Slot, now: i64) -> bool {
    let task = unsafe { &*slot.task };
    let ch = unsafe { &*task.channel };
    ch.len > 0 && slot.last.is_none_or(|l| now - l >= task.interval_ns)
}

fn enter(task: &Task) {
    let s = unsafe { state() };
    s.task = task;
    s.raised = None;
}

fn check_stop() -> Result<(), Stopped> {
    let s = unsafe { state() };
    if let Some(why) = s.stop.take() {
        let mut line = Line::new();
        let _ = line.write_str("[");
        duration(&mut line, s.now);
        let _ = write!(line, "] error: {why}");
        emit(line.as_str());
        return Err(Stopped::Error);
    }
    Ok(())
}

/// One activation, and what follows a fault.
fn activate(task: &Task) -> Result<(), Stopped> {
    enter(task);
    let raised = unsafe { (task.body)(task.owns, task.state) };
    check_stop()?;
    if !raised {
        return Ok(());
    }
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
    let s = unsafe { state() };
    s.faults = s.faults.saturating_add(1);
    let mut line = Line::new();
    let _ = line.write_str("[");
    duration(&mut line, s.now);
    let _ = write!(line, "] fault {}: ", task.name.as_str());
    match s.raised {
        Some((FAULT_ARITHMETIC, _)) => {
            let _ = line.write_str("ArithmeticFault");
        }
        Some((FAULT_CONTRACT, _)) => {
            let _ = line.write_str("ContractFault");
        }
        Some((kind, variant)) => {
            let program = unsafe { &*s.program };
            if kind < program.fault_count {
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
    let _ = write!(line, ", {what}");
    emit(line.as_str());
}
