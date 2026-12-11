//! `List<T, in h>`: `{ ptr buffer, len, capacity }`, with the buffer in a
//! heap the runtime keeps count of.
//!
//! Each heap is a global `{ i64 limit, i64 used }` (`aether.heap.N`).
//! `aether_rt_heap_grow(heap, old, old_size, new_size, align)` returns a
//! buffer of `new_size` bytes holding the old one's contents, or null if
//! the heap would pass its limit, in which case the old buffer stays.
//! `aether_rt_heap_free(heap, buffer, size, align)` gives one back.

use aether_air::{HeapId, LogPiece, Operand, Ty};
use inkwell::IntPredicate;
use inkwell::builder::Builder;
use inkwell::types::{BasicType, StructType};
use inkwell::values::{IntValue, PointerValue};

use crate::func::Fx;
use crate::{Codegen, R};

/// The first capacity a list grows to.
const FIRST_CAPACITY: u64 = 4;

impl<'ctx> Codegen<'ctx, '_> {
    /// A heap's global, made on first use.
    pub fn heap(&self, h: HeapId) -> PointerValue<'ctx> {
        let name = format!("aether.heap.{}", h.0);
        if let Some(g) = self.module.get_global(&name) {
            return g.as_pointer_value();
        }
        let i64t = self.ctx.i64_type();
        let t = self.ctx.struct_type(&[i64t.into(), i64t.into()], false);
        let g = self.module.add_global(t, None, &name);
        let limit = self.air.heaps.get(h.0 as usize).map_or(0, |h| h.limit);
        g.set_initializer(
            &t.const_named_struct(&[i64t.const_int(limit, false).into(), i64t.const_zero().into()]),
        );
        g.set_linkage(inkwell::module::Linkage::Internal);
        g.as_pointer_value()
    }

    /// `{ ptr, len, capacity }`.
    pub fn list_ty(&self) -> StructType<'ctx> {
        let size = self.size_ty();
        self.ctx
            .struct_type(&[self.ptr().into(), size.into(), size.into()], false)
    }

    /// Frees a list's buffer, after its elements have been dropped.
    pub fn list_free(&self, b: &Builder<'ctx>, list: PointerValue<'ctx>, elem: &Ty, h: HeapId) -> R<()> {
        let st = self.list_ty();
        let buf = b.build_load(self.ptr(), b.build_struct_gep(st, list, 0, "")?, "")?;
        let cap = b
            .build_load(self.size_ty(), b.build_struct_gep(st, list, 2, "")?, "")?
            .into_int_value();
        let i64t = self.ctx.i64_type();
        let cap = b.build_int_z_extend_or_bit_cast(cap, i64t, "")?;
        let bytes = b.build_int_mul(cap, i64t.const_int(self.size_of(elem), false), "")?;
        let align = i64t.const_int(u64::from(self.align_of(elem)), false);
        let free = self.runtime("aether_rt_heap_free");
        b.build_call(
            free,
            &[self.heap(h).into(), buf.into(), bytes.into(), align.into()],
            "",
        )?;
        Ok(())
    }
}

impl<'ctx> Fx<'_, 'ctx, '_> {
    /// The list a reference operand points to, its element type and heap.
    fn list(&mut self, o: &Operand) -> R<(PointerValue<'ctx>, Ty, HeapId)> {
        let Ty::Ref { inner, .. } = self.operand_ty(o) else {
            unreachable!("a list is passed by reference")
        };
        let Ty::List(elem, h) = *inner else {
            unreachable!("not a list")
        };
        Ok((self.scalar(o)?.into_pointer_value(), *elem, h))
    }

