//! `packet.encode(&var buf)` and `Packet.decode(bytes)` (SPEC 3.10),
//! compiled once per packet type.

use aether_air::{AdtId, AdtKind, FloatTy, IntTy, Ty};
use inkwell::builder::Builder;
use inkwell::module::Linkage;
use inkwell::values::{FunctionValue, IntValue, PointerValue};
use inkwell::{FloatPredicate, IntPredicate};

use crate::glue::Glue;
use crate::{CgError, Codegen, R};

/// The full range of an integer type.
fn range(t: IntTy) -> (i128, i128) {
    let bits = 8 * t.bytes();
    if t.signed() {
        (-(1i128 << (bits - 1)), (1i128 << (bits - 1)) - 1)
    } else {
        (0, (1i128 << bits) - 1)
    }
}

impl<'ctx> Codegen<'ctx, '_> {
    /// `void @"aether.encode.N"(ptr packet, ptr buf, i64 len, ptr result)`,
    /// where `result` is a `Result<Size, EncodeError>`.
    pub fn encoder(&mut self, id: AdtId) -> R<FunctionValue<'ctx>> {
        if let Some(f) = self.encoders.get(&id) {
            return Ok(*f);
        }
        let AdtKind::Packet {
            fields,
            apid,
            telecommand,
            sizes,
        } = &self.air.adt(id).kind
        else {
            return Err(CgError(
                "internal error: `encode` on a type that isn't a packet".into(),
            ));
        };
        let (data, wire) = sizes.ok_or_else(|| CgError("internal error: a packet without sizes".into()))?;
        let ptr = self.ptr();
        let i64t = self.ctx.i64_type();
        let fv = self.module.add_function(
            &format!("aether.encode.{}", self.encoders.len()),
            self.ctx
                .void_type()
                .fn_type(&[ptr.into(), ptr.into(), i64t.into(), ptr.into()], false),
            Some(Linkage::Internal),
        );
        self.encoders.insert(id, fv);
        let g = Glue::new(self, fv);
        let packet = fv.get_nth_param(0).unwrap().into_pointer_value();
        let buf = fv.get_nth_param(1).unwrap().into_pointer_value();
        let len = fv.get_nth_param(2).unwrap().into_int_value();
        let out = fv.get_nth_param(3).unwrap().into_pointer_value();
        // `Result<Size, EncodeError>`: `EncodeError.Range` is 0 and
        // `BufferTooSmall` 1.
        let result_ty = {
            let encode_error = self
                .air
                .adts
                .iter()
                .position(|a| a.name == "EncodeError")
                .ok_or_else(|| CgError("internal error: no `EncodeError`".into()))?;
            Ty::Result(
                Box::new(Ty::Int(IntTy::Size)),
                Box::new(Ty::Adt(AdtId(encode_error as u32))),
            )
        };
        let fail = |cg: &Codegen<'ctx, '_>, b: &Builder<'ctx>, err: u32| -> R<()> {
            cg.set_variant(b, out, &result_ty, 1)?;
            let e = cg.payload_field(b, out, &result_ty, 1, 0)?;
            let Ty::Result(_, et) = &result_ty else {
                unreachable!()
            };
            cg.set_variant(b, e, et, err)?;
            b.build_return(None)?;
            Ok(())
        };
        let ctx = self.ctx;
        let too_small = ctx.append_basic_block(fv, "too_small");
        let out_of_range = ctx.append_basic_block(fv, "out_of_range");
        let b2 = ctx.create_builder();
        b2.position_at_end(too_small);
        fail(self, &b2, 1)?;
        b2.position_at_end(out_of_range);
        fail(self, &b2, 0)?;

        let enough =
            g.b.build_int_compare(IntPredicate::UGE, len, i64t.const_int(wire, false), "")?;
        let go = ctx.append_basic_block(fv, "fields");
        g.b.build_conditional_branch(enough, go, too_small)?;
        g.b.position_at_end(go);

        // The fields, after the 6-byte header.
        let pt = self.llty(&Ty::Adt(id)).into_struct_type();
        let mut at = 6;
        for (i, f) in fields.iter().enumerate() {
            let fp = g.b.build_struct_gep(pt, packet, i as u32, "")?;
            let wire_ty = match (&f.ty, f.wire) {
                (_, Some(w)) => w,
                (Ty::Int(t), None) => *t,
                (t, None) => return Err(CgError(format!("internal error: packet field of type `{t:?}`"))),
            };
            let (lo, hi) = range(wire_ty);
            let (value, fits) = match &f.ty {
                Ty::Float(ft) => {
                    let x = g.b.build_load(self.float_ty(*ft), fp, "")?.into_float_value();
                    let f64t = ctx.f64_type();
                    let x = match ft {
                        FloatTy::F32 => g.b.build_float_ext(x, f64t, "")?,
                        FloatTy::F64 => x,
                    };
                    let x =
                        g.b.build_float_div(x, f64t.const_float(f.per.unwrap_or(1.0)), "")?;
                    // `round_half_even(value / per)`.
                    let re = inkwell::intrinsics::Intrinsic::find("llvm.roundeven")
                        .and_then(|i| i.get_declaration(&self.module, &[f64t.into()]))
                        .ok_or_else(|| CgError("internal error: no `llvm.roundeven`".into()))?;
                    let r = g.b.build_call(re, &[x.into()], "")?;
                    let r = crate::func::basic(r.try_as_basic_value()).into_float_value();
                    let ge =
                        g.b.build_float_compare(FloatPredicate::OGE, r, f64t.const_float(lo as f64), "")?;
                    let le =
                        g.b.build_float_compare(FloatPredicate::OLE, r, f64t.const_float(hi as f64), "")?;
                    let fits = g.b.build_and(ge, le, "")?;
                    let safe =
                        g.b.build_select(fits, r, f64t.const_zero(), "")?
                            .into_float_value();
                    let v = if wire_ty.signed() {
                        g.b.build_float_to_signed_int(safe, i64t, "")?
                    } else {
                        g.b.build_float_to_unsigned_int(safe, i64t, "")?
                    };
                    (v, fits)
                }
                t @ (Ty::Int(_) | Ty::Adt(_) | Ty::Bool) => {
                    let (it, signed) = match t {
                        Ty::Int(x) => (self.int_ty(*x), x.signed()),
                        Ty::Bool => (ctx.i8_type(), false),
                        _ => (self.tag_ty(t), wire_ty.signed()),
                    };
                    let p = match t {
                        Ty::Adt(_) => {
                            let et = self.llty(t).into_struct_type();
                            g.b.build_struct_gep(et, fp, 0, "")?
                        }
                        _ => fp,
                    };
                    let x = g.b.build_load(it, p, "")?.into_int_value();
                    let i128t = ctx.i128_type();
                    let wide = g.b.build_int_cast_sign_flag(x, i128t, signed, "")?;
                    let c = |v: i128| i128t.const_int_arbitrary_precision(&[v as u64, (v >> 64) as u64]);
                    let ge = g.b.build_int_compare(IntPredicate::SGE, wide, c(lo), "")?;
                    let le = g.b.build_int_compare(IntPredicate::SLE, wide, c(hi), "")?;
                    let fits = g.b.build_and(ge, le, "")?;
                    let v = g.b.build_int_cast_sign_flag(x, i64t, signed, "")?;
                    (v, fits)
                }
                t => return Err(CgError(format!("internal error: packet field of type `{t:?}`"))),
            };
            let next = ctx.append_basic_block(fv, "field");
            g.b.build_conditional_branch(fits, next, out_of_range)?;
            g.b.position_at_end(next);
            let n = u64::from(wire_ty.bytes());
            put(self, &g.b, buf, at, value, n)?;
            at += n;
        }

        // The primary header, now that the packet will be written.
        let i16t = ctx.i16_type();
        let apid = apid.unwrap_or(0);
        let seq = g.b.build_call(
            self.runtime("aether_rt_ccsds_sequence"),
            &[i16t.const_int(u64::from(apid), false).into()],
            "",
        )?;
        let seq = crate::func::basic(seq.try_as_basic_value()).into_int_value();
        let word0 = (u64::from(*telecommand) << 12) | u64::from(apid);
        put(self, &g.b, buf, 0, i64t.const_int(word0, false), 2)?;
        let seq = g.b.build_int_z_extend(seq, i64t, "")?;
        let word1 = g.b.build_or(seq, i64t.const_int(0xC000, false), "")?;
        put(self, &g.b, buf, 2, word1, 2)?;
        put(self, &g.b, buf, 4, i64t.const_int(data + 1, false), 2)?;
        // CRC over the header and the fields.
        let crc = g.b.build_call(
            self.runtime("aether_rt_crc16"),
            &[buf.into(), i64t.const_int(6 + data, false).into()],
            "",
        )?;
        let crc = crate::func::basic(crc.try_as_basic_value()).into_int_value();
        let crc = g.b.build_int_z_extend(crc, i64t, "")?;
        put(self, &g.b, buf, 6 + data, crc, 2)?;
        self.set_variant(&g.b, out, &result_ty, 0)?;
        let p = self.payload_field(&g.b, out, &result_ty, 0, 0)?;
        g.b.build_store(p, i64t.const_int(wire, false))?;
        g.b.build_return(None)?;
        Ok(fv)
    }
}

