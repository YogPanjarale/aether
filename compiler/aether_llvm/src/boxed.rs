//! `Box<T, in h>`: the address of one value in heap `h` (SPEC F.13).
//!
//! `Box.new(x)` asks the heap for `size_of(T)` bytes with
//! `aether_rt_heap_grow(heap, null, 0, size, align)`, and dropping the box
//! drops the value and gives the bytes back with `aether_rt_heap_free`.
//!
//! `Box<dyn Trait, in h>` is `{ ptr data, ptr vtable }`, as `&dyn Trait`
//! is. Every vtable starts with what dropping such a box needs, before the
//! trait's methods ([`VTABLE_HEADER`] entries):
//!
//! 0. `void drop(ptr)`, which drops the value in place (a function that
//!    does nothing for a type with nothing to drop);
//! 1. the value's size in bytes, as a pointer-sized integer;
//! 2. its alignment, the same way.

use aether_air::{HeapId, Operand, Ty};
use inkwell::builder::Builder;
use inkwell::module::Linkage;
use inkwell::values::{FunctionValue, PointerValue};

use crate::func::Fx;
use crate::{Codegen, R};

/// The entries of a vtable before the trait's methods.
pub const VTABLE_HEADER: u64 = 3;

impl<'ctx> Codegen<'ctx, '_> {
    /// What a vtable for `t` starts with: its drop, size and alignment.
    pub fn vtable_header(&mut self, t: &Ty) -> R<[PointerValue<'ctx>; 3]> {
        let drop = if self.needs_drop(t) {
            self.drop_glue(t)?
        } else {
            self.drop_nothing()
        };
        let i64t = self.ctx.i64_type();
        let as_ptr = |n: u64| i64t.const_int(n, false).const_to_pointer(self.ptr());
        Ok([
            drop.as_global_value().as_pointer_value(),
            as_ptr(self.size_of(t)),
            as_ptr(u64::from(self.align_of(t))),
        ])
    }

    /// `void @"aether.drop.nothing"(ptr)`.
    fn drop_nothing(&self) -> FunctionValue<'ctx> {
        let name = "aether.drop.nothing";
        if let Some(f) = self.module.get_function(name) {
            return f;
        }
        let fv = self.module.add_function(
            name,
            self.ctx.void_type().fn_type(&[self.ptr().into()], false),
            Some(Linkage::Internal),
        );
        let b = self.ctx.create_builder();
        b.position_at_end(self.ctx.append_basic_block(fv, "start"));
        let _ = b.build_return(None);
        fv
    }

    /// Drops the value in the slot at `slot` (SPEC F.15), with its vtable's
    /// drop.
    pub fn slot_drop(&mut self, b: &Builder<'ctx>, slot: PointerValue<'ctx>, n: u64) -> R<()> {
        let st = self.slot_ty(n);
        let table = b
            .build_load(self.ptr(), b.build_struct_gep(st, slot, 0, "")?, "vtable")?
            .into_pointer_value();
        let drop = b.build_load(self.ptr(), table, "drop")?.into_pointer_value();
        let value = b.build_struct_gep(st, slot, 1, "")?;
        let drop_ty = self.ctx.void_type().fn_type(&[self.ptr().into()], false);
        b.build_indirect_call(drop_ty, drop, &[value.into()], "")?;
        Ok(())
    }

    /// Drops the box at `boxed`: the value inside, then its memory.
    pub fn box_drop(&mut self, b: &Builder<'ctx>, boxed: PointerValue<'ctx>, inner: &Ty, h: HeapId) -> R<()> {
        let i64t = self.ctx.i64_type();
        let free = self.runtime("aether_rt_heap_free");
        if matches!(inner, Ty::Dyn(_)) {
            let st = self.closure_ty();
            let data = b.build_load(self.ptr(), b.build_struct_gep(st, boxed, 0, "")?, "data")?;
            let table = b
                .build_load(self.ptr(), b.build_struct_gep(st, boxed, 1, "")?, "vtable")?
                .into_pointer_value();
            let entry = |i: u64| -> R<PointerValue<'ctx>> {
                let at =
                    unsafe { b.build_in_bounds_gep(self.ptr(), table, &[i64t.const_int(i, false)], "")? };
                Ok(b.build_load(self.ptr(), at, "")?.into_pointer_value())
            };
            let drop = entry(0)?;
            let size = b.build_ptr_to_int(entry(1)?, i64t, "size")?;
            let align = b.build_ptr_to_int(entry(2)?, i64t, "align")?;
            let drop_ty = self.ctx.void_type().fn_type(&[self.ptr().into()], false);
            b.build_indirect_call(drop_ty, drop, &[data.into()], "")?;
            b.build_call(
                free,
                &[self.heap(h).into(), data.into(), size.into(), align.into()],
                "",
            )?;
            return Ok(());
        }
        let data = b.build_load(self.ptr(), boxed, "data")?;
        if self.needs_drop(inner) {
            let glue = self.drop_glue(inner)?;
            b.build_call(glue, &[data.into()], "")?;
        }
        let size = i64t.const_int(self.size_of(inner), false);
        let align = i64t.const_int(u64::from(self.align_of(inner)), false);
        b.build_call(
            free,
            &[self.heap(h).into(), data.into(), size.into(), align.into()],
            "",
        )?;
        Ok(())
    }
}