    fn list_field(&self, list: PointerValue<'ctx>, i: u32) -> R<PointerValue<'ctx>> {
        Ok(self.b.build_struct_gep(self.cg.list_ty(), list, i, "")?)
    }

    fn list_len(&self, list: PointerValue<'ctx>) -> R<IntValue<'ctx>> {
        let p = self.list_field(list, 1)?;
        Ok(self.b.build_load(self.cg.size_ty(), p, "")?.into_int_value())
    }

    /// The address of element `i`.
    fn list_at(&self, list: PointerValue<'ctx>, elem: &Ty, i: IntValue<'ctx>) -> R<PointerValue<'ctx>> {
        let buf = self
            .b
            .build_load(self.cg.ptr(), self.list_field(list, 0)?, "")?
            .into_pointer_value();
        let et = self.cg.llty(elem);
        Ok(unsafe {
            self.b
                .build_in_bounds_gep(et.as_basic_type_enum(), buf, &[i], "")?
        })
    }

    /// `List.new()`.
    pub fn list_new(&mut self, dest: PointerValue<'ctx>, elem: &Ty) -> R<()> {
        // An empty list's buffer is a non-null address with the element's
        // alignment, as for a zero-sized allocation.
        let align = u64::from(self.cg.align_of(elem));
        let size = self.cg.size_ty();
        let dangling = self
            .b
            .build_int_to_ptr(size.const_int(align, false), self.cg.ptr(), "")?;
        let st = self.cg.list_ty();
        self.b
            .build_store(self.b.build_struct_gep(st, dest, 0, "")?, dangling)?;
        self.b
            .build_store(self.b.build_struct_gep(st, dest, 1, "")?, size.const_zero())?;
        self.b
            .build_store(self.b.build_struct_gep(st, dest, 2, "")?, size.const_zero())?;
        Ok(())
    }

    /// Makes room for one more element if the list is full: true once
    /// there's room, false if the heap is at its limit.
    fn list_reserve_one(&mut self, list: PointerValue<'ctx>, elem: &Ty, h: HeapId) -> R<IntValue<'ctx>> {
        let ctx = self.cg.ctx;
        let size = self.cg.size_ty();
        let i64t = ctx.i64_type();
        let len = self.list_len(list)?;
        let cap_p = self.list_field(list, 2)?;
        let cap = self.b.build_load(size, cap_p, "")?.into_int_value();
        let full = self.b.build_int_compare(IntPredicate::EQ, len, cap, "")?;
        let start = self.b.get_insert_block().unwrap();
        let grow = ctx.append_basic_block(self.fv, "list.grow");
        let grown = ctx.append_basic_block(self.fv, "list.grown");
        let done = ctx.append_basic_block(self.fv, "list.room");
        self.b.build_conditional_branch(full, grow, done)?;

        // Double the capacity, from 4. A capacity whose size in bytes
        // doesn't fit in 63 bits fails like an exhausted heap.
        self.b.position_at_end(grow);
        let esize = self.cg.size_of(elem).max(1);
        let empty = self
            .b
            .build_int_compare(IntPredicate::EQ, cap, size.const_zero(), "")?;
        let doubled = self.b.build_int_mul(cap, size.const_int(2, false), "")?;
        let new_cap = self
            .b
            .build_select(empty, size.const_int(FIRST_CAPACITY, false), doubled, "")?
            .into_int_value();
        let new_cap64 = self.b.build_int_z_extend_or_bit_cast(new_cap, i64t, "")?;
        let max = i64t.const_int((i64::MAX as u64) / esize, false);
        let fits = self.b.build_int_compare(IntPredicate::ULE, new_cap64, max, "")?;
        let es = i64t.const_int(self.cg.size_of(elem), false);
        let old_bytes =
            self.b
                .build_int_mul(self.b.build_int_z_extend_or_bit_cast(cap, i64t, "")?, es, "")?;
        let new_bytes = self.b.build_int_mul(new_cap64, es, "")?;
        let buf_p = self.list_field(list, 0)?;
        let call = ctx.append_basic_block(self.fv, "list.alloc");
        self.b.build_conditional_branch(fits, call, done)?;
        self.b.position_at_end(call);
        let old = self.b.build_load(self.cg.ptr(), buf_p, "")?;
        let align = i64t.const_int(u64::from(self.cg.align_of(elem)), false);
        let p = self
            .rt(
                "aether_rt_heap_grow",
                &[
                    self.cg.heap(h).into(),
                    old.into(),
                    old_bytes.into(),
                    new_bytes.into(),
                    align.into(),
                ],
            )?
            .unwrap()
            .into_pointer_value();
        let ok = self.b.build_is_not_null(p, "")?;
        let store = ctx.append_basic_block(self.fv, "list.store");
        self.b.build_conditional_branch(ok, store, done)?;
        self.b.position_at_end(store);
        self.b.build_store(buf_p, p)?;
        self.b.build_store(cap_p, new_cap)?;
        self.b.build_unconditional_branch(grown)?;
        self.b.position_at_end(grown);
        self.b.build_unconditional_branch(done)?;

        self.b.position_at_end(done);
        let bool_t = ctx.bool_type();
        let phi = self.b.build_phi(bool_t, "room")?;
        phi.add_incoming(&[
            (&bool_t.const_int(1, false), start),
            (&bool_t.const_zero(), grow),
            (&bool_t.const_zero(), call),
            (&bool_t.const_int(1, false), grown),
        ]);
        Ok(phi.as_basic_value().into_int_value())
    }

    /// `list.push(x)`. With `try_`, the result is `Result<(), T>` with `x`
    /// back on failure; otherwise it's a `Bool` and `x` is dropped.
    pub fn list_push(
        &mut self,
        args: &[Operand],
        dest: PointerValue<'ctx>,
        dest_ty: &Ty,
        try_: bool,
    ) -> R<()> {
        let (list, elem, h) = self.list(&args[0])?;
        let room = self.list_reserve_one(list, &elem, h)?;
        let x = args[1].clone();
        let t = dest_ty.clone();
        self.branch(
            room,
            |fx| {
                let len = fx.list_len(list)?;
                let p = fx.list_at(list, &elem, len)?;
                fx.write(p, &x)?;
                let next = fx.b.build_int_add(len, fx.cg.size_ty().const_int(1, false), "")?;
                fx.b.build_store(fx.list_field(list, 1)?, next)?;
                if try_ {
                    fx.cg.set_variant(&fx.b, dest, &t, 0)
                } else {
                    let one = fx.cg.ctx.i8_type().const_int(1, false);
                    fx.b.build_store(dest, one)?;
                    Ok(())
                }
            },
            |fx| {
                if try_ {
                    fx.cg.set_variant(&fx.b, dest, &t, 1)?;
                    let p = fx.cg.payload_field(&fx.b, dest, &t, 1, 0)?;
                    return fx.write(p, &x);
                }
                if fx.cg.needs_drop(&elem) {
                    let glue = fx.cg.drop_glue(&elem)?;
                    let xp = fx.operand_ptr(&x)?;
                    fx.b.build_call(glue, &[xp.into()], "")?;
                }
                fx.b.build_store(dest, fx.cg.ctx.i8_type().const_zero())?;
                Ok(())
            },
        )
    }

    /// `list.pop() -> T?`: moves the last element out.
    pub fn list_pop(&mut self, args: &[Operand], dest: PointerValue<'ctx>, dest_ty: &Ty) -> R<()> {
        let (list, elem, _) = self.list(&args[0])?;
        let len = self.list_len(list)?;
        let size = self.cg.size_ty();
        let some = self
            .b
            .build_int_compare(IntPredicate::NE, len, size.const_zero(), "")?;
        let t = dest_ty.clone();
        self.branch(
            some,
            |fx| {
                let last = fx.b.build_int_sub(len, size.const_int(1, false), "")?;
                fx.b.build_store(fx.list_field(list, 1)?, last)?;
                let src = fx.list_at(list, &elem, last)?;
                fx.cg.set_variant(&fx.b, dest, &t, 1)?;
                let p = fx.cg.payload_field(&fx.b, dest, &t, 1, 0)?;
                fx.copy(p, src, &elem)
            },
            |fx| fx.cg.set_variant(&fx.b, dest, &t, 0),
        )
    }

    /// `list.len()`.
    pub fn list_length(&mut self, args: &[Operand], dest: PointerValue<'ctx>) -> R<()> {
        let (list, _, _) = self.list(&args[0])?;
        let len = self.list_len(list)?;
        self.b.build_store(dest, len)?;
        Ok(())
    }

    /// `list.get(i) -> T?`, for `Copy` elements.
    pub fn list_get(&mut self, args: &[Operand], dest: PointerValue<'ctx>, dest_ty: &Ty) -> R<()> {
        let (list, elem, _) = self.list(&args[0])?;
        let i = self.scalar(&args[1])?.into_int_value();
        let len = self.list_len(list)?;
        let inside = self.b.build_int_compare(IntPredicate::ULT, i, len, "")?;
        let t = dest_ty.clone();
        self.branch(
            inside,
            |fx| {
                let src = fx.list_at(list, &elem, i)?;
                fx.cg.set_variant(&fx.b, dest, &t, 1)?;
                let p = fx.cg.payload_field(&fx.b, dest, &t, 1, 0)?;
                fx.copy(p, src, &elem)
            },
            |fx| fx.cg.set_variant(&fx.b, dest, &t, 0),
        )
    }

    /// `&list[i]`, with `i < len`: one step of `for x in &list`.
    pub fn list_element(&mut self, args: &[Operand], dest: PointerValue<'ctx>) -> R<()> {
        let (list, elem, _) = self.list(&args[0])?;
        let i = self.scalar(&args[1])?.into_int_value();
        let p = self.list_at(list, &elem, i)?;
        self.b.build_store(dest, p)?;
        Ok(())
    }

    /// The text a reference operand points to, and its heap.
    fn text(&mut self, o: &Operand) -> R<(PointerValue<'ctx>, HeapId)> {
        let Ty::Ref { inner, .. } = self.operand_ty(o) else {
            unreachable!("a text is passed by reference")
        };
        let Ty::Text(h) = *inner else {
            unreachable!("not a text")
        };
        Ok((self.scalar(o)?.into_pointer_value(), h))
    }

    /// `t.write(...)`: the runtime formats the pieces into the text, as it
    /// would into a log line. The result is a `Bool`, or `Result<(), ()>`.
    pub fn text_write(
        &mut self,
        pieces: &[LogPiece],
        args: &[Operand],
        dest: PointerValue<'ctx>,
        dest_ty: &Ty,
    ) -> R<()> {
        let (text, h) = self.text(&args[0])?;
        let heap = self.cg.heap(h);
        self.rt("aether_rt_text_begin", &[text.into(), heap.into()])?;
        self.pieces(pieces, &args[1..])?;
        let ok = self.rt("aether_rt_text_end", &[])?.unwrap().into_int_value();
        if *dest_ty == Ty::Bool {
            self.b.build_store(dest, ok)?;
            return Ok(());
        }
        let failed = self
            .b
            .build_int_compare(IntPredicate::EQ, ok, ok.get_type().const_zero(), "")?;
        let tag = self.b.build_int_z_extend(failed, self.cg.ctx.i8_type(), "")?;
        let st = self.cg.llty(dest_ty).into_struct_type();
        self.b
            .build_store(self.b.build_struct_gep(st, dest, 0, "")?, tag)?;
        Ok(())
    }

    /// `t.len()`, in bytes.
    pub fn text_len(&mut self, args: &[Operand], dest: PointerValue<'ctx>) -> R<()> {
        let (text, _) = self.text(&args[0])?;
        let len = self.list_len(text)?;
        self.b.build_store(dest, len)?;
        Ok(())
    }

    /// `list.clear()`: drops the elements; the buffer stays.
    pub fn list_clear(&mut self, args: &[Operand]) -> R<()> {
        let (list, elem, _) = self.list(&args[0])?;
        let lenp = self.list_field(list, 1)?;
        if self.cg.needs_drop(&elem) {
            let glue = self.cg.drop_glue(&elem)?;
            let et = self.cg.llty(&elem);
            let len = self.b.build_load(self.cg.size_ty(), lenp, "")?.into_int_value();
            let buf = self.list_field(list, 0)?;
            let buf = self.b.build_load(self.cg.ptr(), buf, "")?.into_pointer_value();
            self.count_to(len, |fx, i| {
                let e = unsafe { fx.b.build_in_bounds_gep(et, buf, &[i], "")? };
                fx.b.build_call(glue, &[e.into()], "")?;
                Ok(())
            })?;
        }
        self.b.build_store(lenp, self.cg.size_ty().const_zero())?;
        Ok(())
    }

    /// `t.clear()`: the length goes to 0; the buffer stays.
    pub fn text_clear(&mut self, args: &[Operand]) -> R<()> {
        let (text, _) = self.text(&args[0])?;
        let p = self.list_field(text, 1)?;
        self.b.build_store(p, self.cg.size_ty().const_zero())?;
        Ok(())
    }
}
