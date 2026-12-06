//! The simulator platform: runs a program on the host.
//!
//! The program's `main` calls [`aether_rt_main`]. Its command line:
//!
//! ```text
//! program [--for <duration>] [--timing]
//! ```
//!
//! `--for` is how much simulated time to run, such as `500ms` or `10s`
//! (default `1s`). `--timing` prints each task's measured time at the end
//! (see `sched::print_timing`). Log lines and faults go to stdout. The exit code is 0
//! when the time runs out, and 1 when a fault or error stops the
//! simulation.

use std::io::Write;
use std::string::String;
use std::vec::Vec;
use std::{eprintln, writeln};

use crate::abi::Program;

pub fn emit(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
}

/// Parses `10s`, `500ms`, `250us` or `1000ns`.
pub fn parse_duration(s: &str) -> Option<i64> {
    let s = s.trim();
    let split = s.find(|c: char| !(c.is_ascii_digit() || c == '.'))?;
    let (num, unit) = s.split_at(split);
    let v: f64 = num.parse().ok()?;
    let scale = match unit.trim() {
        "ns" => 1.0,
        "us" => 1e3,
        "ms" => 1e6,
        "s" => 1e9,
        _ => return None,
    };
    Some((v * scale).round() as i64)
}

/// The simulator's entry point.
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
    let mut until = 1_000_000_000;
    let mut timing = false;
    let mut i = 0;
    while i < args.len() {
        match (args[i].as_str(), args.get(i + 1)) {
            ("--for", Some(d)) => match parse_duration(d) {
                Some(v) => {
                    until = v;
                    i += 1;
                }
                None => {
                    eprintln!("error: `--for` needs a duration such as `10s` or `500ms`, not `{d}`");
                    return 2;
                }
            },
            ("--timing", _) => timing = true,
            (a, _) => {
                eprintln!("error: unknown argument `{a}`; usage: program [--for <duration>] [--timing]");
                return 2;
            }
        }
        i += 1;
    }
    let code = match unsafe { crate::run(program, until) } {
        Ok(()) => 0,
        Err(_) => 1,
    };
    if timing {
        crate::sched::print_timing();
    }
    let _ = std::io::stdout().flush();
    code
}

#[cfg(test)]
mod tests {
    #[test]
    fn durations_parse() {
        assert_eq!(super::parse_duration("10s"), Some(10_000_000_000));
        assert_eq!(super::parse_duration("500ms"), Some(500_000_000));
        assert_eq!(super::parse_duration("1.5s"), Some(1_500_000_000));
        assert_eq!(super::parse_duration("ten"), None);
        assert_eq!(super::parse_duration("10"), None);
    }
}
