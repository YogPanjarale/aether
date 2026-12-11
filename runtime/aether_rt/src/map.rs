//! `HashMap` (`@profile(native)`, SPEC E.6): the entries `(K, V)` in
//! insertion order, and an index of slots that hold an entry's position
//! plus one (0 for an empty slot), probed linearly from the key's hash.
//!
//! Compiled code passes a [`Shape`] per map type: the entry's size and
//! alignment, and functions that hash and compare keys (a key is at the
//! start of its entry). Memory comes from the map's heap, through
//! [`crate::heap`]; growing is all or nothing.

use crate::heap::{Heap, aether_rt_heap_free, aether_rt_heap_grow};

/// A map as the compiler lays it out.
#[repr(C)]
pub struct Map {
    entries: *mut u8,
    len: usize,
    cap: usize,
    index: *mut u32,
    slots: usize,
}

#[repr(C)]
pub struct Shape {
    size: u64,
    align: u64,
    /// The key's size: it's the entry's first field.
    key: u64,
    hash: extern "C" fn(*const u8) -> u64,
    eq: extern "C" fn(*const u8, *const u8) -> u8,
}

/// Spreads a hash's bits (from SplitMix64), so nearby keys use far slots.
fn mix(mut h: u64) -> u64 {
    h ^= h >> 30;
    h = h.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h ^= h >> 27;
    h = h.wrapping_mul(0x94d0_49bb_1331_11eb);
    h ^ (h >> 31)
}

impl Map {
    fn entry(&self, shape: &Shape, i: usize) -> *mut u8 {
        unsafe { self.entries.add(i * shape.size as usize) }
    }

    fn home(&self, shape: &Shape, key: *const u8) -> usize {
        mix((shape.hash)(key)) as usize & (self.slots - 1)
    }

    /// The slot holding `key`'s entry, and the entry's position.
    fn find(&self, shape: &Shape, key: *const u8) -> Option<(usize, usize)> {
        if self.slots == 0 {
            return None;
        }
        let mut s = self.home(shape, key);
        loop {
            let at = unsafe { *self.index.add(s) } as usize;
            if at == 0 {
                return None;
            }
            if (shape.eq)(self.entry(shape, at - 1), key) != 0 {
                return Some((s, at - 1));
            }
            s = (s + 1) & (self.slots - 1);
        }
    }

    /// Puts entry `i` in the first free slot from its key's home.
    fn place(&mut self, shape: &Shape, i: usize) {
        let mut s = self.home(shape, self.entry(shape, i));
        while unsafe { *self.index.add(s) } != 0 {
            s = (s + 1) & (self.slots - 1);
        }
        unsafe { *self.index.add(s) = (i + 1) as u32 };
    }

    /// Room for one more entry: false, with nothing lost, if the heap
    /// can't give it.
    fn reserve_one(&mut self, heap: *const Heap, shape: &Shape) -> bool {
        if self.len == self.cap {
            let cap = if self.cap == 0 { 4 } else { self.cap * 2 };
            let p = unsafe {
                aether_rt_heap_grow(
                    heap,
                    self.entries,
                    (self.cap as u64) * shape.size,
                    (cap as u64) * shape.size,
                    shape.align,
                )
            };
            if p.is_null() {
                return false;
            }
            self.entries = p;
            self.cap = cap;
        }
        // At most 7/8 of the slots are used.
        if (self.len + 1) * 8 > self.slots * 7 {
            let slots = if self.slots == 0 { 8 } else { self.slots * 2 };
            let fresh = unsafe { aether_rt_heap_grow(heap, core::ptr::null_mut(), 0, (slots * 4) as u64, 4) };
            if fresh.is_null() {
                return false;
            }
            unsafe { core::ptr::write_bytes(fresh, 0, slots * 4) };
            let old = (self.index, self.slots);
            self.index = fresh.cast();
            self.slots = slots;
            for i in 0..self.len {
                self.place(shape, i);
            }
            unsafe { aether_rt_heap_free(heap, old.0.cast(), (old.1 * 4) as u64, 4) };
        }
        true
    }
}

