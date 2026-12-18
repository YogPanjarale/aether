//! The operating-system platform: native programs (`@profile(native)`)
//! running on Linux, on the real clock (feature `os`, built for the host
//! with `cargo build-os`).
//!
//! One thread runs the event loop ([`crate::events`]): it runs the tasks
//! released by now, then waits in `epoll_wait` until the next release
//! (a `timerfd`) or a signal (a `signalfd`, [`Waiter`]). Nothing preempts a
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
//!
//! SIGINT (Ctrl-C) and SIGTERM end the program between steps: the running
//! activation or poll finishes first. The program prints `[t] stopped by
//! SIGINT` and exits with 128 plus the signal's number, as a shell expects.
//! While a step runs the signals wait, so a long activation delays them
//! (its deadline still bounds it); SIGKILL and SIGQUIT (`Ctrl-\`) don't wait.

use core::fmt::Write as _;
use core::sync::atomic::Ordering;
use std::io::Write;
use std::string::String;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use std::vec::Vec;
use std::{eprintln, writeln};

use crate::abi::Program;
use crate::events::{self, Next};
use crate::fmt::{Line, duration};
use crate::net::os as net;

/// The Linux calls the loop needs (x86-64, glibc), declared here: the
/// runtime has no dependencies.
mod sys {
    pub const EPOLL_CLOEXEC: i32 = 0o2000000;
    pub const EPOLL_CTL_ADD: i32 = 1;
    pub const EPOLLIN: u32 = 1;
    pub const CLOCK_MONOTONIC: i32 = 1;
    pub const TFD_CLOEXEC: i32 = 0o2000000;
    pub const SFD_CLOEXEC: i32 = 0o2000000;
    pub const SIG_BLOCK: i32 = 0;
    pub const SIGINT: i32 = 2;
    pub const SIGTERM: i32 = 15;
    pub const SIGCHLD: i32 = 17;

    /// `struct epoll_event`, which is packed on x86-64.
    #[repr(C, packed)]
    #[derive(Clone, Copy)]
    pub struct EpollEvent {
        pub events: u32,
        pub data: u64,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct Timespec {
        pub sec: i64,
        pub nsec: i64,
    }

    #[repr(C)]
    pub struct Itimerspec {
        pub interval: Timespec,
        pub value: Timespec,
    }

    /// glibc's `sigset_t`.
    #[repr(C)]
    pub struct SigSet([u64; 16]);

    impl SigSet {
        pub const EMPTY: SigSet = SigSet([0; 16]);
    }

