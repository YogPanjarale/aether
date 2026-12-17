//! Reply slots (SPEC E.22): `PerCore<Replies<T, slots = N>>`.
//!
//! A task reserves one of its core's slots and gets a ticket, a `UInt64`
//! naming the core, the slot and the slot's generation. It sends the ticket
//! with a request, perhaps to another core; whoever handles the request
//! answers the ticket, and the task waits on it. Each slot is a channel of
//! one item, so a task waits on it as on any channel, and the event loop's
//! check of a channel's length wakes it.
//!
//! On several cores the slots live in memory every process shares, mapped
//! before the fork, as the channels between cores do ([`crate::cores`]).
//! With one core, as on the simulator, they are this process's memory,
//! made on first use.

extern crate alloc;
extern crate std;

use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

use crate::abi::Channel;
#[cfg(feature = "os")]
use crate::abi::System;

/// The `overflow` of a reply slots template in the system record.
#[cfg(feature = "os")]
pub const OVERFLOW_REPLIES: u8 = 3;

/// One slot; the answer's room follows it.
#[repr(C)]
struct Slot {
    lock: AtomicU32,
    /// Counts the slot's reservations, so a ticket for an earlier one is
    /// refused; from 1, so no ticket is 0.
    generation: AtomicU32,
    /// Whether a ticket for it is out.
    used: AtomicU32,
    ch: Channel,
}

/// The slots of one `Replies`: `cores` runs of `slots` slots, `stride`
/// bytes apart.
struct Region {
    template: usize,
    base: usize,
    stride: usize,
    slots: u32,
    cores: u32,
    /// Where this core's next search for a free slot starts. Each process
    /// has its own copy after the fork.
    next: u32,
}

static REGIONS: Mutex<Vec<Region>> = Mutex::new(Vec::new());

/// Bits of a ticket: the slot, then the generation, then the core.
const SLOT_BITS: u32 = 24;
const GEN_BITS: u32 = 24;
const GEN_MASK: u32 = (1 << GEN_BITS) - 1;

fn this_core() -> u32 {
    #[cfg(feature = "os")]
    return crate::cores::core();
    #[cfg(not(feature = "os"))]
    0
}

/// Room for `t`'s slots on `cores` cores, set up, or null: `shared` for
/// memory the processes forked later share.
fn make(t: &Channel, cores: u32, shared: bool) -> Option<Region> {
    let header = size_of::<Slot>().next_multiple_of(16);
    let stride = (header + t.elem_size as usize).next_multiple_of(64);
    let slots = t.capacity as u32;
    let len = stride * slots as usize * cores as usize;
    let base: *mut u8 = if shared {
        map_shared(len)?
    } else {
        let layout = core::alloc::Layout::from_size_align(len.max(64), 64).ok()?;
        let p = unsafe { alloc::alloc::alloc_zeroed(layout) };
        if p.is_null() {
            return None;
        }
        p
    };
    for i in 0..slots as usize * cores as usize {
        let at = unsafe { base.add(i * stride) };
        let slot = Slot {
            lock: AtomicU32::new(0),
            generation: AtomicU32::new(0),
            used: AtomicU32::new(0),
            ch: Channel {
                name: t.name,
                elem_size: t.elem_size,
                capacity: 1,
                overflow: crate::abi::OVERFLOW_REJECT,
                buffer: unsafe { at.add(header) },
                drop: None,
                head: 0,
                len: 0,
            },
        };
        unsafe { core::ptr::write(at.cast::<Slot>(), slot) };
    }
    Some(Region {
        template: t as *const Channel as usize,
        base: base as usize,
        stride,
        slots,
        cores,
        next: 0,
    })
}

#[cfg(feature = "os")]
fn map_shared(len: usize) -> Option<*mut u8> {
    crate::cores::map_shared(len)
}

#[cfg(not(feature = "os"))]
fn map_shared(_: usize) -> Option<*mut u8> {
    None
}

/// The shared slots of each `Replies` of `system`, before the fork to
/// `cores` processes. False if Linux refuses the memory.
#[cfg(feature = "os")]
pub fn share(system: &System, cores: u32) -> bool {
    let templates =
        unsafe { core::slice::from_raw_parts(system.core_channels, system.core_channel_count as usize) };
    let mut regions = REGIONS.lock().unwrap();
    for t in templates.iter().filter(|t| t.overflow == OVERFLOW_REPLIES) {
        match make(t, cores, true) {
            Some(r) => regions.push(r),
            None => return false,
        }
    }
    true
}