impl<'ctx> Codegen<'ctx, '_> {
    /// `void @"aether.decode.N"(ptr buf, i64 len, ptr result)`, where
    /// `result` is a `Result<P, DecodeError>`. It checks the length, the
    /// primary header (version, type, APID, sequence flags, data length) and
    /// the CRC, then reads each field; an enum or `Bool` field must hold one
    /// of its values, and an integer field must fit its type.
    pub fn decoder(&mut self, id: AdtId) -> R<FunctionValue<'ctx>> {
        if let Some(f) = self.decoders.get(&id) {
            return Ok(*f);
        }
        let AdtKind::Packet {
            fields,
            apid,
            telecommand,
            sizes,
        } = &self.air.adt(id).kind
        else {
            return Err(CgError(
                "internal error: `decode` on a type that isn't a packet".into(),
            ));
        };
        let (data, wire) = sizes.ok_or_else(|| CgError("internal error: a packet without sizes".into()))?;
        let ptr = self.ptr();
        let ctx = self.ctx;
        let i64t = ctx.i64_type();
        let fv = self.module.add_function(
            &format!("aether.decode.{}", self.decoders.len()),
            ctx.void_type()
                .fn_type(&[ptr.into(), i64t.into(), ptr.into()], false),
            Some(Linkage::Internal),
        );
        self.decoders.insert(id, fv);
        let g = Glue::new(self, fv);
        let buf = fv.get_nth_param(0).unwrap().into_pointer_value();
        let len = fv.get_nth_param(1).unwrap().into_int_value();
        let out = fv.get_nth_param(2).unwrap().into_pointer_value();
        let decode_error = self
            .air
            .adts
            .iter()
            .position(|a| a.name == "DecodeError")
            .ok_or_else(|| CgError("internal error: no `DecodeError`".into()))?;
        let result_ty = Ty::Result(
            Box::new(Ty::Adt(id)),
            Box::new(Ty::Adt(AdtId(decode_error as u32))),
        );
        // A block per error: `Length`, `Header`, `Crc`, `Range`.
        let mut errors = Vec::new();
        for (k, name) in ["length", "header", "crc", "range"].iter().enumerate() {
            let bb = ctx.append_basic_block(fv, name);
            let b = ctx.create_builder();
            b.position_at_end(bb);
            self.set_variant(&b, out, &result_ty, 1)?;
            let e = self.payload_field(&b, out, &result_ty, 1, 0)?;
            self.set_variant(&b, e, &Ty::Adt(AdtId(decode_error as u32)), k as u32)?;
            b.build_return(None)?;
            errors.push(bb);
        }
        let check = |b: &Builder<'ctx>, ok: IntValue<'ctx>, err: usize, name: &str| -> R<()> {
            let next = ctx.append_basic_block(fv, name);
            b.build_conditional_branch(ok, next, errors[err])?;
            b.position_at_end(next);
            Ok(())
        };
        let eq = |b: &Builder<'ctx>, v: IntValue<'ctx>, want: u64| {
            b.build_int_compare(IntPredicate::EQ, v, i64t.const_int(want, false), "")
        };
        // The length, then the header.
        check(&g.b, eq(&g.b, len, wire)?, 0, "header")?;
        let apid = u64::from(apid.unwrap_or(0));
        let word0 = get(self, &g.b, buf, 0, 2, false)?;
        check(
            &g.b,
            eq(&g.b, word0, (u64::from(*telecommand) << 12) | apid)?,
            1,
            "flags",
        )?;
        let word1 = get(self, &g.b, buf, 2, 2, false)?;
        let flags = g.b.build_and(word1, i64t.const_int(0xC000, false), "")?;
        check(&g.b, eq(&g.b, flags, 0xC000)?, 1, "length")?;
        let length = get(self, &g.b, buf, 4, 2, false)?;
        check(&g.b, eq(&g.b, length, data + 1)?, 1, "crc")?;
        let crc = g.b.build_call(
            self.runtime("aether_rt_crc16"),
            &[buf.into(), i64t.const_int(6 + data, false).into()],
            "",
        )?;
        let crc = crate::func::basic(crc.try_as_basic_value()).into_int_value();
        let crc = g.b.build_int_z_extend(crc, i64t, "")?;
        let sent = get(self, &g.b, buf, 6 + data, 2, false)?;
        let same = g.b.build_int_compare(IntPredicate::EQ, crc, sent, "")?;
        check(&g.b, same, 2, "fields")?;

        // The fields, after the header, into the `Ok` payload.
        let packet = self.payload_field(&g.b, out, &result_ty, 0, 0)?;
        let pt = self.llty(&Ty::Adt(id)).into_struct_type();
        let i128t = ctx.i128_type();
        let c = |v: i128| i128t.const_int_arbitrary_precision(&[v as u64, (v >> 64) as u64]);
        let mut at = 6;
        for (i, f) in fields.iter().enumerate() {
            let fp = g.b.build_struct_gep(pt, packet, i as u32, "")?;
            let wire_ty = match (&f.ty, f.wire) {
                (_, Some(w)) => w,
                (Ty::Int(t), None) => *t,
                (t, None) => return Err(CgError(format!("internal error: packet field of type `{t:?}`"))),
            };
            let n = u64::from(wire_ty.bytes());
            let v = get(self, &g.b, buf, at, n, wire_ty.signed())?;
            at += n;
            match &f.ty {
                Ty::Float(ft) => {
                    let f64t = ctx.f64_type();
                    let x = if wire_ty.signed() {
                        g.b.build_signed_int_to_float(v, f64t, "")?
                    } else {
                        g.b.build_unsigned_int_to_float(v, f64t, "")?
                    };
                    let x =
                        g.b.build_float_mul(x, f64t.const_float(f.per.unwrap_or(1.0)), "")?;
                    let x = match ft {
                        FloatTy::F32 => g.b.build_float_trunc(x, ctx.f32_type(), "")?,
                        FloatTy::F64 => x,
                    };
                    g.b.build_store(fp, x)?;
                }
                Ty::Int(t) => {
                    // The wire value must fit the field's type.
                    let (lo, hi) = range(*t);
                    let wide = g.b.build_int_cast_sign_flag(v, i128t, wire_ty.signed(), "")?;
                    let ge = g.b.build_int_compare(IntPredicate::SGE, wide, c(lo), "")?;
                    let le = g.b.build_int_compare(IntPredicate::SLE, wide, c(hi), "")?;
                    check(&g.b, g.b.build_and(ge, le, "")?, 3, "store")?;
                    let x = g.b.build_int_truncate(v, self.int_ty(*t), "")?;
                    g.b.build_store(fp, x)?;
                }
                Ty::Bool => {
                    let ok =
                        g.b.build_int_compare(IntPredicate::ULE, v, i64t.const_int(1, false), "")?;
                    check(&g.b, ok, 3, "store")?;
                    g.b.build_store(fp, g.b.build_int_truncate(v, ctx.i8_type(), "")?)?;
                }
                t @ Ty::Adt(e) => {
                    let AdtKind::Enum { variants, .. } = &self.air.adt(*e).kind else {
                        return Err(CgError(format!("internal error: packet field of type `{t:?}`")));
                    };
                    // One of the variants' discriminants.
                    let mut ok = ctx.bool_type().const_zero();
                    for var in variants {
                        let d = i64t.const_int(var.discriminant as u64, true);
                        let is = g.b.build_int_compare(IntPredicate::EQ, v, d, "")?;
                        ok = g.b.build_or(ok, is, "")?;
                    }
                    check(&g.b, ok, 3, "store")?;
                    let et = self.llty(t).into_struct_type();
                    let tag = g.b.build_struct_gep(et, fp, 0, "")?;
                    g.b.build_store(tag, g.b.build_int_truncate(v, self.tag_ty(t), "")?)?;
                }
                t => return Err(CgError(format!("internal error: packet field of type `{t:?}`"))),
            }
        }
        self.set_variant(&g.b, out, &result_ty, 0)?;
        g.b.build_return(None)?;
        Ok(fv)
    }
}

