//! Tasks started while the program runs, by `TaskGroup.spawn` (SPEC E.19),
//! on Linux.
//!
//! A spawned task is a call of an async function: its frame, which comes
//! from the system allocator when it's spawned and goes back when it ends,
//! and the function's poll, `i8 f(ptr frame)`, which compiled code uses
//! for awaited calls too. The event loop ([`crate::events`]) polls spawned
//! tasks when no declared task is released, in the order they became
//! ready. They wait as async tasks do ([`crate::Wait`]): for a time, a
//! message, or a signal from `epoll`.
//!
//! A group, as compiled code holds it, is a pointer to its [`Group`], null
//! until its first spawn. The record lives as long as the program, so a
//! task still running when its group's owner restarts (and gets a new,
//! empty group) can still say it has ended.

use alloc::boxed::Box;
use alloc::collections::{BTreeSet, VecDeque};
use alloc::vec::Vec;
use core::alloc::Layout;
use core::cell::UnsafeCell;

use crate::abi::{self, Task};
use crate::events::{self, Run};
use crate::{Wait, emit, state};

/// How many tasks of one group are running.
pub struct Group {
    live: u64,
}

struct Child {
    poll: unsafe extern "C" fn(*mut u8) -> u8,
    frame: *mut u8,
    layout: Layout,
    group: *mut Group,
    /// The task that spawned it: its name is on the child's log lines and
    /// faults, and its `on fault` decides whether a fault stops the program.
    owner: *const Task,
    run: Run,
    /// As [`events`]' `fired`: the signal that woke it, and how many times
    /// it came before the task took them.
    fired: (u32, u32),
    /// The key it's listed under in `by_signal`, 0 for none.
    listed: u32,
}

struct Spawned {
    children: Vec<Option<Child>>,
    free: Vec<usize>,
    /// Children to poll, in the order they became ready.
    ready: VecDeque<usize>,
    /// (key, child) for each child whose last wait was for a signal, so
    /// that a signal finds its waiters without looking at every child.
    by_signal: BTreeSet<(u32, usize)>,
    /// The child being polled.
    current: Option<usize>,
    /// How many children wait for a time or a message, which [`run`] looks
    /// for each step; a server's children wait only for sockets.
    timed: usize,
}

struct Shared(UnsafeCell<Spawned>);

// One thread runs the loop and every task.
unsafe impl Sync for Shared {}

static SPAWNED: Shared = Shared(UnsafeCell::new(Spawned {
    children: Vec::new(),
    free: Vec::new(),
    ready: VecDeque::new(),
    by_signal: BTreeSet::new(),
    current: None,
    timed: 0,
}));

#[allow(clippy::mut_from_ref)]
fn spawned() -> &'static mut Spawned {
    unsafe { &mut *SPAWNED.0.get() }
}

/// A frame for a new task of `*group`, which may have `capacity` running:
/// zeroed, for compiled code to start the call in, and polled from the
/// next step on. Null when the group is full, or memory is.
///
/// # Safety
///
/// `group` points to a group as compiled code holds it, `poll` is the
/// poll of an async function whose frame has `size` and `align`, and the
/// caller starts the call in the frame before the loop runs again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_group_spawn(
    group: *mut *mut Group,
    capacity: u64,
    poll: unsafe extern "C" fn(*mut u8) -> u8,
    size: u64,
    align: u64,
) -> *mut u8 {
    let g = unsafe { &mut *group };
    if g.is_null() {
        *g = Box::into_raw(Box::new(Group { live: 0 }));
    }
    if unsafe { (**g).live } >= capacity {
        return core::ptr::null_mut();
    }
    let Ok(layout) = Layout::from_size_align(size.max(1) as usize, align.max(1) as usize) else {
        return core::ptr::null_mut();
    };
    let frame = unsafe { alloc::alloc::alloc_zeroed(layout) };
    if frame.is_null() {
        return frame;
    }
    unsafe { (**g).live += 1 };
    let sp = spawned();
    let child = Child {
        poll,
        frame,
        layout,
        group: *g,
        owner: unsafe { state() }.task,
        run: Run::Ready,
        fired: (0, 0),
        listed: 0,
    };
    let i = match sp.free.pop() {
        Some(i) => {
            sp.children[i] = Some(child);
            i
        }
        None => {
            sp.children.push(Some(child));
            sp.children.len() - 1
        }
    };
    sp.ready.push_back(i);
    frame
}

/// How many of a group's tasks are running.
///
/// # Safety
///
/// As [`aether_rt_group_spawn`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_group_len(group: *const *mut Group) -> u64 {
    let g = unsafe { *group };
    if g.is_null() { 0 } else { unsafe { (*g).live } }
}

/// What [`run`] did.
pub(crate) enum Ran {
    /// It polled at least one child.
    Some,
    /// No child was ready.
    None,
    /// A fault stops the program.
    Stop,
}

/// Whether a child waiting on `w` waits for a time or a message.
fn timed(w: &Wait) -> bool {
    w.until.is_some() || !w.channel.is_null()
}