impl<'ctx> Fx<'_, 'ctx, '_> {
    /// `Box.new(x)` in heap `h`. With `try_`, `dest` is `Result<Box<T>,
    /// T>`, with `x` back when the heap is at its limit; otherwise the box
    /// goes through the reference in `args[1]`, `dest` is a `Bool`, and `x`
    /// is dropped when the heap is full.
    pub fn box_new(
        &mut self,
        args: &[Operand],
        h: HeapId,
        dest: PointerValue<'ctx>,
        dest_ty: &Ty,
        try_: bool,
    ) -> R<()> {
        let x = args[0].clone();
        let t = self.operand_ty(&x);
        let i64t = self.cg.ctx.i64_type();
        let p = self
            .rt(
                "aether_rt_heap_grow",
                &[
                    self.cg.heap(h).into(),
                    self.cg.ptr().const_null().into(),
                    i64t.const_zero().into(),
                    i64t.const_int(self.cg.size_of(&t), false).into(),
                    i64t.const_int(u64::from(self.cg.align_of(&t)), false).into(),
                ],
            )?
            .unwrap()
            .into_pointer_value();
        let ok = self.b.build_is_not_null(p, "")?;
        let out = if try_ {
            None
        } else {
            Some(self.scalar(&args[1])?.into_pointer_value())
        };
        let dt = dest_ty.clone();
        self.branch(
            ok,
            |fx| {
                fx.write(p, &x)?;
                match out {
                    Some(out) => {
                        fx.b.build_store(out, p)?;
                        fx.b.build_store(dest, fx.cg.ctx.i8_type().const_int(1, false))?;
                    }
                    None => {
                        fx.cg.set_variant(&fx.b, dest, &dt, 0)?;
                        let at = fx.cg.payload_field(&fx.b, dest, &dt, 0, 0)?;
                        fx.b.build_store(at, p)?;
                    }
                }
                Ok(())
            },
            |fx| {
                if try_ {
                    fx.cg.set_variant(&fx.b, dest, &dt, 1)?;
                    let at = fx.cg.payload_field(&fx.b, dest, &dt, 1, 0)?;
                    return fx.write(at, &x);
                }
                if fx.cg.needs_drop(&t) {
                    let glue = fx.cg.drop_glue(&t)?;
                    let xp = fx.operand_ptr(&x)?;
                    fx.b.build_call(glue, &[xp.into()], "")?;
                }
                fx.b.build_store(dest, fx.cg.ctx.i8_type().const_zero())?;
                Ok(())
            },
        )
    }
}
