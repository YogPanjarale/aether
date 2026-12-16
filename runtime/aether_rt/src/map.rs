//! `HashMap` (`@profile(native)`, SPEC E.6): the entries `(K, V)` in
//! insertion order, and an index of slots probed linearly from the key's
//! hash. A slot holds 0 when it's empty, or the entry's position plus one
//! with 32 bits of the key's hash above it: a probe compares hashes in the
//! index and reads an entry only when they match, and growing the index
//! needs no hashing.
//!
//! Compiled code passes a [`Shape`] per map type: the entry's size and
//! alignment, and functions that hash and compare keys (a key is at the
//! start of its entry). Memory comes from the map's heap, through
//! [`crate::heap`]; growing is all or nothing.

use crate::heap::{Heap, aether_rt_heap_free, aether_rt_heap_grow};

/// A map as the compiler lays it out. Its sizes are 64-bit on every
/// target, as the compiler's `Size` is.
#[repr(C)]
pub struct Map {
    entries: *mut u8,
    len: u64,
    cap: u64,
    index: *mut u64,
    slots: u64,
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

/// The bytes of one index slot.
const SLOT: u64 = 8;

/// Spreads a hash's bits (from SplitMix64), so nearby keys use far slots.
fn mix(mut h: u64) -> u64 {
    h ^= h >> 30;
    h = h.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h ^= h >> 27;
    h = h.wrapping_mul(0x94d0_49bb_1331_11eb);
    h ^ (h >> 31)
}

/// The 32 bits of a key's hash the index keeps; its home slot is these
/// bits masked to the index's size, which never has more than 2^32 slots.
/// Compiled code probes the index itself for lookups (the compiler's
/// `map.rs`), so this, the slot layout and [`mix`] must match it.
fn tag(shape: &Shape, key: *const u8) -> u32 {
    mix((shape.hash)(key)) as u32
}

fn slot(tag: u32, i: usize) -> u64 {
    (u64::from(tag) << 32) | (i as u64 + 1)
}

impl Map {
    fn len(&self) -> usize {
        self.len as usize
    }

    fn mask(&self) -> usize {
        self.slots as usize - 1
    }

    fn entry(&self, shape: &Shape, i: usize) -> *mut u8 {
        unsafe { self.entries.add(i * shape.size as usize) }
    }

    fn at(&self, s: usize) -> u64 {
        unsafe { *self.index.add(s) }
    }

    fn set(&mut self, s: usize, v: u64) {
        unsafe { *self.index.add(s) = v };
    }

    /// The slot holding `key`'s entry and the entry's position, or else
    /// the empty slot where its probe ended (`None` with no index).
    fn find(&self, shape: &Shape, key: *const u8, tag: u32) -> Result<(usize, usize), Option<usize>> {
        if self.slots == 0 {
            return Err(None);
        }
        let mut s = tag as usize & self.mask();
        loop {
            let v = self.at(s);
            if v == 0 {
                return Err(Some(s));
            }
            let at = (v as u32) as usize - 1;
            if (v >> 32) as u32 == tag && (shape.eq)(self.entry(shape, at), key) != 0 {
                return Ok((s, at));
            }
            s = (s + 1) & self.mask();
        }
    }

    /// Puts slot value `v` in the first free slot from its home.
    fn place(&mut self, v: u64) {
        let mut s = (v >> 32) as usize & self.mask();
        while self.at(s) != 0 {
            s = (s + 1) & self.mask();
        }
        self.set(s, v);
    }