/// Reads `n` bytes at `buf + at`, big-endian, as an `i64`: sign-extended if
/// `signed`.
fn get<'ctx>(
    cg: &Codegen<'ctx, '_>,
    b: &Builder<'ctx>,
    buf: PointerValue<'ctx>,
    at: u64,
    n: u64,
    signed: bool,
) -> R<IntValue<'ctx>> {
    let i8t = cg.ctx.i8_type();
    let i64t = cg.ctx.i64_type();
    let mut v = i64t.const_zero();
    for k in 0..n {
        let p = unsafe { b.build_in_bounds_gep(i8t, buf, &[i64t.const_int(at + k, false)], "")? };
        let byte = b.build_load(i8t, p, "")?.into_int_value();
        let byte = b.build_int_z_extend(byte, i64t, "")?;
        v = b.build_left_shift(v, i64t.const_int(8, false), "")?;
        v = b.build_or(v, byte, "")?;
    }
    if signed && n < 8 {
        let bits = cg.bits(8 * n as u32);
        let narrow = b.build_int_truncate(v, bits, "")?;
        v = b.build_int_s_extend(narrow, i64t, "")?;
    }
    Ok(v)
}

/// Writes the low `n` bytes of `v` at `buf + at`, big-endian.
fn put<'ctx>(
    cg: &Codegen<'ctx, '_>,
    b: &Builder<'ctx>,
    buf: PointerValue<'ctx>,
    at: u64,
    v: IntValue<'ctx>,
    n: u64,
) -> R<()> {
    let i8t = cg.ctx.i8_type();
    let i64t = cg.ctx.i64_type();
    for k in 0..n {
        let shift = i64t.const_int(8 * (n - 1 - k), false);
        let byte = b.build_right_shift(v, shift, false, "")?;
        let byte = b.build_int_truncate(byte, i8t, "")?;
        let p = unsafe { b.build_in_bounds_gep(i8t, buf, &[i64t.const_int(at + k, false)], "")? };
        b.build_store(p, byte)?;
    }
    Ok(())
}
