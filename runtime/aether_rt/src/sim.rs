//! The simulator platform: runs a program on the host.
//!
//! The program's `main` calls [`aether_rt_main`]. Its command line:
//!
//! ```text
//! program [--for <duration>] [--script <file>] [--timing] [--summary]
//!         [--trace] [--trace-file <path>]
//! ```
//!
//! - `--for`: how much simulated time to run, such as `500ms`, `10 s` or
//!   `2 min` (default `1s`).
//! - `--script`: a simulation script (see `script`).
//! - `--timing`: each task's measured time at the end (see
//!   `sched::print_timing`).
//! - `--summary`: a summary line at the end (see `sched::print_summary`),
//!   as `aether sim` shows it.
//! - `--trace` and `--trace-file`: scheduling traces (see `trace`).
//!
//! Log lines, faults and what the ground receives go to stdout. The exit
//! code is 0 when the time runs out, 1 when a fault or error stops the
//! simulation, 2 for a bad command line or script, and 3 when the run
//! finished but a script's expectation wasn't met.

use std::io::Write;
use std::string::String;
use std::vec::Vec;
use std::{eprintln, writeln};

use crate::abi::Program;

pub fn emit(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
}

/// Parses `10s`, `500ms`, `1.5 s` or `2 min 30 s`.
pub fn parse_duration(s: &str) -> Option<i64> {
    crate::script::parse_duration(s)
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
    let mut summary = false;
    let mut trace_lines = false;
    let mut trace_file: Option<String> = None;
    let mut script = None;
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
            ("--summary", _) => summary = true,
            ("--trace", _) => trace_lines = true,
            ("--trace-file", Some(path)) => {
                trace_file = Some(path.clone());
                i += 1;
            }
            ("--script", Some(path)) => {
                let text = match std::fs::read_to_string(path) {
                    Ok(t) => t,
                    Err(e) => {
                        eprintln!("error: can't read the script `{path}`: {e}");
                        return 2;
                    }
                };
                match crate::script::Script::parse(&text) {
                    Ok(s) => script = Some(s),
                    Err(why) => {
                        eprintln!("error: {path}: {why}");
                        return 2;
                    }
                }
                i += 1;
            }
            (a, _) => {
                eprintln!(
                    "error: unknown argument `{a}`; usage: program [--for <duration>] [--script <file>] [--timing] [--summary] [--trace] [--trace-file <path>]"
                );
                return 2;
            }
        }
        i += 1;
    }
    if let Some(s) = script {
        crate::script::install(s);
    }
    crate::trace::enable(trace_lines, trace_file.is_some());
    let mut code = match unsafe { crate::run(program, until) } {
        Ok(()) => 0,
        Err(_) => 1,
    };
    if let (Some(path), Some(text)) = (&trace_file, crate::trace::file_contents())
        && let Err(e) = std::fs::write(path, text)
    {
        eprintln!("error: can't write the trace to `{path}`: {e}");
        if code == 0 {
            code = 1;
        }
    }
    if summary {
        crate::sched::print_summary(code != 0);
    }
    if !crate::script::finish() && code == 0 {
        code = 3;
    }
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
