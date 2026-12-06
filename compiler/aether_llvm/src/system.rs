//! Systems as data for the runtime, and the program's `main`.
//!
//! The tables match `runtime/aether_rt/src/abi.rs`, field for field. Each
//! channel gets a buffer, each pool its slots and a bitmap, and each task
//! static storage for its `owns` and `state` tuples. `aether_program`
//! points to it all, and `main` hands it to `aether_rt_main`.

use aether_air::{AdtKind, ChannelId, FaultPolicy, Overflow, PoolId, Release};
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
        self.table_ty(&[self.fat().into(), p, p, p, p, p, p, i8t, i64t, p, i64t, i32t, i8t])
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

    /// Channels and pools, before any function refers to them.
    pub fn declare_systems(&mut self) -> R<()> {
        let air = self.air;
        for (si, sys) in air.systems.iter().enumerate() {
            let ct = self.channel_ty();
            let mut channels: Vec<StructValue> = Vec::new();
            for (ci, ch) in sys.channels.iter().enumerate() {
                let et = self.llty(&ch.elem);
                let buffer = self.storage(
                    &format!("aether.channel.{si}.{ci}"),
                    et.array_type(ch.capacity as u32).into(),
                    self.align_of(&ch.elem),
                );
                let drop = if self.needs_drop(&ch.elem) {
                    self.drop_glue(&ch.elem)?
                        .as_global_value()
                        .as_pointer_value()
                        .into()
                } else {
                    self.null()
                };
                let overflow = match ch.overflow {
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
                    buffer.as_pointer_value().into(),
                    drop,
                    self.i64(0),
                    self.i64(0),
                ]));
            }
            let g = self.module.add_global(
                ct.array_type(channels.len() as u32),
                None,
                &format!("aether.channels.{si}"),
            );
            g.set_initializer(&ct.const_array(&channels));
            g.set_linkage(Linkage::Internal);
            for ci in 0..channels.len() {
                let id = ChannelId {
                    system: si as u32,
                    index: ci as u32,
                };
                let p = self.element(g, ct, channels.len() as u32, ci as u32);
                self.channels.insert(id, p);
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
        let st = self.table_ty(&[self.fat().into(), p, i32t, p, i32t, p, i32t]);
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
                let body = self.fns[task.body.0 as usize];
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
            systems.push(st.const_named_struct(&[
                name,
                channels.as_pointer_value().into(),
                self.i32(sys.channels.len() as u64),
                pools.as_pointer_value().into(),
                self.i32(sys.pools.len() as u64),
                g.as_pointer_value().into(),
                self.i32(sys.tasks.len() as u64),
            ]));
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

        let pt = self.table_ty(&[p, i32t, p, i32t]);
        let program = self.module.add_global(pt, None, "aether_program");
        program.set_initializer(&pt.const_named_struct(&[
            systems_g.as_pointer_value().into(),
            self.i32(air.systems.len() as u64),
            faults_g.as_pointer_value().into(),
            self.i32(faults.len() as u64),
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