/// The entry holding `key`, or null.
///
/// # Safety
///
/// `map` is a live map of the type `shape` describes; `key` points to a key.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_map_find(map: *const Map, shape: *const Shape, key: *const u8) -> *mut u8 {
    let (map, shape) = unsafe { (&*map, &*shape) };
    match map.find(shape, key) {
        Some((_, i)) => map.entry(shape, i),
        None => core::ptr::null_mut(),
    }
}

/// The entry for `key`: the one holding it (`*fresh` = 0), or a new one,
/// already counted, that the caller fills with the key and value
/// (`*fresh` = 1). Null, with the map unchanged, if the heap is full.
///
/// # Safety
///
/// As [`aether_rt_map_find`], with `heap` the map's heap.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_map_entry(
    map: *mut Map,
    heap: *const Heap,
    shape: *const Shape,
    key: *const u8,
    fresh: *mut u8,
) -> *mut u8 {
    let (map, shape) = unsafe { (&mut *map, &*shape) };
    if let Some((_, i)) = map.find(shape, key) {
        unsafe { *fresh = 0 };
        return map.entry(shape, i);
    }
    if !map.reserve_one(heap, shape) {
        return core::ptr::null_mut();
    }
    let i = map.len;
    // Hashing reads the key, so it's copied in first.
    unsafe { core::ptr::copy_nonoverlapping(key, map.entry(shape, i), shape.key as usize) };
    map.len += 1;
    map.place(shape, i);
    unsafe { *fresh = 1 };
    map.entry(shape, i)
}

/// Takes `key`'s entry out into `out`: 1 if there was one.
///
/// # Safety
///
/// As [`aether_rt_map_find`]; `out` has room for an entry.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_map_remove(
    map: *mut Map,
    shape: *const Shape,
    key: *const u8,
    out: *mut u8,
) -> u8 {
    let (map, shape) = unsafe { (&mut *map, &*shape) };
    let Some((mut hole, i)) = map.find(shape, key) else {
        return 0;
    };
    let size = shape.size as usize;
    unsafe { core::ptr::copy_nonoverlapping(map.entry(shape, i), out, size) };
    // Close the gap in the index: later entries of the probe run move
    // back if their home allows it.
    let mask = map.slots - 1;
    unsafe { *map.index.add(hole) = 0 };
    let mut s = (hole + 1) & mask;
    loop {
        let at = unsafe { *map.index.add(s) } as usize;
        if at == 0 {
            break;
        }
        let home = map.home(shape, map.entry(shape, at - 1));
        // Whether `home` is cyclically outside (hole, s].
        let outside = if hole <= s {
            home <= hole || home > s
        } else {
            home <= hole && home > s
        };
        if outside {
            unsafe {
                *map.index.add(hole) = at as u32;
                *map.index.add(s) = 0;
            }
            hole = s;
        }
        s = (s + 1) & mask;
    }
    // Move the last entry into the gap in the entries.
    let last = map.len - 1;
    if i != last {
        let (s, _) = map
            .find(shape, map.entry(shape, last))
            .expect("the last entry is indexed");
        unsafe {
            core::ptr::copy_nonoverlapping(map.entry(shape, last), map.entry(shape, i), size);
            *map.index.add(s) = (i + 1) as u32;
        }
    }
    map.len = last;
    1
}

/// Frees a map's memory, after its entries have been dropped.
///
/// # Safety
///
/// As [`aether_rt_map_entry`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_map_free(map: *mut Map, heap: *const Heap, shape: *const Shape) {
    let (map, shape) = unsafe { (&mut *map, &*shape) };
    unsafe {
        aether_rt_heap_free(heap, map.entries, (map.cap as u64) * shape.size, shape.align);
        aether_rt_heap_free(heap, map.index.cast(), (map.slots * 4) as u64, 4);
    }
}

/// FNV-1a over bytes: the hash of a `Str` or `Text` key.
///
/// # Safety
///
/// `p` points to `len` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_hash_bytes(p: *const u8, len: u64) -> u64 {
    let bytes = unsafe { core::slice::from_raw_parts(p, len as usize) };
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    })
}
