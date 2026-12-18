//! `ThreadPerCore` executors on Linux (SPEC E.20): one process per core.
//!
//! Before any task starts, the program forks once for each core after the
//! first. Every process runs the same event loop. Core 0, the process the
//! program started as, runs every task; the others run only the tasks
//! marked `@executor(...)`, each with its own state, since nothing is
//! shared between cores. Sockets opened with `tcp.listen_reuse_port` let
//! Linux spread connections across them.
//!
//! Processes rather than threads: compiled code keeps a task's state, its
//! heaps and the runtime's own records in globals, and a process gives each
//! core its own copy of them without changing how they're reached. `par`
//! and `thread.scope` threads still share their process's globals.
//!
//! Core 0 looks after the others. When it stops for a signal, it passes
//! the signal on; when a fault stops it, it stops them with SIGTERM; when
//! its tasks end, it waits for theirs to end. If one of them exits with a
//! failure, it stops the rest, and the program exits with that code. Each
//! of the others stops if core 0 dies.
//!
//! Channels between cores (`PerCore<Channel<...>>`, SPEC E.21) live in
//! memory every process shares, mapped before the fork: for each channel,
//! a record per core, with a lock word and the channel's buffer. Items are
//! plain data, copied in and out under the lock. A send to another core
//! writes to that core's `eventfd`, which its event loop watches, so a task
//! waiting there looks at the channel again.

use std::boxed::Box;
use std::sync::Mutex;
use std::vec::Vec;

use core::sync::atomic::{AtomicU32, Ordering};

use crate::abi::{CORES_ALL, Channel, Program, System, Task};

mod sys {
    pub const PR_SET_PDEATHSIG: i32 = 1;
    pub const SIGTERM: i32 = 15;
    pub const WNOHANG: i32 = 1;
    pub const PROT_READ: i32 = 1;
    pub const PROT_WRITE: i32 = 2;
    pub const MAP_SHARED: i32 = 1;
    pub const MAP_ANONYMOUS: i32 = 0x20;
    pub const EFD_NONBLOCK: i32 = 0o4000;

