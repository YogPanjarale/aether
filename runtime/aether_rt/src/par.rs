//! `par for` and `par { }` (SPEC E.16): compiled code passes the body as a
//! function of an environment and an index, and [`aether_rt_par`] runs it
//! once for each index. `thread.scope` (SPEC F.11) queues the threads its
//! closure spawns, then runs them the same way.
//!
//! In the simulator and on Linux the indices are shared out between scoped
//! threads, one per core at most: the call returns when every thread has
//! finished, so the body may borrow the caller's locals. Elsewhere (a web
//! page, the board) the indices run in turn on the caller's thread.
//!
//! The front end only lets a body read shared values, write what no other
//! index touches, compute, log and raise. So the runtime state workers can
//! reach is small, and each part is made safe for them here:
//!
//! - a fault a worker raises is kept by that worker (see [`caught`]), and
//!   the one with the lowest index is raised in the caller when all are
//!   done;
//! - log lines take a lock (see [`lock_line`]);
//! - loop ticks in a worker neither preempt nor time out (see
//!   [`in_worker`]): the caller checks its deadline at its next tick.

/// The body: `(env, index) -> raised`.
pub type Body = unsafe extern "C" fn(*mut u8, u64) -> bool;

#[cfg(any(feature = "sim", feature = "os"))]
mod threads {
    use core::cell::Cell;
    use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::Mutex;

    use super::Body;

    std::thread_local! {
        /// Set while this thread runs a body: the fault it raised, if any.
        static WORKER: Cell<Option<Option<(u32, u32)>>> = const { Cell::new(None) };
    }

    /// The environment, shared by the workers. The front end makes sure
    /// they only read what others may also read, and write disjoint parts.
    #[derive(Clone, Copy)]
    struct Env(*mut u8);
    unsafe impl Send for Env {}
    unsafe impl Sync for Env {}

    impl Env {
        /// Through a method, so closures capture the whole `Env` rather
        /// than its pointer, which isn't `Send`.
        fn get(self) -> *mut u8 {
            self.0
        }
    }

    pub fn in_worker() -> bool {
        WORKER.with(|w| w.get().is_some())
    }

    /// In a worker: keeps the fault for [`run`], and returns true.
    pub fn caught(kind: u32, variant: u32) -> bool {
        WORKER.with(|w| match w.get() {
            Some(_) => {
                w.set(Some(Some((kind, variant))));
                true
            }
            None => false,
        })
    }

    static LINE: AtomicBool = AtomicBool::new(false);

    pub fn lock_line() {
        while LINE
            .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            core::hint::spin_loop();
        }
    }

    pub fn unlock_line() {
        LINE.store(false, Ordering::Release);
    }

    /// Runs indices `0..n` on up to one thread per core, the caller's
    /// included; returns the fault of the lowest index that raised one.
    pub fn run(n: u64, body: Body, env: *mut u8) -> Option<(u32, u32)> {
        let env = Env(env);
        let cores = std::thread::available_parallelism().map_or(1, |c| c.get() as u64);
        let workers = n.min(cores).max(1);
        let next = AtomicU64::new(0);
        let first: Mutex<Option<(u64, (u32, u32))>> = Mutex::new(None);
        let work = || {
            let outer = WORKER.with(|w| w.replace(Some(None)));
            loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= n {
                    break;
                }
                if unsafe { body(env.get(), i) } {
                    let fault = WORKER.with(|w| w.replace(Some(None))).flatten();
                    let mut first = first.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(f) = fault
                        && first.is_none_or(|(j, _)| i < j)
                    {
                        *first = Some((i, f));
                    }
                }
            }
            WORKER.with(|w| w.set(outer));
        };
        std::thread::scope(|s| {
            for _ in 1..workers {
                s.spawn(work);
            }
            work();
        });
        first
            .into_inner()
            .unwrap_or_else(|e| e.into_inner())
            .map(|(_, f)| f)
    }
}

#[cfg(any(feature = "sim", feature = "os"))]
pub use threads::{caught, in_worker, lock_line, unlock_line};

/// Runs `body(env, i)` for each `i` in `0..n` and returns 1, with the fault
/// recorded, if any of them raised one: the one with the lowest index. All
/// the indices run either way.
///
/// # Safety
///
/// Called by compiled code: `body` is a `par` body and `env` its
/// environment.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_par(n: u64, body: Body, env: *mut u8) -> u8 {
    #[cfg(any(feature = "sim", feature = "os"))]
    let fault = threads::run(n, body, env);
    #[cfg(not(any(feature = "sim", feature = "os")))]
    let fault = {
        let mut first = None;
        for i in 0..n {
            if unsafe { body(env, i) } && first.is_none() {
                first = unsafe { crate::state() }.raised;
            }
        }
        first
    };
    match fault {
        Some(f) => {
            unsafe { crate::state() }.raised = Some(f);
            1
        }
        None => 0,
    }
}