    /// Room for one more entry: false, with nothing lost, if the heap
    /// can't give it. True in the second place if the index was rebuilt.
    fn reserve_one(&mut self, heap: *const Heap, shape: &Shape) -> Option<bool> {
        if self.len == self.cap {
            let cap = if self.cap == 0 { 4 } else { self.cap * 2 };
            let p = unsafe {
                aether_rt_heap_grow(
                    heap,
                    self.entries,
                    self.cap * shape.size,
                    cap * shape.size,
                    shape.align,
                )
            };
            if p.is_null() {
                return None;
            }
            self.entries = p;
            self.cap = cap;
        }
        // At most half the slots are used, which keeps probe runs short:
        // at 7/8, `bench/hashmap` took 15 to 45% longer in repeated runs.
        if (self.len + 1) * 2 <= self.slots {
            return Some(false);
        }
        let slots = if self.slots == 0 { 8 } else { self.slots * 2 };
        let fresh = unsafe { aether_rt_heap_grow(heap, core::ptr::null_mut(), 0, slots * SLOT, SLOT) };
        if fresh.is_null() {
            return None;
        }
        unsafe { core::ptr::write_bytes(fresh, 0, (slots * SLOT) as usize) };
        let (old, old_slots) = (self.index, self.slots);
        self.index = fresh.cast();
        self.slots = slots;
        // The slots move as they are: each holds its key's hash.
        for s in 0..old_slots as usize {
            let v = unsafe { *old.add(s) };
            if v != 0 {
                self.place(v);
            }
        }
        unsafe { aether_rt_heap_free(heap, old.cast(), old_slots * SLOT, SLOT) };
        Some(true)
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
    if map.len == 0 {
        return core::ptr::null_mut();
    }
    match map.find(shape, key, tag(shape, key)) {
        Ok((_, i)) => map.entry(shape, i),
        Err(_) => core::ptr::null_mut(),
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
    let tag = tag(unsafe { &*shape }, key);
    unsafe { aether_rt_map_entry_tagged(map, heap, shape, key, fresh, tag) }
}

/// [`aether_rt_map_entry`] for a key whose tag (the low 32 bits of its
/// mixed hash) compiled code has worked out already, after its own probe
/// found no entry.
///
/// # Safety
///
/// As [`aether_rt_map_entry`], with `tag` the key's.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_map_entry_tagged(
    map: *mut Map,
    heap: *const Heap,
    shape: *const Shape,
    key: *const u8,
    fresh: *mut u8,
    tag: u32,
) -> *mut u8 {
    let (map, shape) = unsafe { (&mut *map, &*shape) };
    let empty = match map.find(shape, key, tag) {
        Ok((_, i)) => {
            unsafe { *fresh = 0 };
            return map.entry(shape, i);
        }
        Err(empty) => empty,
    };
    let Some(rebuilt) = map.reserve_one(heap, shape) else {
        return core::ptr::null_mut();
    };
    let i = map.len();
    unsafe { core::ptr::copy_nonoverlapping(key, map.entry(shape, i), shape.key as usize) };
    map.len += 1;
    match empty {
        // Where the probe ended, unless the index was rebuilt since.
        Some(s) if !rebuilt => map.set(s, slot(tag, i)),
        _ => map.place(slot(tag, i)),
    }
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
    let Ok((mut hole, i)) = map.find(shape, key, tag(shape, key)) else {
        return 0;
    };
    let size = shape.size as usize;
    unsafe { core::ptr::copy_nonoverlapping(map.entry(shape, i), out, size) };
    // Close the gap in the index: later entries of the probe run move
    // back if their home allows it.
    let mask = map.mask();
    map.set(hole, 0);
    let mut s = (hole + 1) & mask;
    loop {
        let v = map.at(s);
        if v == 0 {
            break;
        }
        let home = (v >> 32) as usize & mask;
        // Whether `home` is cyclically outside (hole, s].
        let outside = if hole <= s {
            home <= hole || home > s
        } else {
            home <= hole && home > s
        };
        if outside {
            map.set(hole, v);
            map.set(s, 0);
            hole = s;
        }
        s = (s + 1) & mask;
    }
    // Move the last entry into the gap in the entries, and point its slot
    // there.
    let last = map.len() - 1;
    if i != last {
        let last_tag = tag(shape, map.entry(shape, last));
        let mut s = last_tag as usize & mask;
        while map.at(s) != slot(last_tag, last) {
            s = (s + 1) & mask;
        }
        unsafe { core::ptr::copy_nonoverlapping(map.entry(shape, last), map.entry(shape, i), size) };
        map.set(s, slot(last_tag, i));
    }
    map.len = last as u64;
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
        aether_rt_heap_free(heap, map.entries, map.cap * shape.size, shape.align);
        aether_rt_heap_free(heap, map.index.cast(), map.slots * SLOT, SLOT);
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

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use core::sync::atomic::AtomicU64;
    use std::collections::HashMap;

    extern "C" fn hash(p: *const u8) -> u64 {
        // A poor hash on purpose, so keys collide and probe runs are long.
        unsafe { *(p as *const u64) % 13 }
    }

    extern "C" fn eq(a: *const u8, b: *const u8) -> u8 {
        unsafe { (*(a as *const u64) == *(b as *const u64)) as u8 }
    }

    /// Entries are `(u64 key, u64 value)`.
    const SHAPE: Shape = Shape {
        size: 16,
        align: 8,
        key: 8,
        hash,
        eq,
    };

    fn insert(m: &mut Map, heap: &Heap, k: u64, v: u64) -> Option<u64> {
        let mut fresh = 0u8;
        let e = unsafe { aether_rt_map_entry(m, heap, &SHAPE, (&k as *const u64).cast(), &mut fresh) };
        assert!(!e.is_null());
        let e = e.cast::<u64>();
        unsafe {
            let old = (fresh == 0).then(|| *e.add(1));
            *e.add(1) = v;
            old
        }
    }

    fn get(m: &Map, k: u64) -> Option<u64> {
        let e = unsafe { aether_rt_map_find(m, &SHAPE, (&k as *const u64).cast()) };
        (!e.is_null()).then(|| unsafe { *e.cast::<u64>().add(1) })
    }

    fn remove(m: &mut Map, k: u64) -> Option<u64> {
        let mut out = [0u64; 2];
        let ok =
            unsafe { aether_rt_map_remove(m, &SHAPE, (&k as *const u64).cast(), out.as_mut_ptr().cast()) };
        (ok != 0).then(|| {
            assert_eq!(out[0], k);
            out[1]
        })
    }

    #[test]
    fn agrees_with_std_under_inserts_and_removes() {
        let heap = Heap {
            limit: 1 << 20,
            used: AtomicU64::new(0),
        };
        let mut m = Map {
            entries: core::ptr::null_mut(),
            len: 0,
            cap: 0,
            index: core::ptr::null_mut(),
            slots: 0,
        };
        let mut model = HashMap::new();
        // A small linear congruential generator, so the run is repeatable.
        let mut x: u64 = 1;
        for _ in 0..20_000 {
            x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            let k = (x >> 33) % 200;
            let v = x >> 40;
            if (x >> 20).is_multiple_of(3) {
                assert_eq!(remove(&mut m, k), model.remove(&k), "remove {k}");
            } else {
                assert_eq!(insert(&mut m, &heap, k, v), model.insert(k, v), "insert {k}");
            }
            assert_eq!(m.len(), model.len());
        }
        for k in 0..200 {
            assert_eq!(get(&m, k), model.get(&k).copied(), "get {k}");
        }
        unsafe { aether_rt_map_free(&mut m, &heap, &SHAPE) };
        assert_eq!(heap.used.load(core::sync::atomic::Ordering::Relaxed), 0);
    }
}