/// Polls the children ready at time `t`: those that were, and those whose
/// time or message has come.
pub(crate) fn run(t: i64) -> Ran {
    let sp = spawned();
    if sp.timed > 0 {
        for (i, c) in sp.children.iter_mut().enumerate() {
            if let Some(c) = c
                && let Run::Waiting(w) = c.run
                && timed(&w)
                && events::wake(c.run, t).is_some_and(|at| at <= t)
            {
                c.run = Run::Ready;
                sp.ready.push_back(i);
                sp.timed -= 1;
            }
        }
    }
    if sp.ready.is_empty() {
        return Ran::None;
    }
    // Those ready now; a child readied while these run waits for the next
    // round, so the declared tasks get their turn in between.
    for _ in 0..spawned().ready.len() {
        let Some(i) = spawned().ready.pop_front() else {
            break;
        };
        if !poll(i) {
            return Ran::Stop;
        }
    }
    Ran::Some
}

/// Polls child `i`. False when the program must stop.
fn poll(i: usize) -> bool {
    let sp = spawned();
    let Some(c) = sp.children[i].as_mut() else {
        return true;
    };
    if !matches!(c.run, Run::Ready) {
        return true;
    }
    if c.listed != 0 {
        sp.by_signal.remove(&(c.listed, i));
        c.listed = 0;
    }
    let (poll, frame, owner) = (c.poll, c.frame, c.owner);
    events::enter(unsafe { &*owner });
    unsafe { state() }.wait = Wait::NONE;
    sp.current = Some(i);
    let r = unsafe { poll(frame) };
    let sp = spawned();
    sp.current = None;
    match r {
        abi::POLL_PENDING => {
            let w = unsafe { state() }.wait;
            if w.until.is_none() && w.channel.is_null() && w.signal == 0 {
                emit("internal error: a spawned task suspended without waiting for anything");
                return false;
            }
            let c = sp.children[i].as_mut().expect("polled");
            c.run = Run::Waiting(w);
            if timed(&w) {
                sp.timed += 1;
            }
            if w.signal != 0 {
                sp.by_signal.insert((w.signal, i));
                c.listed = w.signal;
            }
            true
        }
        abi::POLL_READY => {
            end(i);
            true
        }
        _ => {
            let owner = unsafe { &*owner };
            let stop = owner.on_fault != abi::ON_FAULT_RESTART && owner.on_fault != abi::ON_FAULT_IGNORE;
            if stop {
                events::report(owner, "in a spawned task, no handler; stopping");
                return false;
            }
            events::report(owner, "in a spawned task, which ends");
            end(i);
            true
        }
    }
}

/// Child `i` has ended: its frame goes back and its group counts one less.
fn end(i: usize) {
    let sp = spawned();
    if let Some(c) = sp.children[i].take() {
        sp.by_signal.remove(&(c.listed, i));
        unsafe {
            alloc::alloc::dealloc(c.frame, c.layout);
            (*c.group).live -= 1;
        }
        sp.free.push(i);
    }
}

/// `key` is signalled: each child waiting for it is polled at the next
/// step, and a child already woken by it counts it (as in [`events`]).
pub(crate) fn signal(key: u32) {
    let sp = spawned();
    let waiting: Vec<usize> = sp
        .by_signal
        .range((key, 0)..(key, usize::MAX))
        .map(|&(_, i)| i)
        .collect();
    for i in waiting {
        let Some(c) = sp.children[i].as_mut() else {
            continue;
        };
        match c.run {
            Run::Waiting(w) if w.signal == key => {
                c.fired = (key, 1);
                c.run = Run::Ready;
                sp.ready.push_back(i);
                if timed(&w) {
                    sp.timed -= 1;
                }
            }
            Run::Ready if c.fired.0 == key => c.fired.1 += 1,
            _ => {}
        }
    }
}

/// One try of `io_event(key).await` in the child being polled, as
/// [`events`]' `aether_rt_wait_signal`; `None` when no child is.
pub(crate) fn wait_signal(key: u32) -> Option<u8> {
    let sp = spawned();
    let c = sp.children[sp.current?].as_mut()?;
    Some(match c.fired {
        (k, n) if k == key && key != 0 && n > 0 => {
            c.fired = (k, n - 1);
            1
        }
        (k, _) => {
            if k != key {
                c.fired = (0, 0);
            }
            unsafe { state() }.wait.signal = key;
            0
        }
    })
}

/// Whether a child waits for a message.
pub(crate) fn waits_on_channel() -> bool {
    spawned()
        .children
        .iter()
        .flatten()
        .any(|c| matches!(c.run, Run::Waiting(w) if !w.channel.is_null()))
}

/// When a child is to be polled next: now if one is ready, else the
/// earliest time one waits for.
pub(crate) fn next_wake(t: i64) -> Option<i64> {
    let sp = spawned();
    if !sp.ready.is_empty() {
        return Some(t);
    }
    if sp.timed == 0 {
        return None;
    }
    sp.children
        .iter()
        .flatten()
        .filter_map(|c| events::wake(c.run, t))
        .min()
}
