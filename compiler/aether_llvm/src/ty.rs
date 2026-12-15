//! AIR types as LLVM types (the layouts in the crate documentation).

use aether_air::{AdtId, AdtKind, FloatTy, IntTy, Ty};
use inkwell::AddressSpace;
use inkwell::builder::Builder;
use inkwell::types::{BasicType, BasicTypeEnum, FloatType, IntType, PointerType, StructType};
use inkwell::values::PointerValue;

use crate::{Codegen, R};

impl<'ctx> Codegen<'ctx, '_> {
    pub fn ptr(&self) -> PointerType<'ctx> {
        self.ctx.ptr_type(AddressSpace::default())
    }

    pub fn size_ty(&self) -> IntType<'ctx> {
        self.ctx.i64_type()
    }

    pub fn int_ty(&self, i: IntTy) -> IntType<'ctx> {
        self.bits(8 * i.bytes())
    }

    /// An integer type of `n` bits (`n` > 0).
    pub fn bits(&self, n: u32) -> IntType<'ctx> {
        let n = std::num::NonZeroU32::new(n).expect("integers have bits");
        self.ctx.custom_width_int_type(n).expect("a valid width")
    }

    pub fn float_ty(&self, f: FloatTy) -> FloatType<'ctx> {
        match f {
            FloatTy::F32 => self.ctx.f32_type(),
            FloatTy::F64 => self.ctx.f64_type(),
        }
    }

    /// The tag of an enum, `Option` or `Result`.
    pub fn tag_ty(&self, t: &Ty) -> IntType<'ctx> {
        match t {
            Ty::Adt(id) => match &self.air.adt(*id).kind {
                AdtKind::Enum { tag, .. } => self.int_ty(*tag),
                _ => unreachable!("not an enum"),
            },
            _ => self.ctx.i8_type(),
        }
    }

    /// Whether values of `t` are passed in registers.
    pub fn is_scalar(&self, t: &Ty) -> bool {
        match t {
            Ty::Int(_) | Ty::Float(_) | Ty::Bool | Ty::Char | Ty::Owned(_) | Ty::Peripheral(_) => true,
            Ty::Ref { inner, .. } | Ty::Box(inner, _) => !matches!(**inner, Ty::Slice(_) | Ty::Dyn(_)),
            _ => false,
        }
    }

    /// A scalar's type in registers: as in memory, except `Bool` is `i1`.
    pub fn value_ty(&self, t: &Ty) -> BasicTypeEnum<'ctx> {
        match t {
            Ty::Bool => self.ctx.bool_type().into(),
            t => self.llty(t),
        }
    }

    /// The type in memory.
    pub fn llty(&self, t: &Ty) -> BasicTypeEnum<'ctx> {
        let ctx = self.ctx;
        match t {
            Ty::Int(i) => self.int_ty(*i).into(),
            Ty::Float(f) => self.float_ty(*f).into(),
            Ty::Bool => ctx.i8_type().into(),
            Ty::Char => ctx.i32_type().into(),
            Ty::Str => self.fat().into(),
            Ty::Tuple(ts) => {
                let fields: Vec<BasicTypeEnum> = ts.iter().map(|t| self.llty(t)).collect();
                ctx.struct_type(&fields, false).into()
            }
            Ty::Array(x, n) => self.llty(x).array_type(*n as u32).into(),
            Ty::Ref { inner, .. } => match **inner {
                Ty::Slice(_) => self.fat().into(),
                // The value's address and its vtable's (SPEC F.12).
                Ty::Dyn(_) => self.closure_ty().into(),
                _ => self.ptr().into(),
            },
            Ty::Option(_) | Ty::Result(..) => {
                let payloads = (0..2).map(|v| self.payload_ty(t, v)).collect();
                self.tagged(self.ctx.i8_type(), payloads).into()
            }
            Ty::Vec(x, n) => ctx
                .struct_type(
                    &[self.llty(x).array_type(*n as u32).into(), self.size_ty().into()],
                    false,
                )
                .into(),
            Ty::Ring(x, n) => ctx
                .struct_type(
                    &[
                        self.llty(x).array_type(*n as u32).into(),
                        ctx.i32_type().into(),
                        ctx.i32_type().into(),
                    ],
                    false,
                )
                .into(),
            Ty::Owned(_) => self.ptr().into(),
            // A `dyn` box is the value's address and its vtable's (SPEC
            // F.13).
            Ty::Box(x, _) if matches!(**x, Ty::Dyn(_)) => self.closure_ty().into(),
            Ty::Box(..) => self.ptr().into(),
            Ty::Slot(_, n) => self.slot_ty(*n).into(),
            Ty::List(..) | Ty::Text(_) => self.list_ty().into(),
            Ty::Map(..) => self.map_ty().into(),
            Ty::Peripheral(_) => ctx.i64_type().into(),
            Ty::Adt(id) => self.adts[id].into(),
            Ty::Frame(id) => self.frames[id].into(),
            // The function's address and the environment's.
            Ty::Fn { .. } => self.closure_ty().into(),
            Ty::Never => ctx.struct_type(&[], false).into(),
            Ty::Slice(_) | Ty::Dyn(_) => unreachable!("a slice or `dyn` is only behind a reference"),
        }
    }

    /// `{ ptr, ptr }`: a function value (SPEC F.9).
    pub fn closure_ty(&self) -> StructType<'ctx> {
        self.ctx
            .struct_type(&[self.ptr().into(), self.ptr().into()], false)
    }

    /// `{ ptr vtable, [k x i64] }`: a `Slot<dyn Trait, N>`, with `N`
    /// bytes rounded up to 8 for the value (SPEC F.15).
    pub fn slot_ty(&self, n: u64) -> StructType<'ctx> {
        let words = self.ctx.i64_type().array_type(n.div_ceil(8) as u32);
        self.ctx.struct_type(&[self.ptr().into(), words.into()], false)
    }

    /// `{ ptr, i64 }`: `Str` and `&[T]`.
    pub fn fat(&self) -> StructType<'ctx> {
        self.ctx
            .struct_type(&[self.ptr().into(), self.size_ty().into()], false)
    }

    /// A variant's payload: a struct of its fields.
    pub fn payload_ty(&self, t: &Ty, v: u32) -> StructType<'ctx> {
        let fields: Vec<BasicTypeEnum> = self.air.fields(t, Some(v)).iter().map(|f| self.llty(f)).collect();
        self.ctx.struct_type(&fields, false)
    }

    /// `{ tag, [n x iA] }`: the union as large and as aligned as the
    /// largest payload.
    fn tagged(&self, tag: IntType<'ctx>, payloads: Vec<StructType<'ctx>>) -> StructType<'ctx> {
        let mut size = 0;
        let mut align = 1;
        for p in &payloads {
            size = size.max(self.td.get_abi_size(p));
            align = align.max(u64::from(self.td.get_abi_alignment(p)));
        }
        let size = size.div_ceil(align) * align;
        let unit = self.bits(8 * align as u32);
        self.ctx.struct_type(
            &[tag.into(), unit.array_type((size / align) as u32).into()],
            false,
        )
    }

    /// Makes the LLVM type of a data type, after the data types it holds.
    pub fn adt_ty(&mut self, id: AdtId) -> StructType<'ctx> {
        if let Some(t) = self.adts.get(&id) {
            return *t;
        }
        let air = self.air;
        let adt = air.adt(id);
        let mut inner = Vec::new();
        match &adt.kind {
            AdtKind::Struct(fields) => inner.extend(fields.iter().map(|f| f.ty.clone())),
            AdtKind::Packet { fields, .. } => inner.extend(fields.iter().map(|f| f.ty.clone())),
            AdtKind::Enum { variants, .. } => {
                inner.extend(variants.iter().flat_map(|v| v.fields.iter().cloned()))
            }
        }
        for t in &inner {
            let mut ids = Vec::new();
            adts_in(t, &mut ids);
            for i in ids {
                self.adt_ty(i);
            }
        }
        let named = self.ctx.opaque_struct_type(&adt.name);
        match &adt.kind {
            AdtKind::Struct(_) | AdtKind::Packet { .. } => {
                let fields: Vec<BasicTypeEnum> = inner.iter().map(|t| self.llty(t)).collect();
                named.set_body(&fields, false);
            }
            AdtKind::Enum { tag, variants, .. } => {
                let t = Ty::Adt(id);
                let payloads = (0..variants.len() as u32)
                    .map(|v| self.payload_ty(&t, v))
                    .collect();
                let body = self.tagged(self.int_ty(*tag), payloads);
                named.set_body(&body.get_field_types(), false);
            }
        }
        self.adts.insert(id, named);
        named
    }

    /// Stores the tag of variant `v` of an enum, `Option` or `Result` at
    /// `ptr`: the discriminant for enums, the index otherwise.
    pub fn set_variant(&self, b: &Builder<'ctx>, ptr: PointerValue<'ctx>, t: &Ty, v: u32) -> R<()> {
        let tag = match t {
            Ty::Adt(id) => match &self.air.adt(*id).kind {
                AdtKind::Enum { variants, .. } => variants[v as usize].discriminant,
                _ => unreachable!("not an enum"),
            },
            _ => i128::from(v),
        };
        let et = self.llty(t).into_struct_type();
        let p = b.build_struct_gep(et, ptr, 0, "")?;
        b.build_store(p, self.tag_ty(t).const_int(tag as u64, true))?;
        Ok(())
    }

    /// Field `i` of variant `v`'s payload, in the value at `ptr`.
    pub fn payload_field(
        &self,
        b: &Builder<'ctx>,
        ptr: PointerValue<'ctx>,
        t: &Ty,
        v: u32,
        i: u32,
    ) -> R<PointerValue<'ctx>> {
        let et = self.llty(t).into_struct_type();
        let payload = b.build_struct_gep(et, ptr, 1, "")?;
        Ok(b.build_struct_gep(self.payload_ty(t, v), payload, i, "")?)
    }

    pub fn size_of(&self, t: &Ty) -> u64 {
        self.td.get_abi_size(&self.llty(t))
    }

    pub fn align_of(&self, t: &Ty) -> u32 {
        self.td.get_abi_alignment(&self.llty(t))
    }

    /// Whether `t` takes no space: `()`, `!`, empty structs.
    pub fn is_zst(&self, t: &Ty) -> bool {
        !matches!(t, Ty::Slice(_)) && self.size_of(t) == 0
    }
}

/// The data types `t` holds by value.
fn adts_in(t: &Ty, out: &mut Vec<AdtId>) {
    match t {
        Ty::Adt(id) => out.push(*id),
        Ty::Tuple(ts) => ts.iter().for_each(|t| adts_in(t, out)),
        Ty::Array(x, _) | Ty::Option(x) | Ty::Vec(x, _) | Ty::Ring(x, _) => adts_in(x, out),
        Ty::Result(a, b) => {
            adts_in(a, out);
            adts_in(b, out);
        }
        _ => {}
    }
}
