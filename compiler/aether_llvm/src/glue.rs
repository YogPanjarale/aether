//! Functions made per type: dropping a value, and `==` on values that
//! aren't scalars.

use aether_air::{AdtKind, BinOp, Ty};
use inkwell::IntPredicate;
use inkwell::basic_block::BasicBlock;
use inkwell::builder::Builder;
use inkwell::module::Linkage;
use inkwell::values::{FunctionValue, IntValue, PointerValue};

use crate::func::{load_value, scalar_binary};
use crate::{CgError, Codegen, R, RT_OWNED_DROP};

impl<'ctx> Codegen<'ctx, '_> {
    /// Whether dropping a value can return a pool slot or free a heap
    /// buffer.
    pub fn needs_drop(&self, t: &Ty) -> bool {
        match t {
            Ty::Owned(_) | Ty::Box(..) | Ty::Slot(..) | Ty::List(..) | Ty::Text(_) | Ty::Map(..) => true,
            Ty::Tuple(ts) => ts.iter().any(|t| self.needs_drop(t)),
            Ty::Array(x, _) | Ty::Option(x) | Ty::Vec(x, _) | Ty::Ring(x, _) => self.needs_drop(x),
            Ty::Result(a, b) => self.needs_drop(a) || self.needs_drop(b),
            Ty::Adt(id) => match &self.air.adt(*id).kind {
                AdtKind::Struct(fields) => fields.iter().any(|f| self.needs_drop(&f.ty)),
                AdtKind::Enum { variants, .. } => variants
                    .iter()
                    .any(|v| v.fields.iter().any(|t| self.needs_drop(t))),
                AdtKind::Packet { .. } => false,
            },
            _ => false,
        }
    }

    /// The fields of a record type.
    pub(crate) fn record_fields(&self, t: &Ty) -> Option<Vec<Ty>> {
        match t {
            Ty::Tuple(ts) => Some(ts.clone()),
            Ty::Adt(id) => match &self.air.adt(*id).kind {
                AdtKind::Enum { .. } => None,
                _ => Some(self.air.fields(t, None)),
            },
            _ => None,
        }
    }

    /// `void @"aether.drop.N"(ptr)`: drops the value at the pointer.
    pub fn drop_glue(&mut self, t: &Ty) -> R<FunctionValue<'ctx>> {
        if let Some(f) = self.drops.get(t) {
            return Ok(*f);
        }
        let name = format!("aether.drop.{}", self.drops.len());
        let fv = self.module.add_function(
            &name,
            self.ctx.void_type().fn_type(&[self.ptr().into()], false),
            Some(Linkage::Internal),
        );
        self.drops.insert(t.clone(), fv);
        let g = Glue::new(self, fv);
        let ptr = fv.get_nth_param(0).unwrap().into_pointer_value();
        let mut parts = Vec::new();
        match t {
            Ty::Owned(inner) => {
                let slot = g.b.build_load(self.ptr(), ptr, "")?.into_pointer_value();
                if self.needs_drop(inner) {
                    let inner = self.drop_glue(inner)?;
                    g.b.build_call(inner, &[slot.into()], "")?;
                }
                let free = self.runtime(RT_OWNED_DROP);
                g.b.build_call(free, &[slot.into()], "")?;
            }
            Ty::Box(inner, h) => self.box_drop(&g.b, ptr, inner, *h)?,
            Ty::Slot(_, n) => self.slot_drop(&g.b, ptr, *n)?,
            Ty::Text(h) => self.list_free(&g.b, ptr, &Ty::Int(aether_air::IntTy::U8), *h)?,
            Ty::Map(k, v, h) => self.map_drop(&g, ptr, k, v, *h)?,
            Ty::List(x, h) => {
                if self.needs_drop(x) {
                    let st = self.list_ty();
                    let et = self.llty(x);
                    let elem = self.drop_glue(x)?;
                    let lp = g.b.build_struct_gep(st, ptr, 1, "")?;
                    let len = g.b.build_load(self.size_ty(), lp, "")?.into_int_value();
                    let bp = g.b.build_struct_gep(st, ptr, 0, "")?;
                    let buf = g.b.build_load(self.ptr(), bp, "")?.into_pointer_value();
                    g.count_to(self, len, |b, i| {
                        let p = unsafe { b.build_in_bounds_gep(et, buf, &[i], "")? };
                        b.build_call(elem, &[p.into()], "")?;
                        Ok(())
                    })?;
                }
                self.list_free(&g.b, ptr, x, *h)?;
            }
            Ty::Array(x, n) => {
                let et = self.llty(x);
                let elem = self.drop_glue(x)?;
                let n = self.size_ty().const_int(*n, false);
                g.count_to(self, n, |b, i| {
                    let p = unsafe { b.build_in_bounds_gep(et, ptr, &[i], "")? };
                    b.build_call(elem, &[p.into()], "")?;
                    Ok(())
                })?;
            }
            Ty::Vec(x, n) | Ty::Ring(x, n) => {
                let st = self.llty(t).into_struct_type();
                let et = self.llty(x);
                let elem = self.drop_glue(x)?;
                let ring = matches!(t, Ty::Ring(..));
                let len_at = if ring { 2 } else { 1 };
                let lp = g.b.build_struct_gep(st, ptr, len_at, "")?;
                let len =
                    g.b.build_load(st.get_field_type_at_index(len_at).unwrap(), lp, "")?;
                let len =
                    g.b.build_int_z_extend_or_bit_cast(len.into_int_value(), self.size_ty(), "")?;
                let head = if ring {
                    let hp = g.b.build_struct_gep(st, ptr, 1, "")?;
                    let h = g.b.build_load(self.ctx.i32_type(), hp, "")?.into_int_value();
                    Some(g.b.build_int_z_extend(h, self.size_ty(), "")?)
                } else {
                    None
                };
                let cap = self.size_ty().const_int(*n, false);
                g.count_to(self, len, |b, i| {
                    let i = match head {
                        Some(h) => {
                            let at = b.build_int_add(h, i, "")?;
                            b.build_int_unsigned_rem(at, cap, "")?
                        }
                        None => i,
                    };
                    let p = unsafe { b.build_in_bounds_gep(et, ptr, &[i], "")? };
                    b.build_call(elem, &[p.into()], "")?;
                    Ok(())
                })?;
            }
            Ty::Option(_) | Ty::Result(..) | Ty::Adt(_) if self.record_fields(t).is_none() => {
                let count = self.air.variant_count(t).unwrap_or(0);
                let et = self.llty(t).into_struct_type();
                let at = g.b.build_struct_gep(et, ptr, 1, "")?;
                g.by_variant(
                    self,
                    ptr,
                    t,
                    |cg, b, v| {
                        let pt = cg.payload_ty(t, v);
                        for (i, f) in cg.air.fields(t, Some(v)).iter().enumerate() {
                            if cg.needs_drop(f) {
                                let glue = cg.drop_glue(f)?;
                                let p = b.build_struct_gep(pt, at, i as u32, "")?;
                                b.build_call(glue, &[p.into()], "")?;
                            }
                        }
                        Ok(())
                    },
                    count,
                )?;
            }
            _ => parts = self.record_fields(t).unwrap_or_default(),
        }
        if !parts.is_empty() {
            let st = self.llty(t).into_struct_type();
            for (i, f) in parts.iter().enumerate() {
                if self.needs_drop(f) {
                    let glue = self.drop_glue(f)?;
                    let p = g.b.build_struct_gep(st, ptr, i as u32, "")?;
                    g.b.build_call(glue, &[p.into()], "")?;
                }
            }
        }
        g.b.build_return(None)?;
        Ok(fv)
    }

    /// `i1 @"aether.eq.N"(ptr, ptr)`: `==` on two values of type `t`.
    pub fn eq_fn(&mut self, t: &Ty) -> R<FunctionValue<'ctx>> {
        if let Some(f) = self.eqs.get(t) {
            return Ok(*f);
        }
        let name = format!("aether.eq.{}", self.eqs.len());
        let fv = self.module.add_function(
            &name,
            self.ctx
                .bool_type()
                .fn_type(&[self.ptr().into(), self.ptr().into()], false),
            Some(Linkage::Internal),
        );
        self.eqs.insert(t.clone(), fv);
        let g = Glue::new(self, fv);
        let a = fv.get_nth_param(0).unwrap().into_pointer_value();
        let b = fv.get_nth_param(1).unwrap().into_pointer_value();
        let bool_t = self.ctx.bool_type();
        // The answer so far; any difference clears it.
        let same = g.entry.build_alloca(bool_t, "same")?;
        g.b.build_store(same, bool_t.const_int(1, false))?;
        let and = |cg: &Codegen<'ctx, '_>, bld: &Builder<'ctx>, x: IntValue<'ctx>| -> R<()> {
            let s = bld.build_load(bool_t, same, "")?.into_int_value();
            let s = bld.build_and(s, x, "")?;
            bld.build_store(same, s)?;
            let _ = cg;
            Ok(())
        };
        match t {
            // References compare what they point to, as `Eq` on `&T` is
            // `T`'s (SPEC 5.6).
            Ty::Ref { inner, .. } if !matches!(**inner, Ty::Slice(_)) => {
                let eq = self.eq_fn(inner)?;
                let x = g.b.build_load(self.ptr(), a, "")?;
                let y = g.b.build_load(self.ptr(), b, "")?;
                let e = basic_int(g.b.build_call(eq, &[x.into(), y.into()], "")?);
                and(self, &g.b, e)?;
            }
            t if self.is_scalar(t) => {
                let x = load_value(self, &g.b, a, t)?;
                let y = load_value(self, &g.b, b, t)?;
                let r = scalar_binary(self, &g.b, BinOp::Eq, t, x, y)?.into_int_value();
                and(self, &g.b, r)?;
            }
            Ty::Str | Ty::Text(_) => {
                // A text starts with the same pointer and length.
                let fat = match t {
                    Ty::Str => self.fat(),
                    _ => self.list_ty(),
                };
                let load = |p: PointerValue<'ctx>| -> R<(PointerValue<'ctx>, IntValue<'ctx>)> {
                    let v = g.b.build_load(fat, p, "")?.into_struct_value();
                    Ok((
                        g.b.build_extract_value(v, 0, "")?.into_pointer_value(),
                        g.b.build_extract_value(v, 1, "")?.into_int_value(),
                    ))
                };
                let (pa, la) = load(a)?;
                let (pb, lb) = load(b)?;
                let lens = g.b.build_int_compare(IntPredicate::EQ, la, lb, "")?;
                and(self, &g.b, lens)?;
                let bytes = self.ctx.i8_type();
                let n =
                    g.b.build_select(lens, la, self.size_ty().const_zero(), "")?
                        .into_int_value();
                g.count_to(self, n, |bld, i| {
                    let x = unsafe { bld.build_in_bounds_gep(bytes, pa, &[i], "")? };
                    let y = unsafe { bld.build_in_bounds_gep(bytes, pb, &[i], "")? };
                    let x = bld.build_load(bytes, x, "")?.into_int_value();
                    let y = bld.build_load(bytes, y, "")?.into_int_value();
                    let e = bld.build_int_compare(IntPredicate::EQ, x, y, "")?;
                    and(self, bld, e)
                })?;
            }
            Ty::Array(x, n) => {
                let et = self.llty(x);
                let eq = self.eq_fn(x)?;
                let n = self.size_ty().const_int(*n, false);
                g.count_to(self, n, |bld, i| {
                    let x = unsafe { bld.build_in_bounds_gep(et, a, &[i], "")? };
                    let y = unsafe { bld.build_in_bounds_gep(et, b, &[i], "")? };
                    let e = bld.build_call(eq, &[x.into(), y.into()], "")?;
                    let e = basic_int(e);
                    and(self, bld, e)
                })?;
            }
            t if self.record_fields(t).is_some() => {
                let st = self.llty(t).into_struct_type();
                for (i, f) in self.record_fields(t).unwrap().iter().enumerate() {
                    if self.is_zst(f) {
                        continue;
                    }
                    let eq = self.eq_fn(f)?;
                    let x = g.b.build_struct_gep(st, a, i as u32, "")?;
                    let y = g.b.build_struct_gep(st, b, i as u32, "")?;
                    let e = basic_int(g.b.build_call(eq, &[x.into(), y.into()], "")?);
                    and(self, &g.b, e)?;
                }
            }
            Ty::Option(_) | Ty::Result(..) | Ty::Adt(_) => {
                let et = self.llty(t).into_struct_type();
                let tt = self.tag_ty(t);
                let ta = g.b.build_struct_gep(et, a, 0, "")?;
                let tb = g.b.build_struct_gep(et, b, 0, "")?;
                let ta = g.b.build_load(tt, ta, "")?.into_int_value();
                let tb = g.b.build_load(tt, tb, "")?.into_int_value();
                let tags = g.b.build_int_compare(IntPredicate::EQ, ta, tb, "")?;
                and(self, &g.b, tags)?;
                let differ = self.ctx.append_basic_block(fv, "differ");
                let compare = self.ctx.append_basic_block(fv, "compare");
                g.b.build_conditional_branch(tags, compare, differ)?;
                g.b.position_at_end(compare);
                let pa = g.b.build_struct_gep(et, a, 1, "")?;
                let pb = g.b.build_struct_gep(et, b, 1, "")?;
                let count = self.air.variant_count(t).unwrap_or(0);
                g.by_variant(
                    self,
                    a,
                    t,
                    |cg, bld, v| {
                        let pt = cg.payload_ty(t, v);
                        for (i, f) in cg.air.fields(t, Some(v)).iter().enumerate() {
                            if cg.is_zst(f) {
                                continue;
                            }
                            let eq = cg.eq_fn(f)?;
                            let x = bld.build_struct_gep(pt, pa, i as u32, "")?;
                            let y = bld.build_struct_gep(pt, pb, i as u32, "")?;
                            let e = basic_int(bld.build_call(eq, &[x.into(), y.into()], "")?);
                            and(cg, bld, e)?;
                        }
                        Ok(())
                    },
                    count,
                )?;
                g.b.build_unconditional_branch(differ)?;
                g.b.position_at_end(differ);
            }
            Ty::Vec(x, _) => {
                let st = self.llty(t).into_struct_type();
                let et = self.llty(x);
                let eq = self.eq_fn(x)?;
                let la = g.b.build_struct_gep(st, a, 1, "")?;
                let lb = g.b.build_struct_gep(st, b, 1, "")?;
                let la = g.b.build_load(self.size_ty(), la, "")?.into_int_value();
                let lb = g.b.build_load(self.size_ty(), lb, "")?.into_int_value();
                let lens = g.b.build_int_compare(IntPredicate::EQ, la, lb, "")?;
                and(self, &g.b, lens)?;
                let n =
                    g.b.build_select(lens, la, self.size_ty().const_zero(), "")?
                        .into_int_value();
                g.count_to(self, n, |bld, i| {
                    let x = unsafe { bld.build_in_bounds_gep(et, a, &[i], "")? };
                    let y = unsafe { bld.build_in_bounds_gep(et, b, &[i], "")? };
                    let e = basic_int(bld.build_call(eq, &[x.into(), y.into()], "")?);
                    and(self, bld, e)
                })?;
            }
            t => return Err(CgError(format!("internal error: `==` on `{t:?}`"))),
        }
        let s = g.b.build_load(bool_t, same, "")?;
        g.b.build_return(Some(&s))?;
        Ok(fv)
    }
}

