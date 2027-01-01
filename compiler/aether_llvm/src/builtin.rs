//! Built-in operations.
//!
//! `Vec`, `Ring`, `clamp`, `try_from` and `from_counts` are compiled
//! inline, on the layouts in `ty.rs`. So is packet encoding, through a
//! function per packet type (`glue.rs`). Channels, pools, peripherals,
//! `log`, `clock` and `fault_log` call the runtime (`crate::RUNTIME`).

use aether_air::{Builtin, LogFormat, LogPiece, Operand, Place, Ty};
use aether_syntax::units::QuantityKind;
use inkwell::IntPredicate;
use inkwell::types::BasicType;
use inkwell::values::{BasicMetadataValueEnum, IntValue, PointerValue};

use crate::func::Fx;
use crate::{CgError, R};

/// A peripheral's handle (see `runtime/aether_rt/src/board.rs`).
pub fn peripheral_id(path: &[String]) -> Option<u32> {
    let parts: Vec<&str> = path
        .iter()
        .map(String::as_str)
        .skip_while(|p| *p == "board")
        .collect();
    match parts.as_slice() {
        ["adc1"] => Some(1),
        ["uart1"] => Some(2),
        ["uart2"] => Some(3),
        // The Shrike-Lite's USB serial port, and its pins from 64.
        ["usb"] => Some(4),
        ["pins", pin] if pin.starts_with("gpio") => {
            let n: u32 = pin["gpio".len()..].parse().ok().filter(|n| *n < 30)?;
            Some(64 + n)
        }
        ["pins", pin] => {
            let (bank, n) = pin.split_at(2);
            let n: u32 = n.parse().ok().filter(|n| *n < 16)?;
            match bank {
                "pa" => Some(16 + n),
                "pb" => Some(32 + n),
                _ => None,
            }
        }
        _ => None,
    }
}

/// The base unit a quantity prints in (SPEC 9.4).
pub fn base_unit(k: QuantityKind) -> &'static str {
    match k {
        QuantityKind::Duration => "s",
        QuantityKind::Hertz => "Hz",
        QuantityKind::Volt => "V",
        QuantityKind::Ampere => "A",
        QuantityKind::Watt => "W",
        QuantityKind::Celsius => "°C",
        QuantityKind::TempDelta => "K",
        QuantityKind::Meter => "m",
        QuantityKind::MeterPerSecond => "m/s",
        QuantityKind::Radian => "rad",
        QuantityKind::Bytes => "B",
        QuantityKind::Kilogram => "kg",
        QuantityKind::Newton => "N",
        QuantityKind::NewtonSecond => "N*s",
        QuantityKind::MeterPerSecondSquared => "m/s^2",
        QuantityKind::Pascal => "Pa",
    }
}

impl<'ctx> Fx<'_, 'ctx, '_> {
    /// Calls a runtime function.
    pub fn rt(
        &self,
        name: &str,
        args: &[BasicMetadataValueEnum<'ctx>],
    ) -> R<Option<inkwell::values::BasicValueEnum<'ctx>>> {
        let f = self.cg.runtime(name);
        let call = self.b.build_call(f, args, "")?;
        Ok(match call.try_as_basic_value() {
            inkwell::values::ValueKind::Basic(v) => Some(v),
            inkwell::values::ValueKind::Instruction(_) => None,
        })
    }

    /// The code and environment pointers of a function value.
    fn closure_parts(
        &mut self,
        f: &Operand,
    ) -> R<(
        inkwell::values::PointerValue<'ctx>,
        inkwell::values::PointerValue<'ctx>,
    )> {
        let st = self.cg.closure_ty();
        let fp = self.operand_ptr(f)?;
        let p0 = self.b.build_struct_gep(st, fp, 0, "")?;
        let code = self.b.build_load(self.cg.ptr(), p0, "code")?.into_pointer_value();
        let p1 = self.b.build_struct_gep(st, fp, 1, "")?;
        let env = self.b.build_load(self.cg.ptr(), p1, "env")?.into_pointer_value();
        Ok((code, env))
    }

