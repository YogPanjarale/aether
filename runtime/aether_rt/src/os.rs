//! The operating-system platform: native programs (`@profile(native)`)
//! running on Linux, on the real clock (feature `os`, built for the host
//! with `cargo build-os`).
//!
//! One thread runs the event loop ([`crate::events`]): it runs the tasks
//! released by now, then sleeps until the next release. Nothing preempts a
//! running activation, so the schedule report's analysis, which assumes
//! preemption, is advisory here as SPEC E.1 says; deadlines are still
//! checked, and an activation still running at its deadline raises
//! `TimingFault`.
//!
//! The program's command line:
//!
//! ```text
//! program [--for <duration>]
//! ```
//!
//! - `--for`: stop after this long, such as `500ms`, `10s` or `2min`.
//!   Without it the program runs until it's stopped, or until nothing can
//!   run again.
//!
//! Log and fault lines go to stdout, with times since the program started.
//! The exit code is 0 when it ends normally, 1 when a fault stops it and 2
//! for a bad command line.

use std::io::Write;
use std::string::String;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use std::vec::Vec;
use std::{eprintln, writeln};

use crate::abi::Program;
use crate::events::{self, Next};

/// A line of output, to stdout.
pub fn emit(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
}

/// The monotonic clock, in nanoseconds since the runtime first read it.
pub fn clock_ns() -> i64 {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    let origin = *ORIGIN.get_or_init(Instant::now);
    i64::try_from(origin.elapsed().as_nanos()).unwrap_or(i64::MAX)
}

/// `500ms`, `10s`, `1.5 s` or `2min`, in nanoseconds.
fn parse_duration(text: &str) -> Option<i64> {
    let text = text.trim();
    let split = text
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(text.len());
    let (number, unit) = text.split_at(split);
    let number: f64 = number.parse().ok()?;
    let scale = match unit.trim() {
        "ns" => 1.0,
        "us" => 1e3,
        "ms" => 1e6,
        "s" => 1e9,
        "min" => 60e9,
        _ => return None,
    };
    let ns = number * scale;
    (ns.is_finite() && ns >= 0.0 && ns < i64::MAX as f64).then_some(ns as i64)
}

/// The program's entry point.
///
/// # Safety
///
/// `argv` holds `argc` C strings, and `program` is the program's table.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_main(
    argc: i32,
    argv: *const *const std::ffi::c_char,
    program: *const Program,
) -> i32 {
    let args: Vec<String> = (1..argc.max(1) as usize)
        .map(|i| {
            unsafe { std::ffi::CStr::from_ptr(*argv.add(i)) }
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    let mut until: Option<i64> = None;
    match args.as_slice() {
        [] => {}
        [flag, d] if flag == "--for" => match parse_duration(d) {
            Some(ns) => until = Some(ns),
            None => {
                eprintln!("error: `--for` takes a duration, such as `500ms` or `10s`");
                return 2;
            }
        },
        _ => {
            eprintln!("usage: program [--for <duration>]");
            return 2;
        }
    }
    if !unsafe { events::start(program) } {
        return 1;
    }
    loop {
        if until.is_some_and(|end| events::now() >= end) {
            return 0;
        }
        let wait = match events::step() {
            Next::Stopped => return 1,
            Next::Idle => return 0,
            Next::In(ns) => ns,
        };
        let wait = match until {
            Some(end) => wait.min(end - events::now()),
            None => wait,
        };
        if wait > 0 {
            std::thread::sleep(Duration::from_nanos(wait as u64));
        }
    }
}