    #[cfg(not(windows))]
    unsafe extern "C" {
        pub fn epoll_create1(flags: i32) -> i32;
        pub fn epoll_ctl(epfd: i32, op: i32, fd: i32, event: *mut EpollEvent) -> i32;
        pub fn epoll_wait(epfd: i32, events: *mut EpollEvent, max: i32, timeout: i32) -> i32;
        pub fn timerfd_create(clock: i32, flags: i32) -> i32;
        pub fn timerfd_settime(fd: i32, flags: i32, new: *const Itimerspec, old: *mut Itimerspec) -> i32;
        pub fn signalfd(fd: i32, mask: *const SigSet, flags: i32) -> i32;
        pub fn sigaddset(set: *mut SigSet, signo: i32) -> i32;
        pub fn pthread_sigmask(how: i32, set: *const SigSet, old: *mut SigSet) -> i32;
        pub fn read(fd: i32, buf: *mut core::ffi::c_void, count: usize) -> isize;
    }
    // Windows (WINDOWS.md, sitting W1): every call fails, and the code around it copes: the loop sleeps between releases instead of waiting on these, and stays on one core.
    #[cfg(windows)]
    #[allow(clippy::missing_safety_doc, unused_variables)]
    mod win {
        use super::*;
        pub unsafe fn epoll_create1(flags: i32) -> i32 {
            -1
        }
        pub unsafe fn epoll_ctl(epfd: i32, op: i32, fd: i32, event: *mut EpollEvent) -> i32 {
            -1
        }
        pub unsafe fn epoll_wait(epfd: i32, events: *mut EpollEvent, max: i32, timeout: i32) -> i32 {
            -1
        }
        pub unsafe fn timerfd_create(clock: i32, flags: i32) -> i32 {
            -1
        }
        pub unsafe fn timerfd_settime(
            fd: i32,
            flags: i32,
            new: *const Itimerspec,
            old: *mut Itimerspec,
        ) -> i32 {
            -1
        }
        pub unsafe fn signalfd(fd: i32, mask: *const SigSet, flags: i32) -> i32 {
            -1
        }
        pub unsafe fn sigaddset(set: *mut SigSet, signo: i32) -> i32 {
            -1
        }
        pub unsafe fn pthread_sigmask(how: i32, set: *const SigSet, old: *mut SigSet) -> i32 {
            -1
        }
        pub unsafe fn read(fd: i32, buf: *mut core::ffi::c_void, count: usize) -> isize {
            -1
        }
    }
    #[cfg(windows)]
    pub use win::*;
}

/// What the loop waits on: an `epoll` instance watching a `timerfd`, for
/// the next release, a `signalfd`, for SIGINT and SIGTERM, and the sockets
/// `net.tcp` opens ([`crate::net`]), each under its key.
struct Waiter {
    epoll: i32,
    timer: i32,
    signals: i32,
}

/// Each watched descriptor's token in `epoll`.
const TIMER: u64 = 1;
const SIGNALS: u64 = 2;
/// This core's `eventfd`, when there are others ([`crate::cores`]).
const CORES: u64 = 3;

impl Waiter {
    /// Blocks SIGINT and SIGTERM, so that they arrive through the
    /// `signalfd`, and sets up the descriptors. `None` if Linux refuses.
    /// Core 0 of a program on several cores also takes SIGCHLD, to learn
    /// when another core ends ([`crate::cores`]).
    fn new() -> Option<Waiter> {
        let mut set = sys::SigSet::EMPTY;
        unsafe {
            sys::sigaddset(&mut set, sys::SIGINT);
            sys::sigaddset(&mut set, sys::SIGTERM);
            if crate::cores::has_children() {
                sys::sigaddset(&mut set, sys::SIGCHLD);
            }
            if sys::pthread_sigmask(sys::SIG_BLOCK, &set, core::ptr::null_mut()) != 0 {
                return None;
            }
            let epoll = sys::epoll_create1(sys::EPOLL_CLOEXEC);
            let timer = sys::timerfd_create(sys::CLOCK_MONOTONIC, sys::TFD_CLOEXEC);
            let signals = sys::signalfd(-1, &set, sys::SFD_CLOEXEC);
            if epoll < 0 || timer < 0 || signals < 0 {
                return None;
            }
            let mut watched = std::vec![(timer, TIMER), (signals, SIGNALS)];
            if let Some(fd) = crate::cores::wake_fd() {
                watched.push((fd, CORES));
            }
            for (fd, token) in watched {
                let mut e = sys::EpollEvent {
                    events: sys::EPOLLIN,
                    data: token,
                };
                if sys::epoll_ctl(epoll, sys::EPOLL_CTL_ADD, fd, &mut e) != 0 {
                    return None;
                }
            }
            net::EPOLL.store(epoll, Ordering::Relaxed);
            Some(Waiter {
                epoll,
                timer,
                signals,
            })
        }
    }