    fn rt_int(&self, name: &str, args: &[BasicMetadataValueEnum<'ctx>]) -> R<IntValue<'ctx>> {
        Ok(self.rt(name, args)?.expect("a result").into_int_value())
    }

    /// `then` if `cond`, else `otherwise`; then continues after both.
    pub fn branch(
        &mut self,
        cond: IntValue<'ctx>,
        then: impl FnOnce(&mut Self) -> R<()>,
        otherwise: impl FnOnce(&mut Self) -> R<()>,
    ) -> R<()> {
        let ctx = self.cg.ctx;
        let yes = ctx.append_basic_block(self.fv, "then");
        let no = ctx.append_basic_block(self.fv, "else");
        let done = ctx.append_basic_block(self.fv, "endif");
        self.b.build_conditional_branch(cond, yes, no)?;
        self.b.position_at_end(yes);
        then(self)?;
        self.b.build_unconditional_branch(done)?;
        self.b.position_at_end(no);
        otherwise(self)?;
        self.b.build_unconditional_branch(done)?;
        self.b.position_at_end(done);
        Ok(())
    }

    /// The collection a reference operand points to: its address, element
    /// type and capacity.
    fn collection(&mut self, o: &Operand) -> R<(PointerValue<'ctx>, Ty, u64, bool)> {
        let Ty::Ref { inner, .. } = self.operand_ty(o) else {
            unreachable!("a collection is passed by reference")
        };
        let (elem, n, ring) = match *inner {
            Ty::Vec(x, n) => (*x, n, false),
            Ty::Ring(x, n) => (*x, n, true),
            t => unreachable!("not a collection: `{t:?}`"),
        };
        let ptr = self.scalar(o)?.into_pointer_value();
        Ok((ptr, elem, n, ring))
    }

    /// Element `i` of a collection's array.
    fn element(
        &self,
        coll: PointerValue<'ctx>,
        elem: &Ty,
        n: u64,
        i: IntValue<'ctx>,
    ) -> R<PointerValue<'ctx>> {
        let arr = self.cg.llty(elem).array_type(n as u32);
        let zero = self.cg.size_ty().const_zero();
        Ok(unsafe { self.b.build_in_bounds_gep(arr, coll, &[zero, i], "")? })
    }

    /// The collection's struct type, for its length (and head).
    fn coll_field(
        &self,
        coll: PointerValue<'ctx>,
        t: &Ty,
        i: u32,
    ) -> R<(PointerValue<'ctx>, inkwell::types::IntType<'ctx>)> {
        let st = self.cg.llty(t).into_struct_type();
        let p = self.b.build_struct_gep(st, coll, i, "")?;
        Ok((p, st.get_field_type_at_index(i).unwrap().into_int_type()))
    }

    /// A ring's length and head, as `i64`.
    fn ring_state(&self, coll: PointerValue<'ctx>, t: &Ty) -> R<(IntValue<'ctx>, IntValue<'ctx>)> {
        let (hp, it) = self.coll_field(coll, t, 1)?;
        let (lp, _) = self.coll_field(coll, t, 2)?;
        let size = self.cg.size_ty();
        let head = self.b.build_load(it, hp, "")?.into_int_value();
        let len = self.b.build_load(it, lp, "")?.into_int_value();
        Ok((
            self.b.build_int_z_extend(head, size, "")?,
            self.b.build_int_z_extend(len, size, "")?,
        ))
    }

    /// The channel a handle from `core_channel` stands for.
    fn handle_ptr(&mut self, handle: &Operand) -> R<PointerValue<'ctx>> {
        let h = self.scalar(handle)?.into_int_value();
        Ok(self
            .b
            .build_int_to_ptr(h, self.cg.ctx.ptr_type(Default::default()), "")?)
    }

