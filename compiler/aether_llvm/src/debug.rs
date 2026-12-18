//! `{x:?}` in log formats: a function per type that prints a value
//! piece by piece through the runtime's log calls.
//!
//! The output follows Rust's `Debug`: `Reading { channel: 3, raw: 1500 }`,
//! `Some(4)`, `Timeout`, `[1, 2]`, `"text"`. AIR doesn't keep units inside
//! data types, so quantities in a struct print as plain numbers.

use aether_air::{AdtKind, Ty};
use inkwell::IntPredicate;
use inkwell::builder::Builder;
use inkwell::module::Linkage;
use inkwell::values::{FunctionValue, PointerValue};

use aether_syntax::units::QuantityKind;

use crate::builtin::{base_unit, log_plain};
use crate::glue::Glue;
use crate::{Codegen, R};

/// The name a value prints with: `Cell` for `obc.Cell` and for an
/// instance `obc.Cell<UInt8>`, as the type is written without arguments.
fn short(name: &str) -> &str {
    let base = name.split('<').next().unwrap_or(name);
    base.rsplit('.').next().unwrap_or(base)
}

impl<'ctx> Codegen<'ctx, '_> {
    /// Prints text in the current log line.
    fn text(&mut self, b: &Builder<'ctx>, s: &str) -> R<()> {
        if s.is_empty() {
            return Ok(());
        }
        let g = self.string(s);
        let len = self.size_ty().const_int(s.len() as u64, false);
        b.build_call(
            self.runtime("aether_rt_log_text"),
            &[g.as_pointer_value().into(), len.into()],
            "",
        )?;
        Ok(())
    }

    /// Prints the value at `p` with the type's debug function.
    fn debug_at(&mut self, b: &Builder<'ctx>, p: PointerValue<'ctx>, t: &Ty) -> R<()> {
        let f = self.debug_fn(t)?;
        b.build_call(f, &[p.into()], "")?;
        Ok(())
    }

    /// Prints the quantity at `p` with its unit, as `{x}` does.
    fn quantity_at(&mut self, b: &Builder<'ctx>, p: PointerValue<'ctx>, k: QuantityKind) -> R<()> {
        if k == QuantityKind::Duration {
            let v = b.build_load(self.ctx.i64_type(), p, "")?;
            let f = self.runtime("aether_rt_log_duration");
            b.build_call(f, &[v.into()], "")?;
            return Ok(());
        }
        let v = b.build_load(self.ctx.f32_type(), p, "")?.into_float_value();
        let v = b.build_float_ext(v, self.ctx.f64_type(), "")?;
        let unit = base_unit(k);
        let g = self.string(unit);
        let len = self.size_ty().const_int(unit.len() as u64, false);
        let f = self.runtime("aether_rt_log_quantity");
        b.build_call(f, &[v.into(), g.as_pointer_value().into(), len.into()], "")?;
        Ok(())
    }

    /// `void @"aether.debug.N"(ptr)`.
    pub fn debug_fn(&mut self, t: &Ty) -> R<FunctionValue<'ctx>> {
        if let Some(f) = self.debugs.get(t) {
            return Ok(*f);
        }
        let fv = self.module.add_function(
            &format!("aether.debug.{}", self.debugs.len()),
            self.ctx.void_type().fn_type(&[self.ptr().into()], false),
            Some(Linkage::Internal),
        );
        self.debugs.insert(t.clone(), fv);
        let g = Glue::new(self, fv);
        let p = fv.get_nth_param(0).unwrap().into_pointer_value();
        let b = &g.b;
        match t {
            Ty::Int(_) | Ty::Float(_) | Ty::Bool => log_plain(self, b, p, t)?,
            // `'A'`, as Rust's `{:?}` writes a character (SPEC 9.4).
            Ty::Char => {
                self.text(b, "'")?;
                log_plain(self, b, p, t)?;
                self.text(b, "'")?;
            }
            Ty::Str => {
                self.text(b, "\"")?;
                log_plain(self, b, p, t)?;
                self.text(b, "\"")?;
            }
            Ty::Tuple(ts) => {
                let st = self.llty(t).into_struct_type();
                self.text(b, "(")?;
                for (i, x) in ts.iter().enumerate() {
                    if i > 0 {
                        self.text(b, ", ")?;
                    }
                    let fp = b.build_struct_gep(st, p, i as u32, "")?;
                    self.debug_at(b, fp, x)?;
                }
                self.text(b, if ts.len() == 1 { ",)" } else { ")" })?;
            }
            Ty::Array(x, n) => {
                let et = self.llty(x);
                self.text(b, "[")?;
                for i in 0..*n {
                    if i > 0 {
                        self.text(b, ", ")?;
                    }
                    let idx = self.size_ty().const_int(i, false);
                    let ep = unsafe { b.build_in_bounds_gep(et, p, &[idx], "")? };
                    self.debug_at(b, ep, x)?;
                }
                self.text(b, "]")?;
            }
            Ty::Vec(x, n) | Ty::Ring(x, n) => {
                let st = self.llty(t).into_struct_type();
                let ring = matches!(t, Ty::Ring(..));
                let size = self.size_ty();
                let lp = b.build_struct_gep(st, p, if ring { 2 } else { 1 }, "")?;
                let lt = st
                    .get_field_type_at_index(if ring { 2 } else { 1 })
                    .unwrap()
                    .into_int_type();
                let len = b.build_load(lt, lp, "")?.into_int_value();
                let len = b.build_int_z_extend_or_bit_cast(len, size, "")?;
                let head = if ring {
                    let hp = b.build_struct_gep(st, p, 1, "")?;
                    let h = b.build_load(self.ctx.i32_type(), hp, "")?.into_int_value();
                    b.build_int_z_extend(h, size, "")?
                } else {
                    size.const_zero()
                };
                let et = self.llty(x);
                let f = self.debug_fn(x)?;
                let sep = self.string(", ");
                let text = self.runtime("aether_rt_log_text");
                let cap = size.const_int(*n, false);
                self.text(b, "[")?;
                g.count_to(self, len, |bld, i| {
                    let first = bld.build_int_compare(IntPredicate::EQ, i, size.const_zero(), "")?;
                    let two = size.const_int(2, false);
                    let n = bld.build_select(first, size.const_zero(), two, "")?;
                    bld.build_call(text, &[sep.as_pointer_value().into(), n.into()], "")?;
                    let at = bld.build_int_add(head, i, "")?;
                    let at = bld.build_int_unsigned_rem(at, cap, "")?;
                    let ep = unsafe { bld.build_in_bounds_gep(et, p, &[at], "")? };
                    bld.build_call(f, &[ep.into()], "")?;
                    Ok(())
                })?;
                self.text(b, "]")?;
            }
            // A slice: its pointer and length, then the elements.
            Ty::Ref { inner, .. } | Ty::Box(inner, _) if matches!(**inner, Ty::Slice(_)) => {
                let Ty::Slice(x) = &**inner else { unreachable!() };
                let fat = self.fat();
                let size = self.size_ty();
                let base = b
                    .build_load(self.ptr(), b.build_struct_gep(fat, p, 0, "")?, "")?
                    .into_pointer_value();
                let len = b
                    .build_load(size, b.build_struct_gep(fat, p, 1, "")?, "")?
                    .into_int_value();
                let et = self.llty(x);
                let f = self.debug_fn(x)?;
                let sep = self.string(", ");
                let text = self.runtime("aether_rt_log_text");
                self.text(b, "[")?;
                g.count_to(self, len, |bld, i| {
                    let first = bld.build_int_compare(IntPredicate::EQ, i, size.const_zero(), "")?;
                    let two = size.const_int(2, false);
                    let n = bld.build_select(first, size.const_zero(), two, "")?;
                    bld.build_call(text, &[sep.as_pointer_value().into(), n.into()], "")?;
                    let ep = unsafe { bld.build_in_bounds_gep(et, base, &[i], "")? };
                    bld.build_call(f, &[ep.into()], "")?;
                    Ok(())
                })?;
                self.text(b, "]")?;
            }
            Ty::Ref { inner, .. } | Ty::Owned(inner) | Ty::Box(inner, _)
                if !matches!(**inner, Ty::Slice(_) | Ty::Dyn(_)) =>
            {
                let target = b.build_load(self.ptr(), p, "")?.into_pointer_value();
                self.debug_at(b, target, inner)?;
            }
            Ty::Peripheral(name) => self.text(b, name)?,
            Ty::Adt(id) if !matches!(self.air.adt(*id).kind, AdtKind::Enum { .. }) => {
                let name = short(&self.air.adt(*id).name).to_string();
                let (names, units): (Vec<String>, Vec<Option<QuantityKind>>) = match &self.air.adt(*id).kind {
                    AdtKind::Struct(fs) => fs.iter().map(|f| (f.name.clone(), f.unit)).unzip(),
                    AdtKind::Packet { fields, .. } => fields.iter().map(|f| (f.name.clone(), f.unit)).unzip(),
                    AdtKind::Enum { .. } => unreachable!(),
                };
                let types = self.air.fields(t, None);
                let st = self.llty(t).into_struct_type();
                self.text(b, &name)?;
                if !names.is_empty() {
                    self.text(b, " { ")?;
                    for (i, (n, x)) in names.iter().zip(&types).enumerate() {
                        if i > 0 {
                            self.text(b, ", ")?;
                        }
                        self.text(b, &format!("{n}: "))?;
                        let fp = b.build_struct_gep(st, p, i as u32, "")?;
                        match units[i] {
                            Some(k) => self.quantity_at(b, fp, k)?,
                            None => self.debug_at(b, fp, x)?,
                        }
                    }
                    self.text(b, " }")?;
                }
            }
            Ty::Adt(_) | Ty::Option(_) | Ty::Result(..) => {
                let names: Vec<String> = match t {
                    Ty::Adt(id) => match &self.air.adt(*id).kind {
                        AdtKind::Enum { variants, .. } => variants.iter().map(|v| v.name.clone()).collect(),
                        _ => unreachable!(),
                    },
                    Ty::Option(_) => vec!["None".into(), "Some".into()],
                    _ => vec!["Ok".into(), "Err".into()],
                };
                let t2 = t.clone();
                g.by_variant(
                    self,
                    p,
                    t,
                    |cg, bld, v| {
                        cg.text(bld, &names[v as usize])?;
                        let fields = cg.air.fields(&t2, Some(v));
                        if fields.is_empty() {
                            return Ok(());
                        }
                        cg.text(bld, "(")?;
                        for (i, x) in fields.iter().enumerate() {
                            if i > 0 {
                                cg.text(bld, ", ")?;
                            }
                            let fp = cg.payload_field(bld, p, &t2, v, i as u32)?;
                            cg.debug_at(bld, fp, x)?;
                        }
                        cg.text(bld, ")")
                    },
                    names.len() as u32,
                )?;
            }
            _ => self.text(b, "()")?,
        }
        g.b.build_return(None)?;
        Ok(fv)
    }
}