    /// Waits `ns` nanoseconds, or forever for `None`, unless a socket
    /// changes first (its key is signalled to the tasks waiting for it) or
    /// a signal comes (its number is returned). With no time to wait, it
    /// only takes what has already happened.
    fn wait(&self, ns: Option<i64>) -> Option<i32> {
        let now_only = ns.is_some_and(|ns| ns <= 0);
        let value = match ns {
            Some(_) if now_only => sys::Timespec { sec: 0, nsec: 0 },
            Some(ns) => sys::Timespec {
                sec: ns / 1_000_000_000,
                nsec: ns % 1_000_000_000,
            },
            // A zero time disarms the timer.
            None => sys::Timespec { sec: 0, nsec: 0 },
        };
        let spec = sys::Itimerspec {
            interval: sys::Timespec { sec: 0, nsec: 0 },
            value,
        };
        if !now_only {
            unsafe { sys::timerfd_settime(self.timer, 0, &spec, core::ptr::null_mut()) };
        }
        let mut events = [sys::EpollEvent { events: 0, data: 0 }; 16];
        let timeout = if now_only { 0 } else { -1 };
        loop {
            let n = unsafe { sys::epoll_wait(self.epoll, events.as_mut_ptr(), events.len() as i32, timeout) };
            if n < 0 {
                // Interrupted (by SIGQUIT's handler, say): wait again.
                continue;
            }
            let mut woken = false;
            for e in &events[..n as usize] {
                let token = e.data;
                if token == SIGNALS {
                    // `struct signalfd_siginfo` starts with the number.
                    let mut info = [0u8; 128];
                    if unsafe { sys::read(self.signals, info.as_mut_ptr().cast(), info.len()) } > 0 {
                        return Some(i32::from_ne_bytes([info[0], info[1], info[2], info[3]]));
                    }
                } else if token == CORES {
                    // Another core sent to one of this core's channels.
                    let mut count = [0u8; 8];
                    if let Some(fd) = crate::cores::wake_fd() {
                        unsafe { sys::read(fd, count.as_mut_ptr().cast(), 8) };
                    }
                    woken = true;
                } else if token == TIMER {
                    let mut expirations = [0u8; 8];
                    unsafe { sys::read(self.timer, expirations.as_mut_ptr().cast(), 8) };
                    woken = true;
                } else {
                    events::signal(token as u32);
                    woken = true;
                }
            }
            if woken || now_only {
                return None;
            }
        }
    }
}

/// `[t] stopped by SIGINT`, and the exit code for the signal. The line is
/// core 0's alone: the other cores stop quietly.
fn stopped_by(signo: i32) -> i32 {
    if crate::cores::core() > 0 {
        return 128 + signo;
    }
    let name = match signo {
        sys::SIGINT => "SIGINT",
        sys::SIGTERM => "SIGTERM",
        _ => "a signal",
    };
    let mut line = Line::new();
    let _ = line.write_str("[");
    duration(&mut line, events::now());
    let _ = write!(line, "] stopped by {name}");
    emit(line.as_str());
    128 + signo
}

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
    // One process per core, for a `ThreadPerCore` executor (SPEC E.20).
    let program = unsafe { crate::cores::start(program) };
    // Without it (Linux refusing), the loop sleeps instead, and signals
    // act as they do by default.
    let waiter = Waiter::new();
    if !unsafe { events::start(program) } {
        return crate::cores::finish(1, Some(sys::SIGTERM));
    }
    loop {
        if until.is_some_and(|end| events::now() >= end) {
            return crate::cores::finish(0, None);
        }
        let wait = match events::step() {
            Next::Stopped => return crate::cores::finish(1, Some(sys::SIGTERM)),
            // Nothing scheduled, but an open socket, or another core's
            // message, can still wake a task.
            Next::Idle
                if waiter.is_some()
                    && (net::OPEN.load(Ordering::Relaxed) > 0
                        || (crate::cores::count() > 1 && events::waits_on_channel())) =>
            {
                None
            }
            Next::Idle => return crate::cores::finish(0, None),
            Next::In(ns) => Some(ns),
        };
        let wait = match (wait, until) {
            (Some(w), Some(end)) => Some(w.min(end - events::now())),
            (None, Some(end)) => Some(end - events::now()),
            (w, None) => w,
        };
        match &waiter {
            Some(w) => {
                match w.wait(wait) {
                    // Another core ended: stop if it failed.
                    Some(sys::SIGCHLD) => {
                        if let Some(code) = crate::cores::reap() {
                            return crate::cores::finish(code, Some(sys::SIGTERM));
                        }
                    }
                    Some(signo) => return crate::cores::finish(stopped_by(signo), Some(signo)),
                    None => {}
                }
            }
            None => {
                if let Some(ns) = wait.filter(|&ns| ns > 0) {
                    std::thread::sleep(Duration::from_nanos(ns as u64));
                }
            }
        }
    }
}
