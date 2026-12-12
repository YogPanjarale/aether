//! The simulator platform: runs a program on the host.
//!
//! The program's `main` calls [`aether_rt_main`]. Its command line:
//!
//! ```text
//! program [--for <duration>] [--script <file>] [--timing] [--summary]
//!         [--trace] [--trace-file <path>] [--bridge <port>] [--link <port>]
//! program --ground [--timing-file <path>]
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
//! - `--bridge`: runs in real time, and sends each packet the ground side
//!   receives to WebSocket clients on `127.0.0.1:<port>` (see `bridge`).
//! - `--link`: runs in real time, and sends the same packets as bytes to TCP
//!   clients on `127.0.0.1:<port>`, a ground station's raw link; what they
//!   send goes up (see `bridge`).
//! - `--ground`: runs nothing; acts as the ground station for the same
//!   program running on a real board (see [`ground`]).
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
    let mut bridge: Option<u16> = None;
    let mut raw_link: Option<u16> = None;
    if args.first().is_some_and(|a| a == "--ground") {
        let timing = match (args.get(1).map(String::as_str), args.get(2)) {
            (Some("--timing-file"), Some(path)) => Some(path.as_str()),
            _ => None,
        };
        return ground(unsafe { &*program }, timing);
    }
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
            ("--bridge", Some(p)) => match p.parse::<u16>() {
                Ok(port) => {
                    bridge = Some(port);
                    i += 1;
                }
                Err(_) => {
                    eprintln!("error: `--bridge` needs a port number, not `{p}`");
                    return 2;
                }
            },
            ("--link", Some(p)) => match p.parse::<u16>() {
                Ok(port) => {
                    raw_link = Some(port);
                    i += 1;
                }
                Err(_) => {
                    eprintln!("error: `--link` needs a port number, not `{p}`");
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
                    "error: unknown argument `{a}`; usage: program [--for <duration>] [--script <file>] [--timing] [--summary] [--trace] [--trace-file <path>] [--bridge <port>] [--link <port>]"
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
    if let Some(port) = bridge {
        if let Err(e) = crate::bridge::start(port) {
            eprintln!("error: the bridge can't listen on 127.0.0.1:{port}: {e}");
            return 2;
        }
        eprintln!("bridge: sending packets to WebSocket clients on ws://127.0.0.1:{port}/, in real time");
    }
    if let Some(port) = raw_link {
        if let Err(e) = crate::bridge::start_link(port) {
            eprintln!("error: the link can't listen on 127.0.0.1:{port}: {e}");
            return 2;
        }
        eprintln!("link: sending packets as bytes to TCP clients on 127.0.0.1:{port}, in real time");
    }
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

/// The ground station for the program running on a real board.
///
/// Reads what the board sends over USB serial, one line at a time, from
/// stdin: log and fault lines are printed as they are, and `#<ns> <hex>`
/// lines (bytes the program wrote to `usb`) go to the same ground side the
/// simulator uses, which reassembles and decodes the packets:
///
/// ```text
/// [1.0014 s] ground usb: Housekeeping seq=1 op_mode=Nominal temp=31.2 °C …
/// ```
///
/// The board's measured times, `timing <system> <task> <activations>
/// <longest ns>` lines, aren't printed: the latest of each task's are kept
/// in `timing_file`, for `aether report schedule`.
///
/// Ends at the end of input. `aether monitor` runs it with the board's
/// serial port on stdin.
pub fn ground(program: &Program, timing_file: Option<&str>) -> i32 {
    use std::io::BufRead;
    use std::string::{String, ToString};
    let mut link = std::boxed::Box::new(crate::link::Link::new());
    let mut timing: Vec<(String, String)> = Vec::new();
    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let line = line.trim_end_matches('\r');
        if let Some(rest) = line.strip_prefix("timing ") {
            let key = rest.splitn(3, ' ').take(2).collect::<Vec<_>>().join(" ");
            match timing.iter_mut().find(|(k, _)| *k == key) {
                Some(entry) => entry.1 = line.to_string(),
                None => timing.push((key, line.to_string())),
            }
            if let Some(path) = timing_file {
                let text: String = timing.iter().map(|(_, l)| std::format!("{l}\n")).collect();
                if let Err(e) = std::fs::write(path, text) {
                    std::eprintln!("error: can't write the board's times to `{path}`: {e}");
                }
            }
            continue;
        }
        let Some(rest) = line.strip_prefix('#') else {
            emit(line);
            continue;
        };
        let Some((t, hex)) = rest.split_once(' ') else {
            continue;
        };
        let Ok(t) = t.parse::<i64>() else { continue };
        let bytes = hex.as_bytes();
        for pair in bytes.chunks(2) {
            let Some(b) = std::str::from_utf8(pair)
                .ok()
                .and_then(|h| u8::from_str_radix(h, 16).ok())
            else {
                break;
            };
            link.receive(b, t, "usb", program);
        }
    }
    let _ = std::io::stdout().flush();
    0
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