    /// Compiles a built-in operation. Returns the status of one that can
    /// raise (`tick`), as an `i1`.
    pub fn builtin(&mut self, b: &Builtin, args: &[Operand], dest: &Place) -> R<Option<IntValue<'ctx>>> {
        let ctx = self.cg.ctx;
        let size = self.cg.size_ty();
        let d = self.place(dest)?;
        match b {
            Builtin::Send(c) | Builtin::TrySend(c) | Builtin::CoreSend(c) | Builtin::CoreTrySend(c) => {
                // A channel between cores comes as its handle, first.
                let (ch, args) = match b {
                    Builtin::Send(_) | Builtin::TrySend(_) => (self.cg.channels[c], args),
                    _ => (self.handle_ptr(&args[0])?, &args[1..]),
                };
                let value = self.operand_ptr(&args[0])?;
                let name = match b {
                    Builtin::Send(_) => "aether_rt_send",
                    Builtin::TrySend(_) => "aether_rt_try_send",
                    Builtin::CoreSend(_) => "aether_rt_core_send",
                    _ => "aether_rt_core_try_send",
                };
                let status = self.rt_int(name, &[ch.into(), value.into()])?;
                if let Ty::Result(..) = &d.ty {
                    // `Err(Full(x))`: the caller keeps `x`.
                    let full = self.b.build_int_compare(
                        IntPredicate::NE,
                        status,
                        status.get_type().const_zero(),
                        "",
                    )?;
                    let t = d.ty.clone();
                    let elem = self.operand_ty(&args[0]);
                    self.branch(
                        full,
                        |fx| {
                            fx.cg.set_variant(&fx.b, d.ptr, &t, 1)?;
                            let p = fx.cg.payload_field(&fx.b, d.ptr, &t, 1, 0)?;
                            fx.copy(p, value, &elem)
                        },
                        |fx| fx.cg.set_variant(&fx.b, d.ptr, &t, 0),
                    )?;
                }
            }
            Builtin::CoreChannel(c) => {
                let template = self.cg.core_channels[c];
                let core = self.scalar(&args[0])?;
                let p = self
                    .rt("aether_rt_core_channel", &[template.into(), core.into()])?
                    .unwrap()
                    .into_pointer_value();
                let h = self.b.build_ptr_to_int(p, ctx.i64_type(), "")?;
                self.b.build_store(d.ptr, h)?;
            }
            Builtin::ReplyReserve(c) => {
                // A ticket is never 0, which stands for none.
                let r = self.cg.replies[c];
                let ticket = self.rt_int("aether_rt_reply_reserve", &[r.into()])?;
                let p = self.cg.payload_field(&self.b, d.ptr, &d.ty, 1, 0)?;
                self.b.build_store(p, ticket)?;
                let some =
                    self.b
                        .build_int_compare(IntPredicate::NE, ticket, ctx.i64_type().const_zero(), "")?;
                let tag = self.b.build_int_z_extend(some, ctx.i8_type(), "")?;
                let et = self.cg.llty(&d.ty).into_struct_type();
                let tp = self.b.build_struct_gep(et, d.ptr, 0, "")?;
                self.b.build_store(tp, tag)?;
            }
            Builtin::ReplyAnswer(c) => {
                let r = self.cg.replies[c];
                let ticket = self.scalar(&args[0])?;
                let value = self.operand_ptr(&args[1])?;
                let ok = self.rt_int("aether_rt_reply_answer", &[r.into(), ticket.into(), value.into()])?;
                self.b.build_store(d.ptr, ok)?;
            }
            Builtin::ReplyOwns(c) => {
                let r = self.cg.replies[c];
                let ticket = self.scalar(&args[0])?;
                let ok = self.rt_int("aether_rt_reply_owns", &[r.into(), ticket.into()])?;
                self.b.build_store(d.ptr, ok)?;
            }
            Builtin::ReplyWait(c) => {
                let r = self.cg.replies[c];
                let ticket = self.scalar(&args[0])?;
                let p = self.cg.payload_field(&self.b, d.ptr, &d.ty, 1, 0)?;
                let got = self.rt_int("aether_rt_reply_wait", &[r.into(), ticket.into(), p.into()])?;
                let et = self.cg.llty(&d.ty).into_struct_type();
                let tp = self.b.build_struct_gep(et, d.ptr, 0, "")?;
                self.b.build_store(tp, got)?;
            }
            Builtin::CoreId | Builtin::CoreCount => {
                let f = if matches!(b, Builtin::CoreId) {
                    "aether_rt_core_id"
                } else {
                    "aether_rt_core_count"
                };
                let n = self.rt(f, &[])?.unwrap();
                self.b.build_store(d.ptr, n)?;
            }
            Builtin::Take(c) => {
                let ch = self.cg.channels[c];
                self.rt("aether_rt_take", &[ch.into(), d.ptr.into()])?;
            }
            Builtin::TryRecv(c) | Builtin::Recv(c) | Builtin::CoreTryRecv(c) | Builtin::CoreRecv(c) => {
                let ch = match b {
                    Builtin::TryRecv(_) | Builtin::Recv(_) => self.cg.channels[c],
                    _ => self.handle_ptr(&args[0])?,
                };
                let p = self.cg.payload_field(&self.b, d.ptr, &d.ty, 1, 0)?;
                let f = match b {
                    Builtin::Recv(_) => "aether_rt_recv",
                    Builtin::TryRecv(_) => "aether_rt_try_recv",
                    Builtin::CoreRecv(_) => "aether_rt_core_recv",
                    _ => "aether_rt_core_try_recv",
                };
                let got = self.rt_int(f, &[ch.into(), p.into()])?;
                let et = self.cg.llty(&d.ty).into_struct_type();
                let tp = self.b.build_struct_gep(et, d.ptr, 0, "")?;
                self.b.build_store(tp, got)?;
            }
            Builtin::PoolTake(p) => {
                let pool = self.cg.pools[p];
                let slot = self
                    .rt("aether_rt_pool_take", &[pool.into()])?
                    .unwrap()
                    .into_pointer_value();
                let none = self.b.build_is_null(slot, "")?;
                let t = d.ty.clone();
                let init = args[0].clone();
                self.branch(
                    none,
                    |fx| {
                        // `init` is dropped.
                        let it = fx.operand_ty(&init);
                        if fx.cg.needs_drop(&it) {
                            let glue = fx.cg.drop_glue(&it)?;
                            let ip = fx.operand_ptr(&init)?;
                            fx.b.build_call(glue, &[ip.into()], "")?;
                        }
                        fx.cg.set_variant(&fx.b, d.ptr, &t, 0)
                    },
                    |fx| {
                        fx.write(slot, &init)?;
                        fx.cg.set_variant(&fx.b, d.ptr, &t, 1)?;
                        let p = fx.cg.payload_field(&fx.b, d.ptr, &t, 1, 0)?;
                        fx.b.build_store(p, slot)?;
                        Ok(())
                    },
                )?;
            }
            Builtin::VecNew | Builtin::RingNew => {
                let st = self.cg.llty(&d.ty).into_struct_type();
                for i in 1..st.count_fields() {
                    let p = self.b.build_struct_gep(st, d.ptr, i, "")?;
                    let it = st.get_field_type_at_index(i).unwrap().into_int_type();
                    self.b.build_store(p, it.const_zero())?;
                }
            }
            Builtin::VecPush => {
                let (v, elem, n, _) = self.collection(&args[0])?;
                let vt = Ty::Vec(Box::new(elem.clone()), n);
                let (lp, it) = self.coll_field(v, &vt, 1)?;
                let len = self.b.build_load(it, lp, "")?.into_int_value();
                let room = self
                    .b
                    .build_int_compare(IntPredicate::ULT, len, size.const_int(n, false), "")?;
                let t = d.ty.clone();
                let x = args[1].clone();
                self.branch(
                    room,
                    |fx| {
                        let p = fx.element(v, &elem, n, len)?;
                        fx.write(p, &x)?;
                        let next = fx.b.build_int_add(len, size.const_int(1, false), "")?;
                        fx.b.build_store(lp, next)?;
                        fx.cg.set_variant(&fx.b, d.ptr, &t, 0)
                    },
                    |fx| {
                        fx.cg.set_variant(&fx.b, d.ptr, &t, 1)?;
                        let p = fx.cg.payload_field(&fx.b, d.ptr, &t, 1, 0)?;
                        fx.write(p, &x)
                    },
                )?;
            }
            Builtin::BoxNew(h) | Builtin::BoxTryNew(h) => {
                let t = d.ty.clone();
                self.box_new(args, *h, d.ptr, &t, matches!(b, Builtin::BoxTryNew(_)))?;
            }
            Builtin::ListNew => {
                let Ty::List(elem, _) = &d.ty else {
                    unreachable!("`List.new` makes a list")
                };
                let elem = (**elem).clone();
                self.list_new(d.ptr, &elem)?;
            }
            Builtin::ListPush | Builtin::ListTryPush => {
                let t = d.ty.clone();
                self.list_push(args, d.ptr, &t, matches!(b, Builtin::ListTryPush))?;
            }
            Builtin::ListPop => {
                let t = d.ty.clone();
                self.list_pop(args, d.ptr, &t)?;
            }
            Builtin::ListLen => self.list_length(args, d.ptr)?,
            Builtin::ListGet => {
                let t = d.ty.clone();
                self.list_get(args, d.ptr, &t)?;
            }
            Builtin::ListAt => self.list_element(args, d.ptr)?,
            Builtin::TextNew => self.list_new(d.ptr, &Ty::Int(aether_air::IntTy::U8))?,
            Builtin::TextWrite { pieces } | Builtin::TextTryWrite { pieces } => {
                let t = d.ty.clone();
                self.text_write(pieces, args, d.ptr, &t)?;
            }
            Builtin::TextLen => self.text_len(args, d.ptr)?,
            Builtin::ListClear => self.list_clear(args)?,
            Builtin::MapClear => self.map_clear(args)?,
            Builtin::MapNew => self.map_new(d.ptr)?,
            Builtin::MapInsert | Builtin::MapTryInsert => {
                let t = d.ty.clone();
                self.map_insert(args, d.ptr, &t, matches!(b, Builtin::MapTryInsert))?;
            }
            Builtin::MapGet | Builtin::MapContains => {
                let t = d.ty.clone();
                self.map_lookup(args, d.ptr, &t)?;
            }
            Builtin::MapRemove => {
                let t = d.ty.clone();
                self.map_remove(args, d.ptr, &t)?;
            }
            Builtin::MapLen => self.map_len(args, d.ptr)?,
            Builtin::GroupLen => {
                let g = self.scalar(&args[0])?;
                let n = self.rt("aether_rt_group_len", &[g.into()])?.unwrap();
                self.b.build_store(d.ptr, n)?;
            }
            Builtin::MapAt => self.map_at(args, d.ptr)?,
            Builtin::TextClear => self.text_clear(args)?,
            Builtin::VecLen => {
                let (v, elem, n, _) = self.collection(&args[0])?;
                let (lp, it) = self.coll_field(v, &Ty::Vec(Box::new(elem), n), 1)?;
                let len = self.b.build_load(it, lp, "")?;
                self.b.build_store(d.ptr, len)?;
            }
            Builtin::RingLen => {
                let (r, elem, n, _) = self.collection(&args[0])?;
                let (_, len) = self.ring_state(r, &Ty::Ring(Box::new(elem), n))?;
                self.b.build_store(d.ptr, len)?;
            }
            Builtin::VecGet => {
                let (v, elem, n, _) = self.collection(&args[0])?;
                let i = self.scalar(&args[1])?.into_int_value();
                let (lp, it) = self.coll_field(v, &Ty::Vec(Box::new(elem.clone()), n), 1)?;
                let len = self.b.build_load(it, lp, "")?.into_int_value();
                let inside = self.b.build_int_compare(IntPredicate::ULT, i, len, "")?;
                let t = d.ty.clone();
                self.branch(
                    inside,
                    |fx| {
                        let src = fx.element(v, &elem, n, i)?;
                        fx.cg.set_variant(&fx.b, d.ptr, &t, 1)?;
                        let p = fx.cg.payload_field(&fx.b, d.ptr, &t, 1, 0)?;
                        fx.copy(p, src, &elem)
                    },
                    |fx| fx.cg.set_variant(&fx.b, d.ptr, &t, 0),
                )?;
            }
            Builtin::VecAt => {
                let (v, elem, n, _) = self.collection(&args[0])?;
                let i = self.scalar(&args[1])?.into_int_value();
                let p = self.element(v, &elem, n, i)?;
                self.b.build_store(d.ptr, p)?;
            }
            Builtin::RingAt => {
                let (r, elem, n, _) = self.collection(&args[0])?;
                let i = self.scalar(&args[1])?.into_int_value();
                let (head, _) = self.ring_state(r, &Ty::Ring(Box::new(elem.clone()), n))?;
                let at = self.b.build_int_add(head, i, "")?;
                let at = self.b.build_int_unsigned_rem(at, size.const_int(n, false), "")?;
                let p = self.element(r, &elem, n, at)?;
                self.b.build_store(d.ptr, p)?;
            }
            Builtin::RingPushOverwrite => {
                let (r, elem, n, _) = self.collection(&args[0])?;
                let rt = Ty::Ring(Box::new(elem.clone()), n);
                let (head, len) = self.ring_state(r, &rt)?;
                let (hp, it) = self.coll_field(r, &rt, 1)?;
                let (lp, _) = self.coll_field(r, &rt, 2)?;
                let cap = size.const_int(n, false);
                let one = size.const_int(1, false);
                let room = self.b.build_int_compare(IntPredicate::ULT, len, cap, "")?;
                let x = args[1].clone();
                self.branch(
                    room,
                    |fx| {
                        let at = fx.b.build_int_add(head, len, "")?;
                        let at = fx.b.build_int_unsigned_rem(at, cap, "")?;
                        let p = fx.element(r, &elem, n, at)?;
                        fx.write(p, &x)?;
                        let len = fx.b.build_int_add(len, one, "")?;
                        fx.b.build_store(lp, fx.b.build_int_truncate(len, it, "")?)?;
                        Ok(())
                    },
                    |fx| {
                        // Full: the oldest goes.
                        let p = fx.element(r, &elem, n, head)?;
                        if fx.cg.needs_drop(&elem) {
                            let glue = fx.cg.drop_glue(&elem)?;
                            fx.b.build_call(glue, &[p.into()], "")?;
                        }
                        fx.write(p, &x)?;
                        let next = fx.b.build_int_add(head, one, "")?;
                        let next = fx.b.build_int_unsigned_rem(next, cap, "")?;
                        fx.b.build_store(hp, fx.b.build_int_truncate(next, it, "")?)?;
                        Ok(())
                    },
                )?;
            }
            Builtin::Peripheral(path) => {
                let id = peripheral_id(path)
                    .ok_or_else(|| CgError(format!("internal error: no peripheral `{}`", path.join("."))))?;
                let h = self.rt_int(
                    "aether_rt_peripheral",
                    &[ctx.i32_type().const_int(u64::from(id), false).into()],
                )?;
                self.b.build_store(d.ptr, h)?;
            }
            Builtin::AdcRead => {
                let adc = self.scalar(&args[0])?.into_pointer_value();
                let h = self.b.build_load(ctx.i64_type(), adc, "")?;
                let ch = self.scalar(&args[1])?;
                let value = self.cg.payload_field(&self.b, d.ptr, &d.ty, 0, 0)?;
                let status = self.rt_int("aether_rt_adc_read", &[h.into(), ch.into(), value.into()])?;
                self.status_result(&d.ty, d.ptr, status)?;
            }
            Builtin::UartRead => {
                let uart = self.scalar(&args[0])?.into_pointer_value();
                let h = self.b.build_load(ctx.i64_type(), uart, "")?;
                let fat = self.operand_ptr(&args[1])?;
                let fat = self.b.build_load(self.cg.fat(), fat, "")?.into_struct_value();
                let ptr = self.b.build_extract_value(fat, 0, "")?;
                let len = self.b.build_extract_value(fat, 1, "")?;
                let n = self.cg.payload_field(&self.b, d.ptr, &d.ty, 0, 0)?;
                let status = self.rt_int(
                    "aether_rt_uart_read",
                    &[h.into(), ptr.into(), len.into(), n.into()],
                )?;
                self.status_result(&d.ty, d.ptr, status)?;
            }
            Builtin::UartWrite => {
                let uart = self.scalar(&args[0])?.into_pointer_value();
                let h = self.b.build_load(ctx.i64_type(), uart, "")?;
                let fat = self.operand_ptr(&args[1])?;
                let fat = self.b.build_load(self.cg.fat(), fat, "")?.into_struct_value();
                let ptr = self.b.build_extract_value(fat, 0, "")?;
                let len = self.b.build_extract_value(fat, 1, "")?;
                let status = self.rt_int("aether_rt_uart_write", &[h.into(), ptr.into(), len.into()])?;
                self.status_result(&d.ty, d.ptr, status)?;
            }
            Builtin::PinIntoOutput => {
                let pin = self.scalar(&args[0])?;
                let h = self.rt_int("aether_rt_pin_into_output", &[pin.into()])?;
                self.b.build_store(d.ptr, h)?;
            }
            Builtin::PinSetLow | Builtin::PinSetHigh | Builtin::PinToggle => {
                let pin = self.scalar(&args[0])?.into_pointer_value();
                let h = self.b.build_load(ctx.i64_type(), pin, "")?;
                let op = match b {
                    Builtin::PinSetLow => 0,
                    Builtin::PinSetHigh => 1,
                    _ => 2,
                };
                self.rt(
                    "aether_rt_pin_set",
                    &[h.into(), ctx.i8_type().const_int(op, false).into()],
                )?;
            }
            Builtin::Log { level, pieces } => self.log(level, pieces, args)?,
            Builtin::ClockNow => {
                let t = self.rt_int("aether_rt_clock_now", &[])?;
                self.b.build_store(d.ptr, t)?;
            }
            Builtin::WaitUntil => {
                let until = self.scalar(&args[0])?;
                let ready = self.rt_int("aether_rt_wait_until", &[until.into()])?;
                self.b.build_store(d.ptr, ready)?;
            }
            Builtin::WaitSignal => {
                let key = self.scalar(&args[0])?;
                let ready = self.rt_int("aether_rt_wait_signal", &[key.into()])?;
                self.b.build_store(d.ptr, ready)?;
            }
            Builtin::Par(id) => {
                let env = self.scalar(&args[0])?;
                let n = self.scalar(&args[1])?;
                let body = self.cg.fns[id.0 as usize].as_global_value().as_pointer_value();
                let r = self.rt_int("aether_rt_par", &[n.into(), body.into(), env.into()])?;
                let raised = self
                    .b
                    .build_int_compare(IntPredicate::NE, r, r.get_type().const_zero(), "")?;
                return Ok(Some(raised));
            }
            // SPEC F.11: the runtime calls the scope's closure, then runs
            // the threads it spawned.
            Builtin::ThreadScope => {
                let (code, env) = self.closure_parts(&args[0])?;
                let r = self.rt_int("aether_rt_scope", &[code.into(), env.into()])?;
                let raised = self
                    .b
                    .build_int_compare(IntPredicate::NE, r, r.get_type().const_zero(), "")?;
                return Ok(Some(raised));
            }
            // The runtime copies the environment, which the thread may
            // outlive where it's written.
            Builtin::Spawn(id) => {
                let scope = self.scalar(&args[0])?;
                let (code, env) = self.closure_parts(&args[1])?;
                let size = match self.cg.air.functions[id.0 as usize].locals.get(1).map(|l| &l.ty) {
                    Some(Ty::Ref { inner, .. }) => self.cg.size_of(inner),
                    _ => 0,
                };
                let size = self.cg.ctx.i64_type().const_int(size, false);
                self.rt(
                    "aether_rt_spawn",
                    &[scope.into(), code.into(), env.into(), size.into()],
                )?;
            }
            // A loop step's tick. A web page has no deadlines, so it has
            // none. A native program ticks only when the runtime says it has
            // work (`aether_rt_ticking`): a load and a branch at each step,
            // rather than a call LLVM can't see through. The simulator and
            // the board preempt at every tick.
            Builtin::Tick if self.cg.target == aether_air::backend::Target::Wasm32 => {
                return Ok(Some(self.cg.ctx.bool_type().const_zero()));
            }
            Builtin::Tick if self.cg.target != aether_air::backend::Target::Host => {
                let r = self.rt_int(crate::RT_TICK, &[])?;
                let stop = self
                    .b
                    .build_int_compare(IntPredicate::NE, r, r.get_type().const_zero(), "")?;
                return Ok(Some(stop));
            }
            Builtin::Tick => {
                let ctx = self.cg.ctx;
                let i32t = ctx.i32_type();
                // Read once as the function starts: one thread runs every
                // task to completion, so it can't change during a call (a
                // `par` worker's ticks do nothing). Inside a loop it's then
                // a value the loop doesn't change, so LLVM can make a copy
                // of the loop without ticks.
                let ticking = match self.ticking {
                    Some(v) => v,
                    None => {
                        let flag = match self.cg.module.get_global(crate::RT_TICKING) {
                            Some(g) => g,
                            None => {
                                let g = self.cg.module.add_global(i32t, None, crate::RT_TICKING);
                                g.set_linkage(inkwell::module::Linkage::External);
                                g
                            }
                        };
                        let load = self.entry.build_load(i32t, flag.as_pointer_value(), "ticking")?;
                        let li = load.into_int_value().as_instruction().expect("a load");
                        li.set_alignment(4).map_err(|e| crate::CgError(e.to_string()))?;
                        li.set_atomic_ordering(inkwell::AtomicOrdering::Unordered)
                            .map_err(|e| crate::CgError(e.to_string()))?;
                        self.ticking = Some(load.into_int_value());
                        load.into_int_value()
                    }
                };
                let on = self
                    .b
                    .build_int_compare(IntPredicate::NE, ticking, i32t.const_zero(), "")?;
                let from = self.b.get_insert_block().expect("in a block");
                let call = ctx.append_basic_block(self.fv, "tick");
                let done = ctx.append_basic_block(self.fv, "ticked");
                self.b.build_conditional_branch(on, call, done)?;
                self.b.position_at_end(call);
                let r = self.rt_int(crate::RT_TICK, &[])?;
                let late = self
                    .b
                    .build_int_compare(IntPredicate::NE, r, r.get_type().const_zero(), "")?;
                let after = self.b.get_insert_block().expect("in a block");
                self.b.build_unconditional_branch(done)?;
                self.b.position_at_end(done);
                let stop = self.b.build_phi(ctx.bool_type(), "stop")?;
                stop.add_incoming(&[(&ctx.bool_type().const_zero(), from), (&late, after)]);
                return Ok(Some(stop.as_basic_value().into_int_value()));
            }
            Builtin::FaultLogCount => {
                let n = self.rt_int("aether_rt_fault_count", &[])?;
                self.b.build_store(d.ptr, n)?;
            }
            Builtin::Encode(id) => {
                let f = self.cg.encoder(*id)?;
                let packet = self.scalar(&args[0])?.into_pointer_value();
                let fat = self.operand_ptr(&args[1])?;
                let fat = self.b.build_load(self.cg.fat(), fat, "")?.into_struct_value();
                let ptr = self.b.build_extract_value(fat, 0, "")?;
                let len = self.b.build_extract_value(fat, 1, "")?;
                self.b
                    .build_call(f, &[packet.into(), ptr.into(), len.into(), d.ptr.into()], "")?;
            }
            Builtin::Decode(id) => {
                let f = self.cg.decoder(*id)?;
                let fat = self.operand_ptr(&args[0])?;
                let fat = self.b.build_load(self.cg.fat(), fat, "")?.into_struct_value();
                let ptr = self.b.build_extract_value(fat, 0, "")?;
                let len = self.b.build_extract_value(fat, 1, "")?;
                self.b
                    .build_call(f, &[ptr.into(), len.into(), d.ptr.into()], "")?;
            }
            Builtin::Clamp { .. } | Builtin::TryFrom { .. } | Builtin::FromCounts => {
                self.pure(b, args, &d.ty, d.ptr)?
            }
        }
        Ok(None)
    }

    /// A `Result<_, E>` from a runtime status: 0 is `Ok` (its payload
    /// written already), `k` is `Err` of `E`'s variant `k - 1`.
    fn status_result(&mut self, t: &Ty, ptr: PointerValue<'ctx>, status: IntValue<'ctx>) -> R<()> {
        let Ty::Result(_, e) = t else {
            unreachable!("not a result")
        };
        let e = (**e).clone();
        let failed =
            self.b
                .build_int_compare(IntPredicate::NE, status, status.get_type().const_zero(), "")?;
        let t2 = t.clone();
        self.branch(
            failed,
            |fx| {
                fx.cg.set_variant(&fx.b, ptr, &t2, 1)?;
                let ep = fx.cg.payload_field(&fx.b, ptr, &t2, 1, 0)?;
                // The error enum's tag is its variant index.
                let tt = fx.cg.tag_ty(&e);
                let one = status.get_type().const_int(1, false);
                let k = fx.b.build_int_sub(status, one, "")?;
                let k = fx.b.build_int_cast_sign_flag(k, tt, false, "")?;
                let et = fx.cg.llty(&e).into_struct_type();
                let tp = fx.b.build_struct_gep(et, ep, 0, "")?;
                fx.b.build_store(tp, k)?;
                Ok(())
            },
            |fx| fx.cg.set_variant(&fx.b, ptr, &t2, 0),
        )
    }

    fn log(&mut self, level: &str, pieces: &[LogPiece], args: &[Operand]) -> R<()> {
        let ctx = self.cg.ctx;
        let level = match level {
            "debug" => 0,
            "info" => 1,
            "warn" => 2,
            _ => 3,
        };
        self.rt(
            "aether_rt_log_begin",
            &[ctx.i8_type().const_int(level, false).into()],
        )?;
        self.pieces(pieces, args)?;
        self.rt("aether_rt_log_end", &[])?;
        Ok(())
    }

    /// Formats the pieces of a log line or text write, one runtime call
    /// each; `args` are references to the placeholders' values.
    pub fn pieces(&mut self, pieces: &[LogPiece], args: &[Operand]) -> R<()> {
        let ctx = self.cg.ctx;
        let mut args = args.iter();
        for piece in pieces {
            match piece {
                LogPiece::Text(s) => self.log_text(s)?,
                LogPiece::Arg { format, .. } => {
                    let a = args.next().expect("an argument per placeholder");
                    let Ty::Ref { inner, .. } = self.operand_ty(a) else {
                        unreachable!("log arguments are references")
                    };
                    let p = self.scalar(a)?.into_pointer_value();
                    match format {
                        LogFormat::Debug => {
                            let f = self.cg.debug_fn(&inner)?;
                            self.b.build_call(f, &[p.into()], "")?;
                        }
                        LogFormat::Quantity(QuantityKind::Duration) => {
                            let v = self.b.build_load(ctx.i64_type(), p, "")?;
                            self.rt("aether_rt_log_duration", &[v.into()])?;
                        }
                        LogFormat::Quantity(k) => {
                            let v = self.b.build_load(ctx.f32_type(), p, "")?.into_float_value();
                            let v = self.b.build_float_ext(v, ctx.f64_type(), "")?;
                            let unit = base_unit(*k);
                            let g = self.cg.string(unit);
                            let len = self.cg.size_ty().const_int(unit.len() as u64, false);
                            self.rt(
                                "aether_rt_log_quantity",
                                &[v.into(), g.as_pointer_value().into(), len.into()],
                            )?;
                        }
                        LogFormat::Plain => log_plain(self.cg, &self.b, p, &inner)?,
                    }
                }
            }
        }
        Ok(())
    }

    fn log_text(&mut self, s: &str) -> R<()> {
        if s.is_empty() {
            return Ok(());
        }
        let g = self.cg.string(s);
        let len = self.cg.size_ty().const_int(s.len() as u64, false);
        self.rt("aether_rt_log_text", &[g.as_pointer_value().into(), len.into()])?;
        Ok(())
    }

    /// `clamp`, `try_from` and `from_counts`: plain computations.
    fn pure(&mut self, b: &Builtin, args: &[Operand], t: &Ty, dest: PointerValue<'ctx>) -> R<()> {
        let i128t = self.cg.ctx.i128_type();
        let wide = |fx: &mut Self, o: &Operand| -> R<IntValue<'ctx>> {
            let signed = matches!(fx.operand_ty(o), Ty::Int(i) if i.signed());
            let v = fx.scalar(o)?.into_int_value();
            Ok(fx.b.build_int_cast_sign_flag(v, i128t, signed, "")?)
        };
        let bound = |v: i128| i128t.const_int_arbitrary_precision(&[v as u64, (v >> 64) as u64]);
        match b {
            Builtin::Clamp { lo, hi } => {
                let x = wide(self, &args[0])?;
                let below = self.b.build_int_compare(IntPredicate::SLT, x, bound(*lo), "")?;
                let x = self.b.build_select(below, bound(*lo), x, "")?.into_int_value();
                let above = self.b.build_int_compare(IntPredicate::SGT, x, bound(*hi), "")?;
                let x = self.b.build_select(above, bound(*hi), x, "")?.into_int_value();
                let it = self.cg.llty(t).into_int_type();
                let v = self.b.build_int_truncate(x, it, "")?;
                self.b.build_store(dest, v)?;
            }
            Builtin::TryFrom { lo, hi } => {
                let x = wide(self, &args[0])?;
                let ge = self.b.build_int_compare(IntPredicate::SGE, x, bound(*lo), "")?;
                let le = self.b.build_int_compare(IntPredicate::SLE, x, bound(*hi), "")?;
                let fits = self.b.build_and(ge, le, "")?;
                let et = self.cg.llty(t).into_struct_type();
                // `Ok` is 0 and `Err` 1.
                let tag = self.b.build_not(fits, "")?;
                let tag = self.b.build_int_z_extend(tag, self.cg.ctx.i8_type(), "")?;
                let tp = self.b.build_struct_gep(et, dest, 0, "")?;
                self.b.build_store(tp, tag)?;
                let ok = self.cg.payload_ty(t, 0);
                let it = ok.get_field_type_at_index(0).unwrap().into_int_type();
                let v = self.b.build_int_truncate(x, it, "")?;
                // `Err(RangeError.OutOfRange)` is all zeros.
                let v = self.b.build_select(fits, v, it.const_zero(), "")?;
                let vp = self.cg.payload_field(&self.b, dest, t, 0, 0)?;
                self.b.build_store(vp, v)?;
            }
            Builtin::FromCounts => {
                // `raw / (2^bits - 1) * full_scale` (SPEC 5.3).
                let f32t = self.cg.ctx.f32_type();
                let raw = self.scalar(&args[0])?.into_int_value();
                let raw = self.b.build_unsigned_int_to_float(raw, f32t, "")?;
                let fs = self.scalar(&args[1])?.into_float_value();
                let bits = self.scalar(&args[2])?.into_int_value();
                let i64t = self.cg.ctx.i64_type();
                let bits = self.b.build_int_z_extend(bits, i64t, "")?;
                let top = self.b.build_left_shift(i64t.const_int(1, false), bits, "")?;
                let top = self.b.build_int_sub(top, i64t.const_int(1, false), "")?;
                let top = self.b.build_unsigned_int_to_float(top, f32t, "")?;
                let v = self.b.build_float_div(raw, top, "")?;
                let v = self.b.build_float_mul(v, fs, "")?;
                self.b.build_store(dest, v)?;
            }
            _ => unreachable!(),
        }
        Ok(())
    }
}

