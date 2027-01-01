//! Systems as data for the runtime, and the program's `main`.
//!
//! The tables match `runtime/aether_rt/src/abi.rs`, field for field. Each
//! channel gets a buffer, each pool its slots and a bitmap, and each task
//! static storage for its `owns` and `state` tuples. `aether_program`
//! points to it all, and `main` hands it to `aether_rt_main`.

use aether_air::{AdtKind, ChannelId, FaultPolicy, IntTy, Overflow, PoolId, Release, Ty};
use inkwell::AddressSpace;
use inkwell::module::Linkage;
use inkwell::types::{BasicType, BasicTypeEnum, StructType};
use inkwell::values::{BasicValueEnum, FunctionValue, GlobalValue, PointerValue, StructValue};

use crate::{Codegen, R};

impl<'ctx> Codegen<'ctx, '_> {
    fn i8(&self, v: u64) -> BasicValueEnum<'ctx> {
        self.ctx.i8_type().const_int(v, false).into()
    }

    fn i32(&self, v: u64) -> BasicValueEnum<'ctx> {
        self.ctx.i32_type().const_int(v, false).into()
    }

    fn i64(&self, v: u64) -> BasicValueEnum<'ctx> {
        self.ctx.i64_type().const_int(v, true).into()
    }

    fn f64(&self, v: f64) -> BasicValueEnum<'ctx> {
        self.ctx.f64_type().const_float(v).into()
    }

    /// A constant internal array of `ty`, or null when empty.
    fn const_table(
        &mut self,
        ty: BasicTypeEnum<'ctx>,
        items: Vec<BasicValueEnum<'ctx>>,
        name: &str,
    ) -> BasicValueEnum<'ctx> {
        if items.is_empty() {
            return self.null();
        }
        let n = items.len() as u32;
        let g = self.module.add_global(ty.array_type(n), None, name);
        let init = match ty {
            BasicTypeEnum::StructType(t) => {
                let v: Vec<StructValue> = items.into_iter().map(|i| i.into_struct_value()).collect();
                t.const_array(&v)
            }
            BasicTypeEnum::IntType(t) => {
                let v: Vec<_> = items.into_iter().map(|i| i.into_int_value()).collect();
                t.const_array(&v)
            }
            _ => unreachable!("tables hold structs and integers"),
        };
        g.set_initializer(&init);
        g.set_constant(true);
        g.set_linkage(Linkage::Internal);
        g.as_pointer_value().into()
    }

    /// Each `@ccsds` packet, for the simulator's ground side to decode
    /// (`abi::PacketType`): name, APID, kind and fields. A field has its
    /// wire type, its `per` (0 for none) and unit, and an enum's variant
    /// names by discriminant.
    fn packet_table(&mut self, air: &aether_air::Module) -> (BasicValueEnum<'ctx>, u64) {
        let (p, i8t, i32t) = (
            self.ptr().into(),
            self.ctx.i8_type().into(),
            self.ctx.i32_type().into(),
        );
        let fat: BasicTypeEnum = self.fat().into();
        let field_ty = self.table_ty(&[fat, i8t, i8t, self.ctx.f64_type().into(), fat, p, p, i32t]);
        let packet_ty = self.table_ty(&[fat, i32t, i8t, p, i32t]);
        let mut packets = Vec::new();
        for (ai, adt) in air.adts.iter().enumerate() {
            let AdtKind::Packet {
                fields,
                apid: Some(apid),
                telecommand,
                ..
            } = &adt.kind
            else {
                continue;
            };
            let mut entries = Vec::new();
            for (fi, f) in fields.iter().enumerate() {
                let (unit, names): (&str, Vec<(String, i128)>) = match &f.ty {
                    _ if f.unit.is_some() => (crate::builtin::base_unit(f.unit.unwrap()), Vec::new()),
                    Ty::Adt(id) => match &air.adt(*id).kind {
                        AdtKind::Enum { variants, .. } => (
                            "",
                            variants
                                .iter()
                                .map(|v| (v.name.clone(), v.discriminant))
                                .collect(),
                        ),
                        _ => ("", Vec::new()),
                    },
                    _ => ("", Vec::new()),
                };
                let wire = f.wire.or(match &f.ty {
                    Ty::Int(t) => Some(*t),
                    _ => None,
                });
                let (bits, signed) = match wire {
                    Some(IntTy::I8) => (8, 1),
                    Some(IntTy::I16) => (16, 1),
                    Some(IntTy::I32) => (32, 1),
                    Some(IntTy::I64) => (64, 1),
                    Some(IntTy::U8) => (8, 0),
                    Some(IntTy::U16) => (16, 0),
                    Some(IntTy::U32) => (32, 0),
                    Some(IntTy::U64 | IntTy::Size) | None => (64, 0),
                };
                let name_strs: Vec<BasicValueEnum> = names.iter().map(|(n, _)| self.str_const(n)).collect();
                let values: Vec<BasicValueEnum> = names.iter().map(|(_, d)| self.i64(*d as u64)).collect();
                let names_g = self.const_table(fat, name_strs, &format!("aether.packet.{ai}.{fi}.names"));
                let values_g = self.const_table(
                    self.ctx.i64_type().into(),
                    values,
                    &format!("aether.packet.{ai}.{fi}.values"),
                );
                let fname = self.str_const(&f.name);
                let unit = self.str_const(unit);
                entries.push(
                    field_ty
                        .const_named_struct(&[
                            fname,
                            self.i8(bits),
                            self.i8(signed),
                            self.f64(f.per.unwrap_or(0.0)),
                            unit,
                            names_g,
                            values_g,
                            self.i32(names.len() as u64),
                        ])
                        .into(),
                );
            }
            let n = entries.len() as u64;
            let fields_g = self.const_table(field_ty.into(), entries, &format!("aether.packet.{ai}.fields"));
            let short = adt.name.rsplit('.').next().unwrap_or(&adt.name).to_string();
            let name = self.str_const(&short);
            packets.push(
                packet_ty
                    .const_named_struct(&[
                        name,
                        self.i32(u64::from(*apid)),
                        self.i8(u64::from(*telecommand)),
                        fields_g,
                        self.i32(n),
                    ])
                    .into(),
            );
        }
        let n = packets.len() as u64;
        (self.const_table(packet_ty.into(), packets, "aether.packets"), n)
    }

    fn null(&self) -> BasicValueEnum<'ctx> {
        self.ptr().const_null().into()
    }

    /// A `Str` constant: `{ ptr, len }`.
    fn str_const(&mut self, s: &str) -> BasicValueEnum<'ctx> {
        let g = self.string(s);
        self.fat()
            .const_named_struct(&[g.as_pointer_value().into(), self.i64(s.len() as u64)])
            .into()
    }

    fn table_ty(&self, fields: &[BasicTypeEnum<'ctx>]) -> StructType<'ctx> {
        self.ctx.struct_type(fields, false)
    }

    fn channel_ty(&self) -> StructType<'ctx> {
        let (p, i8t, i64t) = (
            self.ptr().into(),
            self.ctx.i8_type().into(),
            self.ctx.i64_type().into(),
        );
        self.table_ty(&[self.fat().into(), i64t, i64t, i8t, p, p, i64t, i64t])
    }

    fn pool_ty(&self) -> StructType<'ctx> {
        let (p, i64t) = (self.ptr().into(), self.ctx.i64_type().into());
        self.table_ty(&[self.fat().into(), i64t, i64t, p, p])
    }

    fn task_ty(&self) -> StructType<'ctx> {
        let (p, i8t, i32t, i64t) = (
            self.ptr().into(),
            self.ctx.i8_type().into(),
            self.ctx.i32_type().into(),
            self.ctx.i64_type().into(),
        );
        self.table_ty(&[
            self.fat().into(),
            p,
            p,
            p,
            p,
            p,
            p,
            i8t,
            i64t,
            p,
            i64t,
            i32t,
            i8t,
            p,
            i8t,
            i64t,
        ])
    }

    /// An async task's frame, and two functions for the runtime:
    /// `i1 start(owns, state)` puts the body's parameters in the frame at
    /// state 0, and `i8 poll()` runs it until it returns or suspends.
    fn async_task(
        &mut self,
        si: usize,
        ti: usize,
        body: aether_air::FnId,
    ) -> R<(FunctionValue<'ctx>, FunctionValue<'ctx>)> {
        let ft = self.frames[&body];
        let ty = aether_air::Ty::Frame(body);
        let frame = self.storage(&format!("aether.frame.{si}.{ti}"), ft.into(), self.align_of(&ty));
        let frame = frame.as_pointer_value();
        let p = self.ptr();
        let start = self.module.add_function(
            &format!("aether.start.{si}.{ti}"),
            self.ctx.bool_type().fn_type(&[p.into(), p.into()], false),
            Some(Linkage::Internal),
        );
        let b = self.ctx.create_builder();
        b.position_at_end(self.ctx.append_basic_block(start, "start"));
        let at = b.build_struct_gep(ft, frame, 0, "")?;
        b.build_store(at, self.ctx.i32_type().const_zero())?;
        for i in 1..=2u32 {
            let k = self
                .frame_field(body, aether_air::Local(i))
                .expect("parameters are in the frame");
            let at = b.build_struct_gep(ft, frame, k, "")?;
            b.build_store(at, start.get_nth_param(i - 1).unwrap())?;
        }
        b.build_return(Some(&self.ctx.bool_type().const_zero()))?;
        let poll = self.module.add_function(
            &format!("aether.poll.{si}.{ti}"),
            self.ctx.i8_type().fn_type(&[], false),
            Some(Linkage::Internal),
        );
        b.position_at_end(self.ctx.append_basic_block(poll, "start"));
        let r = b.build_call(self.fns[body.0 as usize], &[frame.into()], "")?;
        b.build_return(Some(&crate::func::basic(r.try_as_basic_value())))?;
        Ok((start, poll))
    }

    /// Zeroed, writable storage for a value of type `t`.
    fn storage(&self, name: &str, t: BasicTypeEnum<'ctx>, align: u32) -> GlobalValue<'ctx> {
        let g = self.module.add_global(t, Some(AddressSpace::default()), name);
        g.set_initializer(&const_zero(t));
        g.set_linkage(Linkage::Internal);
        g.set_alignment(align.max(1));
        g
    }

    fn element(
        &self,
        array: GlobalValue<'ctx>,
        ty: StructType<'ctx>,
        len: u32,
        i: u32,
    ) -> PointerValue<'ctx> {
        let at = ty.array_type(len);
        unsafe {
            array.as_pointer_value().const_gep(
                at,
                &[
                    self.ctx.i32_type().const_zero(),
                    self.ctx.i32_type().const_int(u64::from(i), false),
                ],
            )
        }
    }

    /// The records of a system's channels, `aether.{kind}s.{si}`, each
    /// with its buffer, `aether.{kind}.{si}.{ci}`: their addresses. Those
    /// from `replies` on are reply slots (SPEC E.22), with no buffer and
    /// overflow 3; the runtime makes their slots.
    fn channel_table(
        &mut self,
        si: usize,
        kind: &str,
        list: &[aether_air::Channel],
        replies: usize,
    ) -> R<Vec<PointerValue<'ctx>>> {
        let ct = self.channel_ty();
        let mut channels: Vec<StructValue> = Vec::new();
        for (ci, ch) in list.iter().enumerate() {
            let et = self.llty(&ch.elem);
            let buffer: BasicValueEnum = if ci >= replies {
                self.null()
            } else {
                self.storage(
                    &format!("aether.{kind}.{si}.{ci}"),
                    et.array_type(ch.capacity as u32).into(),
                    self.align_of(&ch.elem),
                )
                .as_pointer_value()
                .into()
            };
            let drop = if self.needs_drop(&ch.elem) {
                self.drop_glue(&ch.elem)?
                    .as_global_value()
                    .as_pointer_value()
                    .into()
            } else {
                self.null()
            };
            let overflow = match ch.overflow {
                _ if ci >= replies => 3,
                Overflow::DropOldest => 0,
                Overflow::Reject => 1,
                Overflow::Block => 2,
            };
            let name = self.str_const(&ch.name);
            channels.push(ct.const_named_struct(&[
                name,
                self.i64(self.size_of(&ch.elem)),
                self.i64(ch.capacity),
                self.i8(overflow),
                buffer,
                drop,
                self.i64(0),
                self.i64(0),
            ]));
        }
        let g = self.module.add_global(
            ct.array_type(channels.len() as u32),
            None,
            &format!("aether.{kind}s.{si}"),
        );
        g.set_initializer(&ct.const_array(&channels));
        g.set_linkage(Linkage::Internal);
        Ok((0..channels.len())
            .map(|ci| self.element(g, ct, channels.len() as u32, ci as u32))
            .collect())
    }

    /// Channels and pools, before any function refers to them.
    pub fn declare_systems(&mut self) -> R<()> {
        let air = self.air;
        for (si, sys) in air.systems.iter().enumerate() {
            for (ci, p) in self
                .channel_table(si, "channel", &sys.channels, usize::MAX)?
                .into_iter()
                .enumerate()
            {
                let id = ChannelId {
                    system: si as u32,
                    index: ci as u32,
                };
                self.channels.insert(id, p);
            }
            // The `PerCore` channels' records, which the runtime copies for
            // each core (SPEC E.21).
            // Reply slots follow them in the same table (SPEC E.22).
            let list: Vec<aether_air::Channel> =
                sys.core_channels.iter().chain(&sys.replies).cloned().collect();
            let n = sys.core_channels.len();
            for (ci, p) in self
                .channel_table(si, "core_channel", &list, n)?
                .into_iter()
                .enumerate()
            {
                let (map, index) = if ci < n {
                    (&mut self.core_channels, ci)
                } else {
                    (&mut self.replies, ci - n)
                };
                let id = ChannelId {
                    system: si as u32,
                    index: index as u32,
                };
                map.insert(id, p);
            }

            let pt = self.pool_ty();
            let mut pools: Vec<StructValue> = Vec::new();
            for (pi, pool) in sys.pools.iter().enumerate() {
                let elem_size = self.size_of(&pool.elem).max(1);
                let et: BasicTypeEnum = if self.size_of(&pool.elem) == 0 {
                    self.ctx.i8_type().into()
                } else {
                    self.llty(&pool.elem)
                };
                let slots = self.storage(
                    &format!("aether.pool.{si}.{pi}"),
                    et.array_type(pool.slots as u32).into(),
                    self.align_of(&pool.elem),
                );
                let words = pool.slots.div_ceil(64).max(1);
                let used = self.storage(
                    &format!("aether.pool.{si}.{pi}.used"),
                    self.ctx.i64_type().array_type(words as u32).into(),
                    8,
                );
                let name = self.str_const(&pool.name);
                pools.push(pt.const_named_struct(&[
                    name,
                    self.i64(elem_size),
                    self.i64(pool.slots),
                    slots.as_pointer_value().into(),
                    used.as_pointer_value().into(),
                ]));
            }
            let g = self.module.add_global(
                pt.array_type(pools.len() as u32),
                None,
                &format!("aether.pools.{si}"),
            );
            g.set_initializer(&pt.const_array(&pools));
            g.set_linkage(Linkage::Internal);
            for pi in 0..pools.len() {
                let id = PoolId {
                    system: si as u32,
                    index: pi as u32,
                };
                let p = self.element(g, pt, pools.len() as u32, pi as u32);
                self.pools.insert(id, p);
            }
        }
        Ok(())
    }

    /// `i1 thunk(ptr out)`: calls a task's `setup` or `init`, whose
    /// result may have no size and so no `%ret`.
    fn thunk(&self, name: &str, f: FunctionValue<'ctx>, has_ret: bool) -> R<FunctionValue<'ctx>> {
        let t = self.ctx.bool_type().fn_type(&[self.ptr().into()], false);
        let fv = self.module.add_function(name, t, Some(Linkage::Internal));
        let b = self.ctx.create_builder();
        b.position_at_end(self.ctx.append_basic_block(fv, "start"));
        let out = fv.get_nth_param(0).unwrap();
        let args: Vec<_> = if has_ret { vec![out.into()] } else { Vec::new() };
        let r = crate::func::basic(b.build_call(f, &args, "")?.try_as_basic_value());
        b.build_return(Some(&r))?;
        Ok(fv)
    }

    /// The tasks, systems and fault names; `aether_program` and `main`.
    pub fn emit_program(&mut self) -> R<()> {
        let air = self.air;
        let tt = self.task_ty();
        let (p, i32t) = (self.ptr().into(), self.ctx.i32_type().into());
        let st = self.table_ty(&[self.fat().into(), p, i32t, p, i32t, p, i32t, i32t, p, i32t]);
        let mut systems = Vec::new();
        for (si, sys) in air.systems.iter().enumerate() {
            let mut tasks = Vec::new();
            for (ti, task) in sys.tasks.iter().enumerate() {
                let tuple = |id: aether_air::FnId| air.function(id).ret().clone();
                let (owns_t, state_t) = (tuple(task.setup), tuple(task.init));
                let owns = self.storage(
                    &format!("aether.owns.{si}.{ti}"),
                    self.llty(&owns_t),
                    self.align_of(&owns_t),
                );
                let state = self.storage(
                    &format!("aether.state.{si}.{ti}"),
                    self.llty(&state_t),
                    self.align_of(&state_t),
                );
                let setup = self.thunk(
                    &format!("aether.setup.{si}.{ti}"),
                    self.fns[task.setup.0 as usize],
                    !self.is_zst(&owns_t),
                )?;
                let init = self.thunk(
                    &format!("aether.init.{si}.{ti}"),
                    self.fns[task.init.0 as usize],
                    !self.is_zst(&state_t),
                )?;
                let (body, poll) = match task.release {
                    Release::Async => {
                        let (start, poll) = self.async_task(si, ti, task.body)?;
                        (start, poll.as_global_value().as_pointer_value().into())
                    }
                    _ => (self.fns[task.body.0 as usize], self.null()),
                };
                let drop_state = if self.needs_drop(&state_t) {
                    self.drop_glue(&state_t)?
                        .as_global_value()
                        .as_pointer_value()
                        .into()
                } else {
                    self.null()
                };
                let (release, interval, channel) = match task.release {
                    Release::Every { period_ns } => (0, period_ns, self.null()),
                    Release::On {
                        channel,
                        min_interval_ns,
                    } => (1, min_interval_ns, self.channels[&channel].into()),
                    Release::Async => (2, 0, self.null()),
                };
                let on_fault = match task.on_fault {
                    None => 0,
                    Some(FaultPolicy::Restart) => 1,
                    Some(FaultPolicy::Ignore) => 2,
                };
                let name = self.str_const(&task.name);
                tasks.push(tt.const_named_struct(&[
                    name,
                    setup.as_global_value().as_pointer_value().into(),
                    init.as_global_value().as_pointer_value().into(),
                    body.as_global_value().as_pointer_value().into(),
                    owns.as_pointer_value().into(),
                    state.as_pointer_value().into(),
                    drop_state,
                    self.i8(release),
                    self.i64(interval as u64),
                    channel,
                    self.i64(task.deadline_ns as u64),
                    self.i32(u64::from(task.rank)),
                    self.i8(on_fault),
                    poll,
                    self.i8(u64::from(task.every_core)),
                    self.i64(task.wcet_ns.unwrap_or(0) as u64),
                ]));
            }
            let g = self.module.add_global(
                tt.array_type(tasks.len() as u32),
                None,
                &format!("aether.tasks.{si}"),
            );
            g.set_initializer(&tt.const_array(&tasks));
            g.set_constant(true);
            g.set_linkage(Linkage::Internal);
            let channels = self.module.get_global(&format!("aether.channels.{si}")).unwrap();
            let pools = self.module.get_global(&format!("aether.pools.{si}")).unwrap();
            let name = self.str_const(&sys.name);
            systems.push(
                st.const_named_struct(&[
                    name,
                    channels.as_pointer_value().into(),
                    self.i32(sys.channels.len() as u64),
                    pools.as_pointer_value().into(),
                    self.i32(sys.pools.len() as u64),
                    g.as_pointer_value().into(),
                    self.i32(sys.tasks.len() as u64),
                    self.i32(u64::from(sys.cores)),
                    self.module
                        .get_global(&format!("aether.core_channels.{si}"))
                        .unwrap()
                        .as_pointer_value()
                        .into(),
                    self.i32((sys.core_channels.len() + sys.replies.len()) as u64),
                ]),
            );
        }
        let systems_g = self
            .module
            .add_global(st.array_type(systems.len() as u32), None, "aether.systems");
        systems_g.set_initializer(&st.const_array(&systems));
        systems_g.set_constant(true);
        systems_g.set_linkage(Linkage::Internal);

        // Fault names, by AIR data type index.
        let ft = self.table_ty(&[self.fat().into(), p, i32t]);
        let mut faults = Vec::new();
        for (ai, adt) in air.adts.iter().enumerate() {
            let entry = match &adt.kind {
                AdtKind::Enum {
                    variants,
                    fault: true,
                    ..
                } => {
                    let names: Vec<StructValue> = variants
                        .iter()
                        .map(|v| self.str_const(&v.name).into_struct_value())
                        .collect();
                    let vg = self.module.add_global(
                        self.fat().array_type(names.len() as u32),
                        None,
                        &format!("aether.fault.{ai}"),
                    );
                    vg.set_initializer(&self.fat().const_array(&names));
                    vg.set_constant(true);
                    vg.set_linkage(Linkage::Internal);
                    let short = adt.name.rsplit('.').next().unwrap_or(&adt.name).to_string();
                    let name = self.str_const(&short);
                    ft.const_named_struct(&[name, vg.as_pointer_value().into(), self.i32(names.len() as u64)])
                }
                _ => {
                    let name = self.str_const("");
                    ft.const_named_struct(&[name, self.null(), self.i32(0)])
                }
            };
            faults.push(entry);
        }
        let faults_g = self
            .module
            .add_global(ft.array_type(faults.len() as u32), None, "aether.faults");
        faults_g.set_initializer(&ft.const_array(&faults));
        faults_g.set_constant(true);
        faults_g.set_linkage(Linkage::Internal);

        let (packets_g, packet_count) = self.packet_table(air);

        let pt = self.table_ty(&[p, i32t, p, i32t, p, i32t]);
        let program = self.module.add_global(pt, None, "aether_program");
        program.set_initializer(&pt.const_named_struct(&[
            systems_g.as_pointer_value().into(),
            self.i32(air.systems.len() as u64),
            faults_g.as_pointer_value().into(),
            self.i32(faults.len() as u64),
            packets_g,
            self.i32(packet_count),
        ]));
        program.set_constant(true);

        // `int main(int argc, char **argv)`.
        let i32t = self.ctx.i32_type();
        let main = self.module.add_function(
            "main",
            i32t.fn_type(&[i32t.into(), self.ptr().into()], false),
            None,
        );
        let b = self.ctx.create_builder();
        b.position_at_end(self.ctx.append_basic_block(main, "start"));
        let argc = main.get_nth_param(0).unwrap();
        let argv = main.get_nth_param(1).unwrap();
        let r = b.build_call(
            self.runtime("aether_rt_main"),
            &[argc.into(), argv.into(), program.as_pointer_value().into()],
            "",
        )?;
        let r = crate::func::basic(r.try_as_basic_value());
        b.build_return(Some(&r))?;
        Ok(())
    }
}

fn const_zero(t: BasicTypeEnum) -> BasicValueEnum {
    match t {
        BasicTypeEnum::ArrayType(t) => t.const_zero().into(),
        BasicTypeEnum::StructType(t) => t.const_zero().into(),
        BasicTypeEnum::IntType(t) => t.const_zero().into(),
        BasicTypeEnum::FloatType(t) => t.const_zero().into(),
        BasicTypeEnum::PointerType(t) => t.const_zero().into(),
        BasicTypeEnum::VectorType(t) => t.const_zero().into(),
        BasicTypeEnum::ScalableVectorType(t) => t.const_zero().into(),
    }
}
