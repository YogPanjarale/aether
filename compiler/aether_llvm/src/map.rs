//! `HashMap<K, V, in h>`: `{ ptr entries, len, cap, ptr index, slots }`.
//! The entries are `(K, V)` tuples in insertion order; the runtime
//! (`runtime/aether_rt/src/map.rs`) keeps the index. Lookups probe it here,
//! in `@"aether.mapfind.N"`, so the key's hash and `==` are direct calls
//! LLVM can inline; an insert that finds no entry, and every remove, call
//! the runtime.
//!
//! Each map type gets a constant shape `{ i64 entry size, i64 entry align,
//! i64 key size, ptr hash, ptr eq }`, with two functions made here:
//! `i64 @"aether.hash.N"(ptr key)` and `i8 @"aether.keyeq.N"(ptr, ptr)`.
//! Equal keys hash the same; an enum hashes by its variant only.

use std::hash::{DefaultHasher, Hash, Hasher};

use aether_air::{HeapId, Operand, Ty};
use inkwell::IntPredicate;
use inkwell::module::Linkage;
use inkwell::types::StructType;
use inkwell::values::{FunctionValue, IntValue, PointerValue};

use crate::func::Fx;
use crate::glue::{Glue, basic_int};
use crate::{Codegen, R};

/// The FNV-1a prime, to combine the hashes of a key's parts.
const PRIME: u64 = 0x100_0000_01b3;

fn basic_ptr(cs: inkwell::values::CallSiteValue) -> PointerValue {
    match cs.try_as_basic_value() {
        inkwell::values::ValueKind::Basic(v) => v.into_pointer_value(),
        inkwell::values::ValueKind::Instruction(_) => unreachable!("a void call"),
    }
}

fn key_name(prefix: &str, t: &impl std::fmt::Debug) -> String {
    let mut h = DefaultHasher::new();
    format!("{t:?}").hash(&mut h);
    format!("aether.{prefix}.{:016x}", h.finish())
}

