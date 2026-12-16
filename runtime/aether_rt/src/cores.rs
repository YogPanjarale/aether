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

use std::boxed::Box;
use std::sync::Mutex;
use std::vec::Vec;

use crate::abi::{CORES_ALL, Program, System, Task};

mod sys {
    pub const PR_SET_PDEATHSIG: i32 = 1;
    pub const SIGTERM: i32 = 15;
    pub const WNOHANG: i32 = 1;

    unsafe extern "C" {
        pub fn fork() -> i32;
        pub fn prctl(option: i32, arg2: u64, arg3: u64, arg4: u64, arg5: u64) -> i32;
        pub fn getppid() -> i32;
        pub fn kill(pid: i32, sig: i32) -> i32;
        pub fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
        pub fn _exit(code: i32) -> !;
    }
}

/// This process's core: 0 for the process the program started as.
static CORE: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

/// Core 0's record of the other cores' processes that haven't been waited
/// for, and the first failure among those that have.
static CHILDREN: Mutex<(Vec<i32>, i32)> = Mutex::new((Vec::new(), 0));

/// This process's core.
pub fn core() -> u32 {
    CORE.load(core::sync::atomic::Ordering::Relaxed)
}

/// Whether this process has other cores to look after.
pub fn has_children() -> bool {
    !CHILDREN.lock().unwrap().0.is_empty()
}

/// How many cores the program's executor asks for: 1 without one.
fn cores_of(program: &Program) -> u32 {
    if program.system_count == 0 {
        return 1;
    }
    let system = unsafe { &*program.systems };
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
