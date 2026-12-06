//! Channel buffers and pool slots, on the compiler's tables.

use crate::abi::{Channel, Pool, Program};

/// Appends an item; the channel has room.
pub unsafe fn push(ch: &mut Channel, value: *const u8) {
    let at = (ch.head + ch.len) % ch.capacity;
    unsafe {
        core::ptr::copy_nonoverlapping(value, slot(ch, at), ch.elem_size as usize);
    }
    ch.len += 1;
}

/// Moves the oldest item to `out`; `false` if there is none.
pub unsafe fn pop(ch: &mut Channel, out: *mut u8) -> bool {
    if ch.len == 0 {
        return false;
    }
    unsafe {
        core::ptr::copy_nonoverlapping(slot(ch, ch.head), out, ch.elem_size as usize);
    }
    ch.head = (ch.head + 1) % ch.capacity;
    ch.len -= 1;
    true
}

/// Drops the oldest item, for `overflow = drop_oldest`.
pub unsafe fn drop_oldest(ch: &mut Channel) {
    if let Some(drop) = ch.drop {
        unsafe { drop(slot(ch, ch.head)) };
    }
    ch.head = (ch.head + 1) % ch.capacity;
    ch.len -= 1;
}

unsafe fn slot(ch: &Channel, i: u64) -> *mut u8 {
    unsafe { ch.buffer.add((i * ch.elem_size) as usize) }
}

/// The first free slot, now in use; null when all are.
pub unsafe fn take_slot(pool: &mut Pool) -> *mut u8 {
    for i in 0..pool.slots {
        let word = unsafe { &mut *pool.used.add((i / 64) as usize) };
        let bit = 1u64 << (i % 64);
        if *word & bit == 0 {
            *word |= bit;
            return unsafe { pool.storage.add((i * pool.elem_size) as usize) };
        }
    }
    core::ptr::null_mut()
}

/// Frees the slot at `ptr` in whichever pool holds it.
pub unsafe fn free_slot(program: *const Program, ptr: *mut u8) -> bool {
    if program.is_null() {
        return false;
    }
    let program = unsafe { &*program };
    for s in 0..program.system_count as usize {
        let system = unsafe { &*program.systems.add(s) };
        for p in 0..system.pool_count as usize {
            let pool = unsafe { &mut *system.pools.add(p) };
            let start = pool.storage as usize;
            let end = start + (pool.slots * pool.elem_size) as usize;
            let at = ptr as usize;
            if at >= start && at < end {
                let i = ((at - start) as u64) / pool.elem_size;
                let word = unsafe { &mut *pool.used.add((i / 64) as usize) };
                *word &= !(1u64 << (i % 64));
                return true;
            }
        }
    }
    false
}