impl<'ctx> Codegen<'ctx, '_> {
    pub fn map_ty(&self) -> StructType<'ctx> {
        let size = self.size_ty();
        self.ctx.struct_type(
            &[
                self.ptr().into(),
                size.into(),
                size.into(),
                self.ptr().into(),
                size.into(),
            ],
            false,
        )
    }

    fn entry_ty(k: &Ty, v: &Ty) -> Ty {
        Ty::Tuple(vec![k.clone(), v.clone()])
    }

    /// The shape the runtime needs for maps from `k` to `v`.
    pub fn map_shape(&mut self, k: &Ty, v: &Ty) -> R<PointerValue<'ctx>> {
        let name = key_name("shape", &(k, v));
        if let Some(g) = self.module.get_global(&name) {
            return Ok(g.as_pointer_value());
        }
        let entry = Self::entry_ty(k, v);
        let hash = self.hash_fn(k)?;
        let eq = self.key_eq_fn(k)?;
        let i64t = self.ctx.i64_type();
        let t = self.ctx.struct_type(
            &[
                i64t.into(),
                i64t.into(),
                i64t.into(),
                self.ptr().into(),
                self.ptr().into(),
            ],
            false,
        );
        let g = self.module.add_global(t, None, &name);
        g.set_initializer(&t.const_named_struct(&[
            i64t.const_int(self.size_of(&entry), false).into(),
            i64t.const_int(u64::from(self.align_of(&entry)), false).into(),
            i64t.const_int(self.size_of(k), false).into(),
            hash.as_global_value().as_pointer_value().into(),
            eq.as_global_value().as_pointer_value().into(),
        ]));
        g.set_constant(true);
        g.set_linkage(Linkage::Internal);
        Ok(g.as_pointer_value())
    }

    /// `ptr (ptr map, ptr key, ptr tag)`: the entry holding `key`, or null.
    /// It probes the index as the runtime lays it out (its `map.rs`): a
    /// slot is 0 when empty, or the low 32 bits of the key's mixed hash
    /// (the tag) above the entry's position plus one; a probe starts at
    /// the tag masked to the slot count and goes up by one. The key's tag
    /// is stored at `tag`, for the runtime when an insert finds no entry.
    fn map_find_fn(&mut self, k: &Ty, v: &Ty) -> R<FunctionValue<'ctx>> {
        let name = key_name("mapfind", &(k, v));
        if let Some(f) = self.module.get_function(&name) {
            return Ok(f);
        }
        let hash = self.hash_fn(k)?;
        let eq = self.key_eq_fn(k)?;
        let entry_size = self.size_of(&Self::entry_ty(k, v));
        let (ptr, i64t, i32t) = (self.ptr(), self.ctx.i64_type(), self.ctx.i32_type());
        let mt = self.map_ty();
        let fv = self.module.add_function(
            &name,
            ptr.fn_type(&[ptr.into(), ptr.into(), ptr.into()], false),
            Some(Linkage::Internal),
        );
        let [map, key, tagp] = [0, 1, 2].map(|i| fv.get_nth_param(i).unwrap().into_pointer_value());
        let g = Glue::new(self, fv);
        let b = &g.b;
        let block = |n: &str| self.ctx.append_basic_block(fv, n);
        let (setup, probe, check, compare, next, none, found) = (
            block("setup"),
            block("probe"),
            block("check"),
            block("compare"),
            block("next"),
            block("none"),
            block("found"),
        );
        let k64 = |x: u64| i64t.const_int(x, false);

        // The tag: the runtime's `mix` (SplitMix64's finaliser) of the hash.
        let mut h = basic_int(b.build_call(hash, &[key.into()], "")?);
        for (shift, mul) in [
            (30, Some(0xbf58_476d_1ce4_e5b9)),
            (27, Some(0x94d0_49bb_1331_11eb)),
            (31, None),
        ] {
            h = b.build_xor(h, b.build_right_shift(h, k64(shift), false, "")?, "")?;
            if let Some(m) = mul {
                h = b.build_int_mul(h, k64(m), "")?;
            }
        }
        let tag = b.build_int_truncate(h, i32t, "tag")?;
        b.build_store(tagp, tag)?;
        let slots = b
            .build_load(i64t, b.build_struct_gep(mt, map, 4, "")?, "")?
            .into_int_value();
        let empty = b.build_int_compare(IntPredicate::EQ, slots, k64(0), "")?;
        b.build_conditional_branch(empty, none, setup)?;

        b.position_at_end(setup);
        let mask = b.build_int_sub(slots, k64(1), "mask")?;
        let tag64 = b.build_int_z_extend(tag, i64t, "")?;
        let home = b.build_and(tag64, mask, "")?;
        let index = b
            .build_load(ptr, b.build_struct_gep(mt, map, 3, "")?, "")?
            .into_pointer_value();
        let entries = b
            .build_load(ptr, b.build_struct_gep(mt, map, 0, "")?, "")?
            .into_pointer_value();
        b.build_unconditional_branch(probe)?;

        b.position_at_end(probe);
        let s = b.build_phi(i64t, "s")?;
        let si = s.as_basic_value().into_int_value();
        let slot = unsafe { b.build_in_bounds_gep(i64t, index, &[si], "")? };
        let value = b.build_load(i64t, slot, "")?.into_int_value();
        let free = b.build_int_compare(IntPredicate::EQ, value, k64(0), "")?;
        b.build_conditional_branch(free, none, check)?;

        b.position_at_end(check);
        let high = b.build_right_shift(value, k64(32), false, "")?;
        let same = b.build_int_compare(IntPredicate::EQ, high, tag64, "")?;
        b.build_conditional_branch(same, compare, next)?;

        b.position_at_end(compare);
        let at = b.build_int_sub(b.build_and(value, k64(0xffff_ffff), "")?, k64(1), "")?;
        let offset = b.build_int_mul(at, k64(entry_size), "")?;
        let e = unsafe { b.build_in_bounds_gep(self.ctx.i8_type(), entries, &[offset], "e")? };
        let is = basic_int(b.build_call(eq, &[e.into(), key.into()], "")?);
        let is = b.build_int_compare(IntPredicate::NE, is, is.get_type().const_zero(), "")?;
        b.build_conditional_branch(is, found, next)?;

        b.position_at_end(next);
        let after = b.build_and(b.build_int_add(si, k64(1), "")?, mask, "")?;
        b.build_unconditional_branch(probe)?;
        s.add_incoming(&[(&home, setup), (&after, next)]);

        b.position_at_end(found);
        b.build_return(Some(&e))?;
        b.position_at_end(none);
        b.build_return(Some(&ptr.const_null()))?;
        Ok(fv)
    }

    /// `i8 (ptr, ptr)`: `==` on two keys, as the runtime calls it.
    fn key_eq_fn(&mut self, k: &Ty) -> R<FunctionValue<'ctx>> {
        let name = key_name("keyeq", k);
        if let Some(f) = self.module.get_function(&name) {
            return Ok(f);
        }
        let i8t = self.ctx.i8_type();
        let fv = self.module.add_function(
            &name,
            i8t.fn_type(&[self.ptr().into(), self.ptr().into()], false),
            Some(Linkage::Internal),
        );
        let eq = self.eq_fn(k)?;
        let g = Glue::new(self, fv);
        let a = fv.get_nth_param(0).unwrap();
        let b = fv.get_nth_param(1).unwrap();
        let r = basic_int(g.b.build_call(eq, &[a.into(), b.into()], "")?);
        let r = g.b.build_int_z_extend(r, i8t, "")?;
        g.b.build_return(Some(&r))?;
        Ok(fv)
    }

    /// `i64 (ptr)`: the hash of a key of type `t`.
    fn hash_fn(&mut self, t: &Ty) -> R<FunctionValue<'ctx>> {
        let name = key_name("hash", t);
        if let Some(f) = self.module.get_function(&name) {
            return Ok(f);
        }
        let i64t = self.ctx.i64_type();
        let fv = self.module.add_function(
            &name,
            i64t.fn_type(&[self.ptr().into()], false),
            Some(Linkage::Internal),
        );
        let g = Glue::new(self, fv);
        let p = fv.get_nth_param(0).unwrap().into_pointer_value();
        let h = g.entry.build_alloca(i64t, "h")?;
        g.b.build_store(h, i64t.const_int(0xcbf2_9ce4_8422_2325, false))?;
        let mix = |b: &inkwell::builder::Builder<'ctx>, x: IntValue<'ctx>| -> R<()> {
            let x = b.build_int_z_extend_or_bit_cast(x, i64t, "")?;
            let cur = b.build_load(i64t, h, "")?.into_int_value();
            let cur = b.build_xor(cur, x, "")?;
            let cur = b.build_int_mul(cur, i64t.const_int(PRIME, false), "")?;
            b.build_store(h, cur)?;
            Ok(())
        };
        match t {
            Ty::Int(_) | Ty::Bool | Ty::Char => {
                let x = g.b.build_load(self.llty(t), p, "")?.into_int_value();
                mix(&g.b, x)?;
            }
            Ty::Str | Ty::Text(_) => {
                let st = match t {
                    Ty::Str => self.fat(),
                    _ => self.list_ty(),
                };
                let ptr =
                    g.b.build_load(self.ptr(), g.b.build_struct_gep(st, p, 0, "")?, "")?;
                let len =
                    g.b.build_load(self.size_ty(), g.b.build_struct_gep(st, p, 1, "")?, "")?;
                let len =
                    g.b.build_int_z_extend_or_bit_cast(len.into_int_value(), i64t, "")?;
                let f = self.runtime("aether_rt_hash_bytes");
                let x = basic_int(g.b.build_call(f, &[ptr.into(), len.into()], "")?);
                mix(&g.b, x)?;
            }
            Ty::Ref { inner, .. } if !matches!(**inner, Ty::Slice(_)) => {
                let f = self.hash_fn(inner)?;
                let to = g.b.build_load(self.ptr(), p, "")?;
                let x = basic_int(g.b.build_call(f, &[to.into()], "")?);
                mix(&g.b, x)?;
            }
            Ty::Array(x, n) => {
                let f = self.hash_fn(x)?;
                let et = self.llty(x);
                let n = self.size_ty().const_int(*n, false);
                g.count_to(self, n, |b, i| {
                    let e = unsafe { b.build_in_bounds_gep(et, p, &[i], "")? };
                    let x = basic_int(b.build_call(f, &[e.into()], "")?);
                    mix(b, x)
                })?;
            }
            t if self.record_fields(t).is_some() => {
                let st = self.llty(t).into_struct_type();
                for (i, f) in self.record_fields(t).unwrap().iter().enumerate() {
                    if self.is_zst(f) {
                        continue;
                    }
                    let hf = self.hash_fn(f)?;
                    let fp = g.b.build_struct_gep(st, p, i as u32, "")?;
                    let x = basic_int(g.b.build_call(hf, &[fp.into()], "")?);
                    mix(&g.b, x)?;
                }
            }
            // Enums, `Option` and `Result` hash by their variant, which
            // equal values share.
            Ty::Option(_) | Ty::Result(..) | Ty::Adt(_) => {
                let et = self.llty(t).into_struct_type();
                let tag =
                    g.b.build_load(self.tag_ty(t), g.b.build_struct_gep(et, p, 0, "")?, "")?;
                mix(&g.b, tag.into_int_value())?;
            }
            _ => {}
        }
        let r = g.b.build_load(i64t, h, "")?;
        g.b.build_return(Some(&r))?;
        Ok(fv)
    }

    /// Drops a map's entries, then frees its memory.
    pub fn map_drop(&mut self, g: &Glue<'ctx>, map: PointerValue<'ctx>, k: &Ty, v: &Ty, h: HeapId) -> R<()> {
        let entry = Self::entry_ty(k, v);
        let mt = self.map_ty();
        if self.needs_drop(&entry) {
            let glue = self.drop_glue(&entry)?;
            let et = self.llty(&entry);
            let len =
                g.b.build_load(self.size_ty(), g.b.build_struct_gep(mt, map, 1, "")?, "")?;
            let buf =
                g.b.build_load(self.ptr(), g.b.build_struct_gep(mt, map, 0, "")?, "")?
                    .into_pointer_value();
            g.count_to(self, len.into_int_value(), |b, i| {
                let e = unsafe { b.build_in_bounds_gep(et, buf, &[i], "")? };
                b.build_call(glue, &[e.into()], "")?;
                Ok(())
            })?;
        }
        let shape = self.map_shape(k, v)?;
        let free = self.runtime("aether_rt_map_free");
        g.b.build_call(free, &[map.into(), self.heap(h).into(), shape.into()], "")?;
        Ok(())
    }
}

