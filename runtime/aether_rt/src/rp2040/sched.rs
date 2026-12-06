//! The scheduler on the board, as of sitting 51: run to completion.
//!
//! Releases follow SPEC 7 as in the simulator: a periodic task at multiples
//! of its period, a task released by a channel when the channel holds a
//! message and its `min_interval` has passed. Of the released tasks, the
//! one of highest rank runs, to completion. With nothing released, the
//! processor waits for the next release.
//!
//! Preemption, deadlines and `TimingFault` come in sittings 52–53, and
//! with them separate stacks for tasks.

use core::fmt::Write as _;

use crate::abi::{self, Program, Task};
use crate::fmt::{Line, duration};
use crate::{emit, now, state};

/// The most tasks a system may have on the board.
const MAX_TASKS: usize = 32;

/// Runs the program's first system until the board loses power.
pub fn run(program: &Program) -> ! {
    let s = unsafe { state() };
    s.program = program;
    if program.system_count == 0 {
        super::halt();
    }
    let system = unsafe { &*program.systems };
    let count = (system.task_count as usize).min(MAX_TASKS);
    let tasks = unsafe { core::slice::from_raw_parts(system.tasks, count) };
    for task in tasks {
        enter(task);
        if unsafe { (task.setup)(task.owns) } || unsafe { (task.init)(task.state) } {
            report(task, "at start; stopping");
            super::halt();
        }
    }
    // The next release of each periodic task, and the last release of
    // each task released by a channel.
    let mut next = [0i64; MAX_TASKS];
    let mut last: [Option<i64>; MAX_TASKS] = [None; MAX_TASKS];
    loop {
        let t = now();
        let released = tasks
            .iter()
            .enumerate()
            .filter(|&(i, task)| match task.release {
                abi::RELEASE_EVERY => next[i] <= t,
                _ => {
                    let waiting = !task.channel.is_null() && unsafe { (*task.channel).len } > 0;
                    waiting && last[i].is_none_or(|l| t - l >= task.interval_ns)
                }
            })
            .max_by_key(|(_, task)| task.rank);
        let Some((i, task)) = released else {
            core::hint::spin_loop();
            continue;
        };
        match task.release {
            abi::RELEASE_EVERY => {
                // The next multiple of the period after now: a release that
                // came while the task was waiting or running is skipped, as
                // in the simulator.
                let period = task.interval_ns.max(1);
                next[i] = (t / period + 1) * period;
            }
            _ => last[i] = Some(t),
        }
        if !activate(task) {
            super::halt();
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
