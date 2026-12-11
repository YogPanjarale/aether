//! Heaps (`@profile(native)`, SPEC E.2): each is a block of memory the
//! compiled program allocates from through the platform's allocator,
//! with its limit enforced here.
//!
//! The compiler emits each heap as `{ limit: u64, used: u64 }`. Growing
//! fails, leaving the old buffer as it was, if the heap would pass its
//! limit or the allocator has no memory; the compiled code then raises
//! `MemoryFault.Exhausted` or gives the value back, by the heap's
//! `exhausted` policy. Native programs run on the simulator's platform
//! until M3's OS row, so only that platform has heaps.

extern crate std;

use core::sync::atomic::{AtomicU64, Ordering};
use std::alloc::{Layout, alloc, dealloc, realloc};

/// A heap as the compiler lays it out.
#[repr(C)]
pub struct Heap {
    pub limit: u64,
    pub used: AtomicU64,
}

/// The address of an empty buffer: non-null and aligned.
fn dangling(align: u64) -> *mut u8 {
    align.max(1) as usize as *mut u8
}

/// A buffer of `new_size` bytes holding the first `old_size` of `old`, or
/// null. Sizes are in bytes and `align` is a power of two.
///
/// # Safety
///
/// `heap` is one of the program's heaps; `old` came from this function
/// with `old_size` and `align`, or `old_size` is 0.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_heap_grow(
    heap: *const Heap,
    old: *mut u8,
    old_size: u64,
    new_size: u64,
    align: u64,
) -> *mut u8 {
    let heap = unsafe { &*heap };
    let more = new_size.saturating_sub(old_size);
    let counted = heap.used.try_update(Ordering::AcqRel, Ordering::Acquire, |used| {
        used.checked_add(more).filter(|&u| u <= heap.limit)
    });
    if counted.is_err() {
        return core::ptr::null_mut();
    }
    let p = match (usize::try_from(new_size), usize::try_from(align)) {
        (Ok(0), Ok(_)) => dangling(align),
        (Ok(size), Ok(align)) => match Layout::from_size_align(size, align) {
            Ok(layout) if old_size == 0 => unsafe { alloc(layout) },
            Ok(_) => {
                let old_layout = unsafe { Layout::from_size_align_unchecked(old_size as usize, align) };
                unsafe { realloc(old, old_layout, size) }
            }
            Err(_) => core::ptr::null_mut(),
        },
        _ => core::ptr::null_mut(),
    };
    if p.is_null() {
        heap.used.fetch_sub(more, Ordering::AcqRel);
    }
    p
}

/// Gives a buffer back.
///
/// # Safety
///
/// `p` came from [`aether_rt_heap_grow`] on `heap` with `size` and
/// `align`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_heap_free(heap: *const Heap, p: *mut u8, size: u64, align: u64) {
    if size == 0 {
        return;
    }
    let heap = unsafe { &*heap };
    unsafe {
        dealloc(
            p,
            Layout::from_size_align_unchecked(size as usize, align as usize),
        )
    };
    heap.used.fetch_sub(size, Ordering::AcqRel);
}
