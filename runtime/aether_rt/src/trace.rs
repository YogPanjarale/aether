//! Scheduling traces (`--trace`, `--trace-file`; SPEC 11.1).
//!
//! `--trace` prints a line when an activation starts, is preempted, resumes
//! and ends, among the program's own output:
//!
//! ```text
//! [100 ms] trace sample: start
//! [100.1 ms] trace sample: preempted
//! [100.1 ms] trace health_check: start
//! [100.101 ms] trace health_check: end, response 100 ns
//! [100.101 ms] trace sample: resumed
//! [100.101 ms] trace sample: end, response 100.53 us
//! [100.101 ms] trace downlink: start, 100.53 us after its release
//! ```
//!
//! `--trace-file <path>` writes the run in the Chrome trace event format,
//! which ui.perfetto.dev and chrome://tracing open as a timeline: a row per
//! task with a bar for each stretch it ran, and marks for faults and for
//! packets the ground side received.

use core::fmt::Write as _;
use std::string::String;
use std::vec::Vec;

use crate::fmt::{Line, duration};

enum Event {
    /// A task ran from `from` to `to`.
    Run { task: usize, from: i64, to: i64 },
    /// Something happened on a row: a task's, or the ground's (past the
    /// tasks).
    Mark { row: usize, at: i64, name: String },
}

#[derive(Default)]
struct Trace {
    lines: bool,
    file: bool,
    tasks: Vec<String>,
    events: Vec<Event>,
}

struct Shared(core::cell::UnsafeCell<Option<Trace>>);
// Only the thread holding the scheduler's baton touches it.
unsafe impl Sync for Shared {}
static TRACE: Shared = Shared(core::cell::UnsafeCell::new(None));

#[allow(clippy::mut_from_ref)]
fn trace() -> Option<&'static mut Trace> {
    unsafe { (*TRACE.0.get()).as_mut() }
}

/// Turns tracing on: lines, a file, or both.
pub fn enable(lines: bool, file: bool) {
    if lines || file {
        unsafe {
            *TRACE.0.get() = Some(Trace {
                lines,
                file,
                ..Trace::default()
            })
        };
    }
}

/// The tasks, in the scheduler's order, for the file's rows.
pub fn tasks(names: Vec<String>) {
    if let Some(t) = trace() {
        t.tasks = names;
    }
}

fn line(t: i64, task: &str, what: &str) {
    let mut l = Line::new();
    let _ = l.write_str("[");
    duration(&mut l, t);
    let _ = write!(l, "] trace {task}: {what}");
    crate::emit(l.as_str());
}

/// An activation starts at `t`, released at `released`.
pub fn start(task: usize, t: i64, released: i64) {
    let Some(tr) = trace() else { return };
    if tr.lines {
        let name = tr.tasks.get(task).cloned().unwrap_or_default();
        if released == t {
            line(t, &name, "start");
        } else {
            let mut what = Line::new();
            let _ = what.write_str("start, ");
            duration(&mut what, t - released);
            let _ = what.write_str(" after its release");
            line(t, &name, what.as_str());
        }
    }
}

/// How a stretch of running stopped.
pub enum Stop {
    /// The activation ended; it was released at this time.
    Ended(i64),
    Preempted,
    /// The run's time was up.
    TimeUp,
}

/// The task ran from `from` to `to`, then stopped as `how`.
pub fn ran(task: usize, from: i64, to: i64, how: Stop) {
    let Some(tr) = trace() else { return };
    if tr.file && to > from {
        tr.events.push(Event::Run { task, from, to });
    }
    if tr.lines {
        let name = tr.tasks.get(task).cloned().unwrap_or_default();
        match how {
            Stop::Ended(released) => {
                let mut what = Line::new();
                let _ = what.write_str("end, response ");
                duration(&mut what, to - released);
                line(to, &name, what.as_str());
            }
            Stop::Preempted => line(to, &name, "preempted"),
            Stop::TimeUp => line(to, &name, "still running when the run ends"),
        }
    }
}

/// A preempted activation carries on at `t`.
pub fn resumed(task: usize, t: i64) {
    let Some(tr) = trace() else { return };
    if tr.lines {
        let name = tr.tasks.get(task).cloned().unwrap_or_default();
        line(t, &name, "resumed");
    }
}

/// A fault in task `name`, for the file (the line is printed anyway).
pub fn fault(task: &str, t: i64, what: &str) {
    let Some(tr) = trace() else { return };
    if tr.file {
        let row = tr.tasks.iter().position(|n| n == task).unwrap_or(tr.tasks.len());
        tr.events.push(Event::Mark {
            row,
            at: t,
            name: what.into(),
        });
    }
}

/// A packet the ground received, for the file.
pub fn packet(t: i64, what: &str) {
    let Some(tr) = trace() else { return };
    if tr.file {
        let row = tr.tasks.len();
        tr.events.push(Event::Mark {
            row,
            at: t,
            name: what.into(),
        });
    }
}

/// Microseconds, as the format wants, from nanoseconds.
fn us(ns: i64) -> String {
    std::format!("{}.{:03}", ns / 1000, ns % 1000)
}

/// A JSON string.
fn json(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&std::format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The trace in the Chrome trace event format, if a file was asked for.
pub fn file_contents() -> Option<String> {
    let tr = trace()?;
    if !tr.file {
        return None;
    }
    let mut items: Vec<String> = Vec::new();
    let rows = tr
        .tasks
        .iter()
        .map(String::as_str)
        .chain(core::iter::once("ground"));
    for (i, name) in rows.enumerate() {
        items.push(std::format!(
            "{{\"ph\":\"M\",\"name\":\"thread_name\",\"pid\":1,\"tid\":{i},\"args\":{{\"name\":{}}}}}",
            json(name)
        ));
        items.push(std::format!(
            "{{\"ph\":\"M\",\"name\":\"thread_sort_index\",\"pid\":1,\"tid\":{i},\"args\":{{\"sort_index\":{i}}}}}"
        ));
    }
    for e in &tr.events {
        items.push(match e {
            Event::Run { task, from, to } => std::format!(
                "{{\"ph\":\"X\",\"name\":{},\"pid\":1,\"tid\":{task},\"ts\":{},\"dur\":{}}}",
                json(tr.tasks.get(*task).map_or("", String::as_str)),
                us(*from),
                us(to - from)
            ),
            Event::Mark { row, at, name } => std::format!(
                "{{\"ph\":\"i\",\"s\":\"t\",\"name\":{},\"pid\":1,\"tid\":{row},\"ts\":{}}}",
                json(name),
                us(*at)
            ),
        });
    }
    Some(std::format!("{{\"traceEvents\":[\n{}\n]}}\n", items.join(",\n")))
}

#[cfg(test)]
mod tests {
    #[test]
    fn json_escapes_and_microseconds() {
        assert_eq!(super::json("a\"b\\c\n"), "\"a\\\"b\\\\c\\u000a\"");
        assert_eq!(super::us(100_430), "100.430");
        assert_eq!(super::us(7), "0.007");
    }
}