/// Runs `f` on the region of `template`, made now if this is its first use
/// on one core.
fn with<R>(template: *const Channel, f: impl FnOnce(&mut Region) -> R) -> Option<R> {
    let mut regions = REGIONS.lock().unwrap();
    let i = match regions.iter().position(|r| r.template == template as usize) {
        Some(i) => i,
        None => {
            regions.push(make(unsafe { &*template }, 1, false)?);
            regions.len() - 1
        }
    };
    Some(f(&mut regions[i]))
}

impl Region {
    fn slot(&self, core: u32, i: u32) -> *mut Slot {
        let at = self.base + (core as usize * self.slots as usize + i as usize) * self.stride;
        at as *mut Slot
    }

    /// The slot a ticket names, and the generation in it, if it names one.
    fn find(&self, ticket: u64) -> Option<(u32, *mut Slot, u32)> {
        let core = (ticket >> (SLOT_BITS + GEN_BITS)) as u32;
        let generation = (ticket >> SLOT_BITS) as u32 & GEN_MASK;
        let i = (ticket & ((1 << SLOT_BITS) - 1)) as u32;
        (core < self.cores && i < self.slots).then(|| (core, self.slot(core, i), generation))
    }
}

/// A slot's lock, generation and use, borrowed apart from its channel.
fn fields(s: *mut Slot) -> (&'static AtomicU32, &'static AtomicU32, &'static AtomicU32) {
    unsafe { (&(*s).lock, &(*s).generation, &(*s).used) }
}

/// Runs `f` on the slot's channel with the slot locked.
fn locked<R>(s: *mut Slot, f: impl FnOnce(&mut Channel) -> R) -> R {
    let (lock, ..) = fields(s);
    while lock
        .compare_exchange_weak(0, 1, Ordering::Acquire, Ordering::Relaxed)
        .is_err()
    {
        core::hint::spin_loop();
    }
    let r = f(unsafe { &mut (*s).ch });
    lock.store(0, Ordering::Release);
    r
}

/// `answers.reserve()`: a ticket for a free slot of this core's, or 0 when
/// every one is out.
pub fn reserve(template: *const Channel) -> u64 {
    let core = this_core();
    with(template, |r| {
        for k in 0..r.slots {
            let i = (r.next + k) % r.slots;
            let s = r.slot(core, i);
            let (_, generations, used) = fields(s);
            if used.load(Ordering::Acquire) != 0 {
                continue;
            }
            let generation = locked(s, |c| {
                c.len = 0;
                c.head = 0;
                let g = generations.load(Ordering::Relaxed) % GEN_MASK + 1;
                generations.store(g, Ordering::Relaxed);
                used.store(1, Ordering::Release);
                g
            });
            r.next = (i + 1) % r.slots;
            return (u64::from(core) << (SLOT_BITS + GEN_BITS))
                | (u64::from(generation) << SLOT_BITS)
                | u64::from(i);
        }
        0
    })
    .unwrap_or(0)
}

/// `answers.answer(ticket, value)`: whether the answer went in. Not for a
/// ticket that names no slot, or whose slot was answered, waited on or
/// reserved again since.
pub fn answer(template: *const Channel, ticket: u64, value: *const u8) -> bool {
    let Some(Some((core, s, generation))) = with(template, |r| r.find(ticket)) else {
        return false;
    };
    let (_, generations, used) = fields(s);
    let ok = locked(s, |c| {
        let fresh = used.load(Ordering::Relaxed) != 0
            && generations.load(Ordering::Relaxed) == generation
            && c.len == 0;
        if fresh {
            unsafe { crate::channel::push(c, value) };
        }
        fresh
    });
    #[cfg(feature = "os")]
    if ok && core != this_core() {
        crate::cores::wake(core);
    }
    #[cfg(not(feature = "os"))]
    let _ = core;
    ok
}

/// Whether `ticket` is a reserved slot of this core's.
pub fn owns(template: *const Channel, ticket: u64) -> bool {
    with(template, |r| {
        r.find(ticket).is_some_and(|(core, s, g)| {
            let (_, generations, used) = fields(s);
            core == this_core()
                && used.load(Ordering::Acquire) != 0
                && generations.load(Ordering::Acquire) == g
        })
    })
    .unwrap_or(false)
}

/// One try of `answers.wait(ticket).await`, for a ticket [`owns`] accepts:
/// whether the answer was moved to `out`, freeing the slot. If not, the
/// task waits on the slot.
pub fn wait(template: *const Channel, ticket: u64, out: *mut u8) -> bool {
    let Some(Some((_, s, _))) = with(template, |r| r.find(ticket)) else {
        return false;
    };
    let (_, _, used) = fields(s);
    let got = locked(s, |c| {
        let got = unsafe { crate::channel::pop(c, out) };
        if got {
            used.store(0, Ordering::Release);
        }
        got
    });
    if !got {
        unsafe { crate::state() }.wait.channel = unsafe { &raw const (*s).ch };
    }
    got
}
