//! Calls into the runtime for `extern "rt"` functions, which only standard
//! modules declare (`net.tcp`, SPEC E.12).
//!
//! An `extern "rt"` function `f` is an AIR function with no blocks. Its
//! LLVM body calls the runtime's C function `aether_rt_<f's short name>`:
//!
//! | Aether | C |
//! | --- | --- |
//! | integers narrower than 32 bits, `Bool` | `i32` or `u32`, extended |
//! | `Int32` … `UInt64`, floats | as they are |
//! | `Str`, `&[T]`, `&var [T]` | a pointer, then an `i64` length in elements |
//!
//! A result narrower than 32 bits comes back as 32 and is truncated; a
//! `Bool` result is true when not 0. The runtime's functions never raise.

use inkwell::IntPredicate;
use inkwell::types::{BasicMetadataTypeEnum, BasicType, BasicTypeEnum};
use inkwell::values::{BasicMetadataValueEnum, BasicValueEnum};

use crate::func::{basic, store_value};
use crate::js::{JsTy, js_ty};
use crate::{Codegen, R};

impl<'ctx> Codegen<'ctx, '_> {
    /// The C values of a type crossing to the runtime.
    fn c_tys(&self, t: JsTy) -> Vec<BasicTypeEnum<'ctx>> {
        match t {
            JsTy::Int { bits: 64, .. } => vec![self.ctx.i64_type().into()],
            JsTy::Int { .. } | JsTy::Bool => vec![self.ctx.i32_type().into()],
            JsTy::F32 => vec![self.ctx.f32_type().into()],
            JsTy::F64 => vec![self.ctx.f64_type().into()],
            JsTy::Str | JsTy::Slice(_) => vec![
                self.ctx.ptr_type(inkwell::AddressSpace::default()).into(),
                self.ctx.i64_type().into(),
            ],
            JsTy::Unit => Vec::new(),
        }
    }

    /// The body of `extern "rt"` function `index`: convert, call
    /// `aether_rt_<name>`, convert back. It never raises.
    pub(crate) fn define_rt_import(&mut self, index: usize) -> R<()> {
        let f = &self.air.functions[index];
        let fv = self.fns[index];
        let ty = |t| js_ty(t).expect("checked by the front end");
        let params: Vec<JsTy> = (1..=f.params as usize).map(|i| ty(&f.locals[i].ty)).collect();
        let ret = ty(f.ret());
        let mut c_params: Vec<BasicMetadataTypeEnum> = Vec::new();
        for p in &params {
            c_params.extend(self.c_tys(*p).into_iter().map(BasicMetadataTypeEnum::from));
        }
        let c_ty = match self.c_tys(ret).first() {
            None => self.ctx.void_type().fn_type(&c_params, false),
            Some(t) => t.fn_type(&c_params, false),
        };
        let short = f.name.rsplit('.').next().unwrap_or(&f.name);
        let symbol = format!("aether_rt_{short}");
        let callee = self
            .module
            .get_function(&symbol)
            .unwrap_or_else(|| self.module.add_function(&symbol, c_ty, None));
        let b = self.ctx.create_builder();
        b.position_at_end(self.ctx.append_basic_block(fv, "start"));
        let has_ret = !self.is_zst(f.ret());
        let i32t = self.ctx.i32_type();
        let mut args: Vec<BasicMetadataValueEnum> = Vec::new();
        for (i, p) in params.iter().enumerate() {
            let v = fv.get_nth_param((i + has_ret as usize) as u32).unwrap();
            match p {
                JsTy::Int { bits, signed } if *bits < 32 => {
                    let v = v.into_int_value();
                    args.push(if *signed {
                        b.build_int_s_extend(v, i32t, "")?.into()
                    } else {
                        b.build_int_z_extend(v, i32t, "")?.into()
                    });
                }
                JsTy::Bool => args.push(b.build_int_z_extend(v.into_int_value(), i32t, "")?.into()),
                JsTy::Str | JsTy::Slice(_) => {
                    let fat = b
                        .build_load(self.fat(), v.into_pointer_value(), "")?
                        .into_struct_value();
                    args.push(b.build_extract_value(fat, 0, "")?.into());
                    args.push(b.build_extract_value(fat, 1, "")?.into());
                }
                _ => args.push(v.into()),
            }
        }
        let r = b.build_call(callee, &args, "")?;
        if has_ret {
            let out = fv.get_nth_param(0).unwrap().into_pointer_value();
            let v = basic(r.try_as_basic_value());
            let v: BasicValueEnum = match ret {
                JsTy::Int { bits, .. } if bits < 32 => b
                    .build_int_truncate(v.into_int_value(), self.bits(bits), "")?
                    .into(),
                JsTy::Bool => b
                    .build_int_compare(IntPredicate::NE, v.into_int_value(), i32t.const_zero(), "")?
                    .into(),
                _ => v,
            };
            store_value(self, &b, out, v, f.ret())?;
        }
        b.build_return(Some(&self.ctx.bool_type().const_zero()))?;
        Ok(())
    }
}
