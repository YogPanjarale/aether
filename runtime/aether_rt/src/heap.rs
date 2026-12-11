//! Heaps (`@profile(native)`, SPEC E.2): each is a block of memory the
//! compiled program allocates from through the platform's allocator,
//! with its limit enforced here.
//!
//! The compiler emits each heap as `{ limit: u64, used: u64 }`. Growing
//! fails, leaving the old buffer as it was, if the heap would pass its
//! limit or the allocator has no memory; the compiled code then raises
//! `MemoryFault.Exhausted` or gives the value back, by the heap's
//! `exhausted` policy. Native programs run on the simulator's platform
//! until M3's OS row; web pages (`browser`) have heaps too, over the
//! runtime's own allocator.

use alloc::alloc::{Layout, alloc, dealloc, realloc};
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};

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

/// A `Text` as the compiler lays it out: like a `List<u8>`, with 64-bit
/// sizes on every target, as the compiler's `Size` is.
#[repr(C)]
pub struct Text {
    pub ptr: *mut u8,
    pub len: u64,
    pub cap: u64,
}

/// A text write in progress. The pieces are collected apart from the text,
/// so `t.write("{t}")` reads the text as it was, and a write that can't
/// grow the text leaves it unchanged.
pub struct Capture {
    text: *mut Text,
    heap: *const Heap,
    bytes: Vec<u8>,
}

impl core::fmt::Write for Capture {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        self.bytes.extend_from_slice(s.as_bytes());
        Ok(())
    }
}

/// Starts a text write: the log piece functions append to it until
/// [`aether_rt_text_end`].
///
/// # Safety
///
/// `text` is a live `Text` in `heap`, one of the program's heaps.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_text_begin(text: *mut Text, heap: *const Heap) {
    unsafe { crate::state() }.capture = Some(alloc::boxed::Box::new(Capture {
        text,
        heap,
        bytes: Vec::new(),
    }));
}

/// Ends a text write: 1 if the pieces were appended, 0 if the heap
/// couldn't grow the text, which is then unchanged.
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_text_end() -> u8 {
    let Some(c) = unsafe { crate::state() }.capture.take() else {
        return 0;
    };
    let text = unsafe { &mut *c.text };
    let need = text.len + c.bytes.len() as u64;
    if need > text.cap {
        // Double, from 8 bytes, or straight to what's needed.
        let cap = need.max(text.cap.saturating_mul(2)).max(8);
        let p = unsafe { aether_rt_heap_grow(c.heap, text.ptr, text.cap, cap, 1) };
        if p.is_null() {
            return 0;
        }
        text.ptr = p;
        text.cap = cap;
    }
    unsafe {
        core::ptr::copy_nonoverlapping(c.bytes.as_ptr(), text.ptr.add(text.len as usize), c.bytes.len())
    };
    text.len = need;
    1
}