pub(crate) fn basic_int(cs: inkwell::values::CallSiteValue) -> IntValue {
    match cs.try_as_basic_value() {
        inkwell::values::ValueKind::Basic(v) => v.into_int_value(),
        inkwell::values::ValueKind::Instruction(_) => unreachable!("a void call"),
    }
}

/// Building one glue function.
pub(crate) struct Glue<'ctx> {
    pub fv: FunctionValue<'ctx>,
    pub b: Builder<'ctx>,
    pub entry: Builder<'ctx>,
}

impl<'ctx> Glue<'ctx> {
    pub fn new(cg: &Codegen<'ctx, '_>, fv: FunctionValue<'ctx>) -> Glue<'ctx> {
        let start = cg.ctx.append_basic_block(fv, "start");
        let body = cg.ctx.append_basic_block(fv, "body");
        let entry = cg.ctx.create_builder();
        entry.position_at_end(start);
        // Stack slots go before this jump.
        let jump = entry.build_unconditional_branch(body).expect("positioned");
        entry.position_before(&jump);
        let b = cg.ctx.create_builder();
        b.position_at_end(body);
        Glue { fv, b, entry }
    }

    pub fn count_to(
        &self,
        cg: &Codegen<'ctx, '_>,
        n: IntValue<'ctx>,
        mut body: impl FnMut(&Builder<'ctx>, IntValue<'ctx>) -> R<()>,
    ) -> R<()> {
        let it = n.get_type();
        let i = self.entry.build_alloca(it, "i")?;
        self.b.build_store(i, it.const_zero())?;
        let head = cg.ctx.append_basic_block(self.fv, "loop");
        let step = cg.ctx.append_basic_block(self.fv, "loop.body");
        let done = cg.ctx.append_basic_block(self.fv, "loop.end");
        self.b.build_unconditional_branch(head)?;
        self.b.position_at_end(head);
        let iv = self.b.build_load(it, i, "")?.into_int_value();
        let more = self.b.build_int_compare(IntPredicate::ULT, iv, n, "")?;
        self.b.build_conditional_branch(more, step, done)?;
        self.b.position_at_end(step);
        body(&self.b, iv)?;
        let next = self.b.build_int_add(iv, it.const_int(1, false), "")?;
        self.b.build_store(i, next)?;
        self.b.build_unconditional_branch(head)?;
        self.b.position_at_end(done);
        Ok(())
    }

    /// Switches on the variant of the value at `ptr`, running `each` for
    /// every variant, then continues after.
    pub fn by_variant<'m>(
        &self,
        cg: &mut Codegen<'ctx, 'm>,
        ptr: PointerValue<'ctx>,
        t: &Ty,
        mut each: impl FnMut(&mut Codegen<'ctx, 'm>, &Builder<'ctx>, u32) -> R<()>,
        count: u32,
    ) -> R<()> {
        let et = cg.llty(t).into_struct_type();
        let tt = cg.tag_ty(t);
        let p = self.b.build_struct_gep(et, ptr, 0, "")?;
        let tag = self.b.build_load(tt, p, "tag")?.into_int_value();
        let discriminants: Vec<i128> = match t {
            Ty::Adt(id) => match &cg.air.adt(*id).kind {
                AdtKind::Enum { variants, .. } => variants.iter().map(|v| v.discriminant).collect(),
                _ => unreachable!(),
            },
            _ => (0..i128::from(count)).collect(),
        };
        let done = cg.ctx.append_basic_block(self.fv, "variants.end");
        let blocks: Vec<BasicBlock> = (0..count)
            .map(|v| cg.ctx.append_basic_block(self.fv, &format!("variant{v}")))
            .collect();
        let cases: Vec<_> = discriminants
            .iter()
            .zip(&blocks)
            .map(|(d, bb)| (tt.const_int(*d as u64, true), *bb))
            .collect();
        self.b.build_switch(tag, done, &cases)?;
        for (v, bb) in blocks.iter().enumerate() {
            self.b.position_at_end(*bb);
            each(cg, &self.b, v as u32)?;
            self.b.build_unconditional_branch(done)?;
        }
        self.b.position_at_end(done);
        Ok(())
    }
}