    #[cfg(not(windows))]
    unsafe extern "C" {
        pub fn fork() -> i32;
        pub fn prctl(option: i32, arg2: u64, arg3: u64, arg4: u64, arg5: u64) -> i32;
        pub fn getppid() -> i32;
        pub fn kill(pid: i32, sig: i32) -> i32;
        pub fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
        pub fn _exit(code: i32) -> !;
        pub fn mmap(addr: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut u8;
        pub fn eventfd(initval: u32, flags: i32) -> i32;
        pub fn write(fd: i32, buf: *const core::ffi::c_void, count: usize) -> isize;
    }
    // Windows (WINDOWS.md, sitting W1): every call fails, and the code around it copes: the loop sleeps between releases instead of waiting on these, and stays on one core.
    #[cfg(windows)]
    #[allow(clippy::missing_safety_doc, unused_variables)]
    mod win {
        pub unsafe fn fork() -> i32 {
            -1
        }
        pub unsafe fn prctl(option: i32, arg2: u64, arg3: u64, arg4: u64, arg5: u64) -> i32 {
            -1
        }
        pub unsafe fn getppid() -> i32 {
            -1
        }
        pub unsafe fn kill(pid: i32, sig: i32) -> i32 {
            -1
        }
        pub unsafe fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32 {
            -1
        }
        pub unsafe fn _exit(code: i32) -> ! {
            std::process::exit(code)
        }
        pub unsafe fn mmap(addr: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut u8 {
            core::ptr::null_mut::<u8>().wrapping_sub(1)
        }
        pub unsafe fn eventfd(initval: u32, flags: i32) -> i32 {
            -1
        }
        pub unsafe fn write(fd: i32, buf: *const core::ffi::c_void, count: usize) -> isize {
            0
        }
    }
    #[cfg(windows)]
    pub use win::*;
}

/// This process's core: 0 for the process the program started as.
static CORE: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

/// Core 0's record of the other cores' processes that haven't been waited
/// for, and the first failure among those that have.
static CHILDREN: Mutex<(Vec<i32>, i32)> = Mutex::new((Vec::new(), 0));

/// How many cores the program runs on.
static COUNT: AtomicU32 = AtomicU32::new(1);

/// One core's copy of a channel between cores, in shared memory: its
/// buffer follows.
#[repr(C)]
struct Shared {
    lock: AtomicU32,
    /// The core that receives from it.
    core: u32,
    ch: Channel,
}

/// Each `PerCore` channel's shared records: (its template's address, the
/// first record's address, the distance between records).
static CHANNELS: Mutex<Vec<(usize, usize, usize)>> = Mutex::new(Vec::new());

/// Each core's `eventfd`, made before the fork, so every core can wake
/// any other.
static WAKE: Mutex<Vec<i32>> = Mutex::new(Vec::new());

/// This process's core.
pub fn core() -> u32 {
    CORE.load(core::sync::atomic::Ordering::Relaxed)
}

/// How many cores the program runs on.
pub fn count() -> u32 {
    COUNT.load(Ordering::Relaxed)
}

/// This core's `eventfd`, for the loop to watch, when there are others.
// Not called on Windows until sockets and cores come (WINDOWS.md).
#[cfg_attr(windows, allow(dead_code))]
pub fn wake_fd() -> Option<i32> {
    WAKE.lock().unwrap().get(core() as usize).copied()
}

/// The shared memory for each `PerCore` channel of `system`, and the cores'
/// `eventfd`s, before the fork. False if Linux refuses.
fn share_channels(system: &System, n: u32) -> bool {
    let mut wake = WAKE.lock().unwrap();
    for _ in 0..n {
        let fd = unsafe { sys::eventfd(0, sys::EFD_NONBLOCK) };
        if fd < 0 {
            return false;
        }
        wake.push(fd);
    }
    let templates =
        unsafe { core::slice::from_raw_parts(system.core_channels, system.core_channel_count as usize) };
    let mut table = CHANNELS.lock().unwrap();
    // Reply slots are `replies.rs`'s.
    for t in templates
        .iter()
        .filter(|t| t.overflow != crate::replies::OVERFLOW_REPLIES)
    {
        let header = size_of::<Shared>().next_multiple_of(64);
        let stride = (header + (t.capacity * t.elem_size) as usize).next_multiple_of(64);
        let Some(base) = map_shared(stride * n as usize) else {
            return false;
        };
        for k in 0..n as usize {
            let record = unsafe { base.add(k * stride) };
            let shared = Shared {
                lock: AtomicU32::new(0),
                core: k as u32,
                ch: Channel {
                    name: t.name,
                    elem_size: t.elem_size,
                    capacity: t.capacity,
                    overflow: t.overflow,
                    buffer: unsafe { record.add(header) },
                    drop: None,
                    head: 0,
                    len: 0,
                },
            };
            unsafe { core::ptr::write(record.cast::<Shared>(), shared) };
        }
        table.push((t as *const Channel as usize, base as usize, stride));
    }
    true
}

/// Core `core`'s copy of the channel whose template is `template`, when
/// the program runs on several cores.
pub fn channel(template: *const Channel, core: u64) -> Option<*mut Channel> {
    let table = CHANNELS.lock().unwrap();
    let &(_, base, stride) = table.iter().find(|e| e.0 == template as usize)?;
    let record = (base + core as usize * stride) as *mut Shared;
    Some(unsafe { &raw mut (*record).ch })
}

/// The shared record holding `ch`, if it's a channel between cores.
fn shared(ch: *mut Channel) -> Option<&'static Shared> {
    let at = ch as usize;
    let table = CHANNELS.lock().unwrap();
    table
        .iter()
        .find(|&&(_, base, stride)| at >= base && at < base + stride * count() as usize)?;
    let offset = core::mem::offset_of!(Shared, ch);
    Some(unsafe { &*((at - offset) as *const Shared) })
}

/// Runs `f` on the channel with its record locked.
fn locked<R>(s: &Shared, ch: *mut Channel, f: impl FnOnce(&mut Channel) -> R) -> R {
    while s
        .lock
        .compare_exchange_weak(0, 1, Ordering::Acquire, Ordering::Relaxed)
        .is_err()
    {
        core::hint::spin_loop();
    }
    let r = f(unsafe { &mut *ch });
    s.lock.store(0, Ordering::Release);
    r
}

/// A send on a channel between cores (`try_` for `try_send`): 0 when the
/// item went in, 1 when it's full and refused. `None` for a channel that
/// isn't shared, which the caller sends on as usual.
pub fn send(ch: *mut Channel, value: *const u8, try_: bool) -> Option<u8> {
    let s = shared(ch)?;
    let r = locked(s, ch, |c| {
        if c.len == c.capacity {
            if try_ || c.overflow != crate::abi::OVERFLOW_DROP_OLDEST {
                return 1;
            }
            unsafe { crate::channel::drop_oldest(c) };
        }
        unsafe { crate::channel::push(c, value) };
        0
    });
    if r == 0 && s.core != core() {
        wake(s.core);
    }
    Some(r)
}

/// Wakes core `core`'s event loop, which looks at what its tasks wait for
/// again.
pub fn wake(core: u32) {
    let fd = WAKE.lock().unwrap().get(core as usize).copied();
    if let Some(fd) = fd {
        let one = 1u64.to_ne_bytes();
        unsafe { sys::write(fd, one.as_ptr().cast(), 8) };
    }
}

/// `len` bytes of zeroed memory that processes forked later share.
pub fn map_shared(len: usize) -> Option<*mut u8> {
    let p = unsafe {
        sys::mmap(
            core::ptr::null_mut(),
            len,
            sys::PROT_READ | sys::PROT_WRITE,
            sys::MAP_SHARED | sys::MAP_ANONYMOUS,
            -1,
            0,
        )
    };
    (p as isize != -1).then_some(p)
}

/// A receive on a channel between cores: whether an item was moved to
/// `out`. `None` for a channel that isn't shared.
pub fn recv(ch: *mut Channel, out: *mut u8) -> Option<bool> {
    let s = shared(ch)?;
    Some(locked(s, ch, |c| unsafe { crate::channel::pop(c, out) }))
}

/// Whether this process has other cores to look after.
// Not called on Windows until sockets and cores come (WINDOWS.md).
#[cfg_attr(windows, allow(dead_code))]
pub fn has_children() -> bool {
    !CHILDREN.lock().unwrap().0.is_empty()
}

/// How many cores the program's executor asks for: 1 without one.
fn cores_of(program: &Program) -> u32 {
    if program.system_count == 0 {
        return 1;
    }
    let system = unsafe { &*program.systems };
    // One core on Windows until processes replace `fork` (WINDOWS.md, W5).
    if cfg!(windows) {
        return 1;
    }
    match system.cores {
        0 => 1,
        CORES_ALL => std::thread::available_parallelism().map_or(1, |n| n.get() as u32),
        n => n,
    }
}

/// Forks the other cores, if the program has an executor, and gives the
/// program as this process runs it: on a core after the first, a copy of
/// its tables with only the tasks on every core.
///
/// # Safety
///
/// `program` is the program's table, and no other thread has started.
pub unsafe fn start(program: *const Program) -> *const Program {
    let p = unsafe { &*program };
    let n = cores_of(p);
    COUNT.store(n, Ordering::Relaxed);
    if n > 1
        && !(share_channels(unsafe { &*p.systems }, n) && crate::replies::share(unsafe { &*p.systems }, n))
    {
        std::eprintln!("error: Linux refused the memory or events for channels between cores");
        unsafe { sys::_exit(1) };
    }
    let mut children = Vec::new();
    let mut core = 0;
    for k in 1..n {
        let pid = unsafe { sys::fork() };
        if pid == 0 {
            core = k;
            children.clear();
            let parent_gone = unsafe {
                sys::prctl(sys::PR_SET_PDEATHSIG, sys::SIGTERM as u64, 0, 0, 0) != 0 || sys::getppid() == 1
            };
            if parent_gone {
                unsafe { sys::_exit(1) };
            }
            break;
        }
        if pid > 0 {
            children.push(pid);
        }
    }
    CORE.store(core, core::sync::atomic::Ordering::Relaxed);
    CHILDREN.lock().unwrap().0 = children;
    if core == 0 {
        return program;
    }
    // The other cores run the tasks on every core: the same records, in a
    // shorter table.
    let system = unsafe { &*p.systems };
    let all = unsafe { core::slice::from_raw_parts(system.tasks, system.task_count as usize) };
    let tasks: Vec<Task> = all
        .iter()
        .filter(|t| t.every_core != 0)
        .map(|t| unsafe { core::ptr::read(t) })
        .collect();
    let tasks = Box::leak(tasks.into_boxed_slice());
    let mut sys = unsafe { core::ptr::read(system) };
    sys.task_count = tasks.len() as u32;
    sys.tasks = tasks.as_ptr();
    let sys: &'static System = Box::leak(Box::new(sys));
    let mut copy = unsafe { core::ptr::read(p) };
    copy.systems = sys;
    copy.system_count = 1;
    Box::leak(Box::new(copy))
}

/// Takes the other cores that have exited. `Some(code)` when one failed:
/// the program should stop with that code.
pub fn reap() -> Option<i32> {
    let mut c = CHILDREN.lock().unwrap();
    let mut failed = None;
    c.0.retain(|&pid| {
        let mut status = 0;
        let r = unsafe { sys::waitpid(pid, &mut status, sys::WNOHANG) };
        if r == pid {
            let code = exit_code(status);
            if code != 0 && failed.is_none() {
                failed = Some(code);
            }
            false
        } else {
            r == 0
        }
    });
    if let Some(code) = failed
        && c.1 == 0
    {
        c.1 = code;
    }
    failed
}

/// The shell's exit code for a `waitpid` status.
fn exit_code(status: i32) -> i32 {
    if status & 0x7f == 0 {
        (status >> 8) & 0xff
    } else {
        128 + (status & 0x7f)
    }
}

/// Core 0's last step: sends `signal` to the other cores (none to let
/// them finish), waits for them, and gives the program's exit code:
/// `code`, or the first failure of another core if `code` is 0.
pub fn finish(code: i32, signal: Option<i32>) -> i32 {
    let (children, first) = {
        let mut c = CHILDREN.lock().unwrap();
        (core::mem::take(&mut c.0), c.1)
    };
    if let Some(sig) = signal {
        for &pid in &children {
            unsafe { sys::kill(pid, sig) };
        }
    }
    let mut failed = first;
    for pid in children {
        let mut status = 0;
        if unsafe { sys::waitpid(pid, &mut status, 0) } == pid {
            let c = exit_code(status);
            if c != 0 && failed == 0 {
                failed = c;
            }
        }
    }
    if code != 0 { code } else { failed }
}