/// Logs a printable value at `p` (SPEC 9.4): integers, floats, `Bool`,
/// `Char`, `Str` and `Text`, or a reference to one.
pub fn log_plain<'ctx>(
    cg: &crate::Codegen<'ctx, '_>,
    b: &inkwell::builder::Builder<'ctx>,
    p: PointerValue<'ctx>,
    t: &Ty,
) -> R<()> {
    let ctx = cg.ctx;
    let call = |name: &str, args: &[BasicMetadataValueEnum<'ctx>]| -> R<()> {
        b.build_call(cg.runtime(name), args, "")?;
        Ok(())
    };
    match t {
        Ty::Int(i) => {
            let v = b.build_load(cg.int_ty(*i), p, "")?.into_int_value();
            let v = b.build_int_cast_sign_flag(v, ctx.i64_type(), i.signed(), "")?;
            call(
                if i.signed() {
                    "aether_rt_log_i64"
                } else {
                    "aether_rt_log_u64"
                },
                &[v.into()],
            )
        }
        Ty::Float(aether_air::FloatTy::F32) => {
            let v = b.build_load(ctx.f32_type(), p, "")?;
            call("aether_rt_log_f32", &[v.into()])
        }
        Ty::Float(aether_air::FloatTy::F64) => {
            let v = b.build_load(ctx.f64_type(), p, "")?;
            call("aether_rt_log_f64", &[v.into()])
        }
        Ty::Bool => {
            let v = b.build_load(ctx.i8_type(), p, "")?;
            call("aether_rt_log_bool", &[v.into()])
        }
        Ty::Char => {
            let v = b.build_load(ctx.i32_type(), p, "")?;
            call("aether_rt_log_char", &[v.into()])
        }
        Ty::Str => {
            let v = b.build_load(cg.fat(), p, "")?.into_struct_value();
            let ptr = b.build_extract_value(v, 0, "")?;
            let len = b.build_extract_value(v, 1, "")?;
            call("aether_rt_log_text", &[ptr.into(), len.into()])
        }
        Ty::Text(_) => {
            let st = cg.list_ty();
            let ptr = b.build_load(cg.ptr(), b.build_struct_gep(st, p, 0, "")?, "")?;
            let len = b.build_load(cg.size_ty(), b.build_struct_gep(st, p, 1, "")?, "")?;
            call("aether_rt_log_text", &[ptr.into(), len.into()])
        }
        // `{x}` with `x: &T` prints the `T`, as in `for x in &v`.
        Ty::Ref { inner, .. } if !matches!(**inner, Ty::Slice(_)) => {
            let to = b.build_load(cg.ptr(), p, "")?.into_pointer_value();
            log_plain(cg, b, to, inner)
        }
        t => Err(CgError(format!("internal error: `{t:?}` isn't printable"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peripherals_are_numbered_as_the_runtime_expects() {
        let p = |s: &str| peripheral_id(&s.split('.').map(String::from).collect::<Vec<_>>());
        assert_eq!(p("board.adc1"), Some(1));
        assert_eq!(p("board.uart2"), Some(3));
        assert_eq!(p("board.pins.pa5"), Some(21));
        assert_eq!(p("board.pins.pb15"), Some(47));
        assert_eq!(p("board.pins.pc1"), None);
    }
}