/// The closure of `thread.scope` (SPEC F.11): `(env, scope) -> raised`.
#[cfg(any(feature = "sim", feature = "os"))]
pub type ScopeBody = unsafe extern "C" fn(*mut u8, usize) -> bool;

/// A spawned closure: `env -> raised`.
#[cfg(any(feature = "sim", feature = "os"))]
pub type Spawned = unsafe extern "C" fn(*mut u8) -> bool;

/// The threads a scope's closure spawned, each with a copy of its
/// environment.
#[cfg(any(feature = "sim", feature = "os"))]
struct Scope {
    spawned: std::vec::Vec<(Spawned, std::vec::Vec<u128>)>,
}

/// Runs spawned thread `i` of the scope at `env`, for [`aether_rt_par`].
#[cfg(any(feature = "sim", feature = "os"))]
unsafe extern "C" fn spawned(env: *mut u8, i: u64) -> bool {
    let scope = unsafe { &*(env as *const Scope) };
    let (f, copy) = &scope.spawned[i as usize];
    unsafe { f(copy.as_ptr() as *mut u8) }
}

/// `thread.scope(f)`: calls `f` with a handle to a new scope, then runs the
/// threads it spawned, as [`aether_rt_par`] runs indices, and returns when
/// they have all finished. Returns 1, with the fault recorded, if `f` raised
/// (the threads it spawned don't run then) or any thread did (the one
/// spawned first).
///
/// # Safety
///
/// Called by compiled code: `body` is the scope's closure and `env` its
/// environment.
#[cfg(any(feature = "sim", feature = "os"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_scope(body: ScopeBody, env: *mut u8) -> u8 {
    let mut scope = Scope {
        spawned: std::vec::Vec::new(),
    };
    if unsafe { body(env, &mut scope as *mut Scope as usize) } {
        return 1;
    }
    let n = scope.spawned.len() as u64;
    if n == 0 {
        return 0;
    }
    unsafe { aether_rt_par(n, spawned, &mut scope as *mut Scope as *mut u8) }
}

/// `s.spawn(f)`: queues `f` in the scope, with a copy of the `size` bytes
/// of its environment at `env` (null when it has none).
///
/// # Safety
///
/// Called by compiled code, from the scope's closure: `scope` is the handle
/// it was given.
#[cfg(any(feature = "sim", feature = "os"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_spawn(scope: usize, f: Spawned, env: *const u8, size: u64) {
    let scope = unsafe { &mut *(scope as *mut Scope) };
    let mut copy = std::vec![0u128; (size as usize).div_ceil(16).max(1)];
    if !env.is_null() && size > 0 {
        unsafe { core::ptr::copy_nonoverlapping(env, copy.as_mut_ptr() as *mut u8, size as usize) };
    }
    scope.spawned.push((f, copy));
}

#[cfg(all(test, feature = "sim"))]
mod tests {
    use core::sync::atomic::{AtomicU64, Ordering};

    use super::*;

    unsafe extern "C" fn add(env: *mut u8, i: u64) -> bool {
        let sum = unsafe { &*(env as *const AtomicU64) };
        sum.fetch_add(i, Ordering::Relaxed);
        false
    }

    unsafe extern "C" fn odd_raises(_: *mut u8, i: u64) -> bool {
        if i % 2 == 1 {
            unsafe { crate::aether_rt_raise(7, i as u32, core::ptr::null(), 0) };
            return true;
        }
        false
    }

    #[test]
    fn runs_every_index_once() {
        let sum = AtomicU64::new(0);
        let raised = unsafe { aether_rt_par(1000, add, &sum as *const _ as *mut u8) };
        assert_eq!(raised, 0);
        assert_eq!(sum.load(Ordering::Relaxed), 999 * 1000 / 2);
    }

    unsafe extern "C" fn add_copy(env: *mut u8) -> bool {
        let (sum, n) = unsafe { *(env as *const (*const AtomicU64, u64)) };
        unsafe { &*sum }.fetch_add(n, Ordering::Relaxed);
        false
    }

    unsafe extern "C" fn spawn_four(env: *mut u8, scope: usize) -> bool {
        for n in 1..=4u64 {
            let e = (env as *const AtomicU64, n);
            unsafe { aether_rt_spawn(scope, add_copy, &e as *const _ as *const u8, 16) };
        }
        false
    }

    #[test]
    fn a_scope_runs_what_it_spawned_with_copies() {
        let sum = AtomicU64::new(0);
        let raised = unsafe { aether_rt_scope(spawn_four, &sum as *const _ as *mut u8) };
        assert_eq!(raised, 0);
        assert_eq!(sum.load(Ordering::Relaxed), 10);
    }

    #[test]
    fn keeps_the_lowest_fault() {
        let raised = unsafe { aether_rt_par(64, odd_raises, core::ptr::null_mut()) };
        assert_eq!(raised, 1);
        assert_eq!(unsafe { crate::state() }.raised, Some((7, 1)));
        assert!(!in_worker());
    }
}
