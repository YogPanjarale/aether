//! The allocator behind heaps in a web page: blocks of powers of two, from
//! 8 bytes, taken from memory the module grows into and kept on a free
//! list per size when given back. Memory is never returned to the page.
//!
//! It's small rather than tight: a block can be up to twice what was asked
//! for. A heap's `limit` counts what the program asked for (SPEC E.2), not
//! the blocks.

use core::alloc::{GlobalAlloc, Layout};
use core::arch::wasm32::{memory_grow, memory_size};
use core::cell::UnsafeCell;

const PAGE: usize = 65_536;

/// Free blocks of each size `2^k`, linked through their first word, and
/// the unused memory past the last block handed out.
struct Blocks {
    free: [*mut u8; usize::BITS as usize],
    next: usize,
    end: usize,
}

struct Pow2(UnsafeCell<Blocks>);

// A web page runs the module on one thread.
unsafe impl Sync for Pow2 {}

#[global_allocator]
static ALLOCATOR: Pow2 = Pow2(UnsafeCell::new(Blocks {
    free: [core::ptr::null_mut(); usize::BITS as usize],
    next: 0,
    end: 0,
}));

/// The block size for a layout: a power of two, so a block is aligned to
/// its own size and so to any alignment up to it.
fn class(l: Layout) -> Option<u32> {
    let size = l.size().max(l.align()).max(8).checked_next_power_of_two()?;
    Some(size.trailing_zeros())
}

unsafe impl GlobalAlloc for Pow2 {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let b = unsafe { &mut *self.0.get() };
        let Some(k) = class(l) else {
            return core::ptr::null_mut();
        };
        let head = b.free[k as usize];
        if !head.is_null() {
            b.free[k as usize] = unsafe { *head.cast::<*mut u8>() };
            return head;
        }
        if b.end == 0 {
            // Everything up to the memory's first size belongs to the
            // module's stack and data.
            b.end = memory_size(0) * PAGE;
            b.next = b.end;
        }
        let size = 1usize << k;
        let start = (b.next + size - 1) & !(size - 1);
        let Some(stop) = start.checked_add(size) else {
            return core::ptr::null_mut();
        };
        if stop > b.end {
            let pages = (stop - b.end).div_ceil(PAGE);
            if memory_grow(0, pages) == usize::MAX {
                return core::ptr::null_mut();
            }
            b.end += pages * PAGE;
        }
        b.next = stop;
        start as *mut u8
    }

    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        let b = unsafe { &mut *self.0.get() };
        let Some(k) = class(l) else { return };
        unsafe { *p.cast::<*mut u8>() = b.free[k as usize] };
        b.free[k as usize] = p;
    }

    unsafe fn realloc(&self, p: *mut u8, l: Layout, new_size: usize) -> *mut u8 {
        let Ok(new) = Layout::from_size_align(new_size, l.align()) else {
            return core::ptr::null_mut();
        };
        // The block may already be big enough.
        if class(l) == class(new) {
            return p;
        }
        let q = unsafe { self.alloc(new) };
        if !q.is_null() {
            unsafe {
                core::ptr::copy_nonoverlapping(p, q, l.size().min(new_size));
                self.dealloc(p, l);
            }
        }
        q
    }
}