impl<'ctx> Fx<'_, 'ctx, '_> {
    /// The map a reference operand points to, its key and value types,
    /// and its heap.
    fn map(&mut self, o: &Operand) -> R<(PointerValue<'ctx>, Ty, Ty, HeapId)> {
        let Ty::Ref { inner, .. } = self.operand_ty(o) else {
            unreachable!("a map is passed by reference")
        };
        let Ty::Map(k, v, h) = *inner else {
            unreachable!("not a map")
        };
        Ok((self.scalar(o)?.into_pointer_value(), *k, *v, h))
    }

    /// A field of an entry: 0 the key, 1 the value.
    fn entry_field(&self, entry: PointerValue<'ctx>, k: &Ty, v: &Ty, i: u32) -> R<PointerValue<'ctx>> {
        let st = self.cg.llty(&Codegen::entry_ty(k, v)).into_struct_type();
        Ok(self.b.build_struct_gep(st, entry, i, "")?)
    }

    pub fn map_new(&mut self, dest: PointerValue<'ctx>) -> R<()> {
        self.b.build_store(dest, self.cg.map_ty().const_zero())?;
        Ok(())
    }

    /// `map.insert(k, v)`. With `try_`, the result is
    /// `Result<V?, (K, V)>`, with the entry back if the heap is full;
    /// otherwise it's a `Bool`, the old value goes to `args[3]`, and a full
    /// heap drops the entry.
    pub fn map_insert(
        &mut self,
        args: &[Operand],
        dest: PointerValue<'ctx>,
        dest_ty: &Ty,
        try_: bool,
    ) -> R<()> {
        let (map, k, v, h) = self.map(&args[0])?;
        let shape = self.cg.map_shape(&k, &v)?;
        let find = self.cg.map_find_fn(&k, &v)?;
        let key = self.operand_ptr(&args[1])?;
        let fresh = self.alloca(&Ty::Int(aether_air::IntTy::U8), "fresh")?;
        let tag = self.alloca(&Ty::Int(aether_air::IntTy::U32), "tag")?;
        let slot = self.entry.build_alloca(self.cg.ptr(), "entry")?;
        let heap = self.cg.heap(h);
        // Probe here first; only a key with no entry goes to the runtime,
        // with its tag, so it isn't hashed twice.
        let hit = self
            .b
            .build_call(find, &[map.into(), key.into(), tag.into()], "")?;
        let hit = basic_ptr(hit);
        self.b.build_store(slot, hit)?;
        self.b.build_store(fresh, self.cg.ctx.i8_type().const_zero())?;
        let missed = self.b.build_is_null(hit, "")?;
        self.branch(
            missed,
            |fx| {
                let t = fx.b.build_load(fx.cg.ctx.i32_type(), tag, "")?;
                let e = fx
                    .rt(
                        "aether_rt_map_entry_tagged",
                        &[
                            map.into(),
                            heap.into(),
                            shape.into(),
                            key.into(),
                            fresh.into(),
                            t.into(),
                        ],
                    )?
                    .unwrap();
                fx.b.build_store(slot, e)?;
                Ok(())
            },
            |_| Ok(()),
        )?;
        let entry = self.b.build_load(self.cg.ptr(), slot, "")?.into_pointer_value();
        let full = self.b.build_is_null(entry, "")?;
        let (kx, vx) = (args[1].clone(), args[2].clone());
        let t = dest_ty.clone();
        // Where the old value goes, and its type `V?`.
        let (old, old_ty) = if try_ {
            (
                self.cg.payload_field(&self.b, dest, &t, 0, 0)?,
                self.cg.air.fields(&t, Some(0))[0].clone(),
            )
        } else {
            let out = self.scalar(&args[3])?.into_pointer_value();
            (out, Ty::Option(Box::new(v.clone())))
        };
        self.branch(
            full,
            |fx| {
                if try_ {
                    fx.cg.set_variant(&fx.b, dest, &t, 1)?;
                    let back = fx.cg.payload_field(&fx.b, dest, &t, 1, 0)?;
                    let kp = fx.entry_field(back, &k, &v, 0)?;
                    fx.write(kp, &kx)?;
                    let vp = fx.entry_field(back, &k, &v, 1)?;
                    return fx.write(vp, &vx);
                }
                for (x, xt) in [(&kx, &k), (&vx, &v)] {
                    if fx.cg.needs_drop(xt) {
                        let glue = fx.cg.drop_glue(xt)?;
                        let p = fx.operand_ptr(x)?;
                        fx.b.build_call(glue, &[p.into()], "")?;
                    }
                }
                fx.b.build_store(dest, fx.cg.ctx.i8_type().const_zero())?;
                Ok(())
            },
            |fx| {
                if try_ {
                    fx.cg.set_variant(&fx.b, dest, &t, 0)?;
                } else {
                    fx.b.build_store(dest, fx.cg.ctx.i8_type().const_int(1, false))?;
                }
                let is_new = fx.b.build_load(fx.cg.ctx.i8_type(), fresh, "")?.into_int_value();
                let is_new =
                    fx.b.build_int_compare(IntPredicate::NE, is_new, is_new.get_type().const_zero(), "")?;
                let kp = fx.entry_field(entry, &k, &v, 0)?;
                let vp = fx.entry_field(entry, &k, &v, 1)?;
                fx.branch(
                    is_new,
                    |fx| {
                        fx.write(kp, &kx)?;
                        fx.write(vp, &vx)?;
                        fx.cg.set_variant(&fx.b, old, &old_ty, 0)
                    },
                    |fx| {
                        // The old value goes out; the new key is dropped.
                        fx.cg.set_variant(&fx.b, old, &old_ty, 1)?;
                        let p = fx.cg.payload_field(&fx.b, old, &old_ty, 1, 0)?;
                        fx.copy(p, vp, &v)?;
                        fx.write(vp, &vx)?;
                        if fx.cg.needs_drop(&k) {
                            let glue = fx.cg.drop_glue(&k)?;
                            let p = fx.operand_ptr(&kx)?;
                            fx.b.build_call(glue, &[p.into()], "")?;
                        }
                        Ok(())
                    },
                )
            },
        )
    }

    /// `map.get(&k) -> V?`, `map.contains_key(&k) -> Bool`.
    pub fn map_lookup(&mut self, args: &[Operand], dest: PointerValue<'ctx>, dest_ty: &Ty) -> R<()> {
        let (map, k, v, _) = self.map(&args[0])?;
        let find = self.cg.map_find_fn(&k, &v)?;
        let key = self.scalar(&args[1])?;
        let tag = self.alloca(&Ty::Int(aether_air::IntTy::U32), "tag")?;
        let entry = self
            .b
            .build_call(find, &[map.into(), key.into(), tag.into()], "")?;
        let entry = basic_ptr(entry);
        let found = self.b.build_is_not_null(entry, "")?;
        if *dest_ty == Ty::Bool {
            let b = self.b.build_int_z_extend(found, self.cg.ctx.i8_type(), "")?;
            self.b.build_store(dest, b)?;
            return Ok(());
        }
        let t = dest_ty.clone();
        self.branch(
            found,
            |fx| {
                fx.cg.set_variant(&fx.b, dest, &t, 1)?;
                let p = fx.cg.payload_field(&fx.b, dest, &t, 1, 0)?;
                let vp = fx.entry_field(entry, &k, &v, 1)?;
                fx.copy(p, vp, &v)
            },
            |fx| fx.cg.set_variant(&fx.b, dest, &t, 0),
        )
    }

    /// `map.remove(&k) -> V?`: the stored key is dropped.
    pub fn map_remove(&mut self, args: &[Operand], dest: PointerValue<'ctx>, dest_ty: &Ty) -> R<()> {
        let (map, k, v, _) = self.map(&args[0])?;
        let shape = self.cg.map_shape(&k, &v)?;
        let key = self.scalar(&args[1])?;
        let tmp = self.alloca(&Codegen::entry_ty(&k, &v), "removed")?;
        let ok = self
            .rt(
                "aether_rt_map_remove",
                &[map.into(), shape.into(), key.into(), tmp.into()],
            )?
            .unwrap()
            .into_int_value();
        let ok = self
            .b
            .build_int_compare(IntPredicate::NE, ok, ok.get_type().const_zero(), "")?;
        let t = dest_ty.clone();
        self.branch(
            ok,
            |fx| {
                fx.cg.set_variant(&fx.b, dest, &t, 1)?;
                let p = fx.cg.payload_field(&fx.b, dest, &t, 1, 0)?;
                let vp = fx.entry_field(tmp, &k, &v, 1)?;
                fx.copy(p, vp, &v)?;
                if fx.cg.needs_drop(&k) {
                    let glue = fx.cg.drop_glue(&k)?;
                    let kp = fx.entry_field(tmp, &k, &v, 0)?;
                    fx.b.build_call(glue, &[kp.into()], "")?;
                }
                Ok(())
            },
            |fx| fx.cg.set_variant(&fx.b, dest, &t, 0),
        )
    }

    /// `map.clear()`: drops the entries and empties the index; the memory
    /// stays.
    pub fn map_clear(&mut self, args: &[Operand]) -> R<()> {
        let (map, k, v, _) = self.map(&args[0])?;
        let mt = self.cg.map_ty();
        let size = self.cg.size_ty();
        let lenp = self.b.build_struct_gep(mt, map, 1, "")?;
        let entry = Codegen::entry_ty(&k, &v);
        if self.cg.needs_drop(&entry) {
            let glue = self.cg.drop_glue(&entry)?;
            let et = self.cg.llty(&entry);
            let len = self.b.build_load(size, lenp, "")?.into_int_value();
            let buf = self
                .b
                .build_load(self.cg.ptr(), self.b.build_struct_gep(mt, map, 0, "")?, "")?
                .into_pointer_value();
            self.count_to(len, |fx, i| {
                let e = unsafe { fx.b.build_in_bounds_gep(et, buf, &[i], "")? };
                fx.b.build_call(glue, &[e.into()], "")?;
                Ok(())
            })?;
        }
        self.b.build_store(lenp, size.const_zero())?;
        let index = self
            .b
            .build_load(self.cg.ptr(), self.b.build_struct_gep(mt, map, 3, "")?, "")?
            .into_pointer_value();
        let slots = self
            .b
            .build_load(size, self.b.build_struct_gep(mt, map, 4, "")?, "")?
            .into_int_value();
        // A slot is 8 bytes (runtime `map.rs`). An empty map's index is
        // null with 0 slots; memset of 0 bytes is fine.
        let bytes = self.b.build_int_mul(slots, size.const_int(8, false), "")?;
        self.b
            .build_memset(index, 8, self.cg.ctx.i8_type().const_zero(), bytes)
            .map_err(|e| crate::CgError(e.to_string()))?;
        Ok(())
    }

    pub fn map_len(&mut self, args: &[Operand], dest: PointerValue<'ctx>) -> R<()> {
        let (map, ..) = self.map(&args[0])?;
        let p = self.b.build_struct_gep(self.cg.map_ty(), map, 1, "")?;
        let len = self.b.build_load(self.cg.size_ty(), p, "")?;
        self.b.build_store(dest, len)?;
        Ok(())
    }

    /// `&entries[i]`: one step of `for e in &map`.
    pub fn map_at(&mut self, args: &[Operand], dest: PointerValue<'ctx>) -> R<()> {
        let (map, k, v, _) = self.map(&args[0])?;
        let i = self.scalar(&args[1])?.into_int_value();
        let mt = self.cg.map_ty();
        let buf = self
            .b
            .build_load(self.cg.ptr(), self.b.build_struct_gep(mt, map, 0, "")?, "")?
            .into_pointer_value();
        let et = self.cg.llty(&Codegen::entry_ty(&k, &v));
        let p = unsafe { self.b.build_in_bounds_gep(et, buf, &[i], "")? };
        self.b.build_store(dest, p)?;
        Ok(())
    }
}
