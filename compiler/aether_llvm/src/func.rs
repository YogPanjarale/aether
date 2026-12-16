//! One AIR function as one LLVM function.

use aether_air::{
    Aggregate, BinOp, Block, Callee, Const, FloatTy, FnId, Function, IntTy, Local, Operand, Place, Proj,
    Rounding, RuntimeFault, Rvalue, Stmt, Terminator, Ty, UnOp, Unwind,
};
use inkwell::basic_block::BasicBlock;
use inkwell::builder::Builder;
use inkwell::debug_info::{DIFlags, DIFlagsConstants};
use inkwell::intrinsics::Intrinsic;
use inkwell::types::BasicTypeEnum;
use inkwell::values::{
    BasicMetadataValueEnum, BasicValue, BasicValueEnum, FunctionValue, IntValue, PointerValue, ValueKind,
};
use inkwell::{FloatPredicate, IntPredicate};

use crate::{CgError, Codegen, FAULT_ARITHMETIC, FAULT_CONTRACT, FAULT_MEMORY, R, RT_RAISE};

/// Where a place is: a pointer, the place's type, and a slice's length.
pub(crate) struct PlaceRef<'ctx> {
    pub ptr: PointerValue<'ctx>,
    pub ty: Ty,
    pub len: Option<IntValue<'ctx>>,
    /// The vtable of a `dyn` place (SPEC F.12).
    pub vtable: Option<PointerValue<'ctx>>,
}

pub(crate) struct Fx<'a, 'ctx, 'm> {
    pub cg: &'a mut Codegen<'ctx, 'm>,
    pub f: &'m Function,
    pub fv: FunctionValue<'ctx>,
    pub b: Builder<'ctx>,
    /// Builds the stack slots, in the entry block.
    pub entry: Builder<'ctx>,
    locals: Vec<PointerValue<'ctx>>,
    blocks: Vec<BasicBlock<'ctx>>,
    /// `ret i1 true`: leaving by a raise.
    raised: Option<BasicBlock<'ctx>>,
    /// An async function: its id and its frame, the parameter of `poll`.
    frame: Option<(FnId, PointerValue<'ctx>)>,
    /// Its subprogram, in a build with debug information.
    scope: Option<inkwell::debug_info::DIScope<'ctx>>,
    /// Its lexical blocks, by [`aether_air::Loc::scope`] less one.
    lexical: Vec<inkwell::debug_info::DIScope<'ctx>>,
    /// Whether loop steps tick, in a native program: the runtime's
    /// `aether_rt_ticking`, read once as the function starts.
    pub ticking: Option<IntValue<'ctx>>,
}

/// `DW_OP_deref`: the variable is where the stored pointer points.
const DW_OP_DEREF: i64 = 0x06;

/// What `poll` of an async function returns.
const POLL_READY: u64 = 0;
const POLL_PENDING: u64 = 1;
const POLL_RAISED: u64 = 2;

pub(crate) fn define(cg: &mut Codegen, index: usize) -> R<()> {
    let f = &cg.air.functions[index];
    let fv = cg.fns[index];
    let ctx = cg.ctx;
    let start = ctx.append_basic_block(fv, "start");
    let blocks: Vec<BasicBlock> = (0..f.blocks.len())
        .map(|i| ctx.append_basic_block(fv, &format!("bb{i}")))
        .collect();
    let entry = ctx.create_builder();
    entry.position_at_end(start);
    let scope = cg
        .dwarf
        .as_ref()
        .and_then(|d| d.function(fv, &f.name, f.loc))
        .map(inkwell::debug_info::AsDIScope::as_debug_info_scope);
    let mut fx = Fx {
        cg,
        f,
        fv,
        b: ctx.create_builder(),
        entry,
        locals: Vec::new(),
        blocks,
        raised: None,
        frame: f.frame.as_ref().map(|_| {
            (
                FnId(index as u32),
                fv.get_nth_param(0).unwrap().into_pointer_value(),
            )
        }),
        scope,
        lexical: Vec::new(),
        ticking: None,
    };
    if let (Some(sp), Some(d)) = (scope, &fx.cg.dwarf) {
        for s in &f.scopes {
            let parent = match s.parent {
                0 => sp,
                p => fx.lexical[p as usize - 1],
            };
            let block = d
                .builder
                .create_lexical_block(parent, d.file(s.loc), s.loc.line, s.loc.col);
            fx.lexical
                .push(inkwell::debug_info::AsDIScope::as_debug_info_scope(block));
        }
    }
    fx.slots()?;
    fx.variables(start);
    for (i, block) in f.blocks.iter().enumerate() {
        fx.b.position_at_end(fx.blocks[i]);
        fx.block(block)?;
    }
    fx.entry.position_at_end(start);
    match (&f.frame, fx.frame) {
        // Continue where the last poll stopped.
        (Some(frame), Some((id, ptr))) => {
            let i32t = ctx.i32_type();
            let st = fx.cg.frames[&id];
            let p = fx.entry.build_struct_gep(st, ptr, 0, "")?;
            let state = fx.entry.build_load(i32t, p, "state")?.into_int_value();
            let cases: Vec<_> = std::iter::once(fx.blocks[0])
                .chain(frame.resumes.iter().map(|b| fx.blocks[b.0 as usize]))
                .enumerate()
                .map(|(i, bb)| (i32t.const_int(i as u64, false), bb))
                .collect();
            let bad = ctx.append_basic_block(fv, "bad_state");
            fx.entry.build_switch(state, bad, &cases)?;
            fx.entry.position_at_end(bad);
            fx.entry.build_unreachable()?;
        }
        _ => {
            fx.entry.build_unconditional_branch(fx.blocks[0])?;
        }
    }
    Ok(())
}

pub(crate) fn basic<'ctx>(v: ValueKind<'ctx>) -> BasicValueEnum<'ctx> {
    match v {
        ValueKind::Basic(v) => v,
        ValueKind::Instruction(_) => unreachable!("a void call has no value"),
    }
}

impl<'ctx> Fx<'_, 'ctx, '_> {
    /// A stack slot for every local; parameters passed by pointer use the
    /// caller's copy, and `_0` is `%ret`.
    fn slots(&mut self) -> R<()> {
        if let Some((id, frame)) = self.frame {
            // The frame's locals are in the frame; the rest are on the stack.
            let st = self.cg.frames[&id];
            for (i, l) in self.f.locals.iter().enumerate() {
                let slot = match self.cg.frame_field(id, Local(i as u32)) {
                    Some(k) => self.entry.build_struct_gep(st, frame, k, &format!("_{i}"))?,
                    None => self.alloca(&l.ty, &format!("_{i}"))?,
                };
                self.locals.push(slot);
            }
            return Ok(());
        }
        let has_ret = !self.cg.is_zst(self.f.ret());
        let params = self.f.params as usize;
        for (i, l) in self.f.locals.iter().enumerate() {
            let slot = if i == 0 && has_ret {
                self.fv.get_nth_param(0).unwrap().into_pointer_value()
            } else if (1..=params).contains(&i) {
                let p = self.fv.get_nth_param((i - 1 + has_ret as usize) as u32).unwrap();
                if self.cg.is_scalar(&l.ty) {
                    let slot = self.alloca(&l.ty, &format!("_{i}"))?;
                    let b = &self.entry;
                    store_value(self.cg, b, slot, p, &l.ty)?;
                    slot
                } else {
                    p.into_pointer_value()
                }
            } else {
                self.alloca(&l.ty, &format!("_{i}"))?
            };
            self.locals.push(slot);
        }
        Ok(())
    }

    /// A stack slot in the entry block, so loops don't grow the stack.
    pub fn alloca(&self, t: &Ty, name: &str) -> R<PointerValue<'ctx>> {
        Ok(self.entry.build_alloca(self.cg.llty(t), name)?)
    }

    fn block(&mut self, block: &Block) -> R<()> {
        self.count_cycles(block.stmts.len() as u64 + 1)?;
        for (i, s) in block.stmts.iter().enumerate() {
            self.at(block.locs.get(i).copied().unwrap_or_default());
            match s {
                Stmt::Assign(place, rv) => {
                    let dest = self.place(place)?;
                    self.rvalue(&dest, rv)?;
                }
                Stmt::Drop { place, flag } => self.drop(place, *flag)?,
            }
        }
        self.at(block.term_loc);
        self.terminator(&block.term)
    }

    /// Describes each local with a name in the source, in a build with
    /// debug information: parameters, `let` and `var` bindings, and `self`.
    fn variables(&self, start: BasicBlock<'ctx>) {
        let (Some(scope), Some(d)) = (self.scope, &self.cg.dwarf) else {
            return;
        };
        let decl = self.f.loc;
        let file = d.file(decl);
        for (i, l) in self.f.locals.iter().enumerate() {
            let aether_air::LocalKind::Named { name, .. } = &l.kind else {
                continue;
            };
            if self.cg.is_zst(&l.ty) || matches!(l.ty, Ty::Never) {
                continue;
            }
            let ty = self.cg.di_type(&l.ty);
            let line = if l.loc.line == 0 { decl.line } else { l.loc.line };
            // LLVM files a stack variable under the scope of its declare's
            // location, so that's the variable's own block.
            let own = if (1..=self.f.params as usize).contains(&i) {
                scope
            } else {
                self.lexical_scope(scope, l.loc.scope)
            };
            let at = d.location(self.cg.ctx, own, l.loc, decl);
            let var = if (1..=self.f.params as usize).contains(&i) {
                d.builder.create_parameter_variable(
                    scope,
                    name,
                    i as u32,
                    file,
                    decl.line,
                    ty,
                    true,
                    DIFlags::ZERO,
                )
            } else {
                d.builder
                    .create_auto_variable(own, name, file, line, ty, true, DIFlags::ZERO, 0)
            };
            // A parameter passed by pointer: the pointer goes in a stack
            // slot, so the debugger finds it after its register is reused.
            let (storage, ops) = if self.locals[i].as_instruction().is_none() {
                let ptr_ty = self.cg.ptr();
                let Ok(slot) = self.entry.build_alloca(ptr_ty, &format!("{name}.ptr")) else {
                    continue;
                };
                if self.entry.build_store(slot, self.locals[i]).is_err() {
                    continue;
                }
                (slot, vec![DW_OP_DEREF])
            } else {
                (self.locals[i], Vec::new())
            };
            let expr = d.builder.create_expression(ops);
            // inkwell's `insert_declare_at_end` takes the record LLVM gives
            // back for an instruction, which it isn't since LLVM 19.
            unsafe {
                use inkwell::llvm_sys::debuginfo::LLVMDIBuilderInsertDeclareRecordAtEnd;
                LLVMDIBuilderInsertDeclareRecordAtEnd(
                    d.builder.as_mut_ptr(),
                    inkwell::values::AsValueRef::as_value_ref(&storage),
                    var.as_mut_ptr(),
                    expr.as_mut_ptr(),
                    at.as_mut_ptr(),
                    start.as_mut_ptr(),
                );
            }
        }
    }

    /// Lexical scope `k` (see [`aether_air::Loc::scope`]), or the function.
    fn lexical_scope(
        &self,
        function: inkwell::debug_info::DIScope<'ctx>,
        k: u32,
    ) -> inkwell::debug_info::DIScope<'ctx> {
        match k {
            0 => function,
            k => self.lexical.get(k as usize - 1).copied().unwrap_or(function),
        }
    }

    /// Instructions made from now on come from `loc`, in a build with
    /// debug information.
    fn at(&self, loc: aether_air::Loc) {
        if let (Some(scope), Some(d)) = (self.scope, &self.cg.dwarf) {
            let scope = self.lexical_scope(scope, loc.scope);
            let l = d.location(self.cg.ctx, scope, loc, self.f.loc);
            self.b.set_current_debug_location(l);
        }
    }

    fn drop(&mut self, place: &Place, flag: Option<Local>) -> R<()> {
        let p = self.place(place)?;
        if !self.cg.needs_drop(&p.ty) {
            return Ok(());
        }
        let glue = self.cg.drop_glue(&p.ty)?;
        let Some(flag) = flag else {
            self.b.build_call(glue, &[p.ptr.into()], "")?;
            return Ok(());
        };
        let set = self.load(self.locals[flag.0 as usize], &Ty::Bool)?;
        let yes = self.cg.ctx.append_basic_block(self.fv, "drop");
        let done = self.cg.ctx.append_basic_block(self.fv, "dropped");
        self.b.build_conditional_branch(set.into_int_value(), yes, done)?;
        self.b.position_at_end(yes);
        self.b.build_call(glue, &[p.ptr.into()], "")?;
        self.b.build_unconditional_branch(done)?;
        self.b.position_at_end(done);
        Ok(())
    }

    // ---- places ---------------------------------------------------------

    pub fn place(&mut self, place: &Place) -> R<PlaceRef<'ctx>> {
        let mut p = PlaceRef {
            ptr: self.locals[place.local.0 as usize],
            ty: self.f.local(place.local).ty.clone(),
            len: None,
            vtable: None,
        };
        let mut variant: Option<(Ty, u32)> = None;
        for proj in &place.proj {
            match proj {
                Proj::Deref => match std::mem::replace(&mut p.ty, Ty::Never) {
                    Ty::Ref { inner, .. } if matches!(*inner, Ty::Slice(_)) => {
                        let fat = self.cg.fat();
                        let v = self.b.build_load(fat, p.ptr, "")?.into_struct_value();
                        p.ptr = self.b.build_extract_value(v, 0, "")?.into_pointer_value();
                        p.len = Some(self.b.build_extract_value(v, 1, "")?.into_int_value());
                        p.ty = *inner;
                    }
                    Ty::Ref { inner, .. } | Ty::Box(inner, _) if matches!(*inner, Ty::Dyn(_)) => {
                        let st = self.cg.closure_ty();
                        let v = self.b.build_load(st, p.ptr, "")?.into_struct_value();
                        p.ptr = self.b.build_extract_value(v, 0, "")?.into_pointer_value();
                        p.vtable = Some(self.b.build_extract_value(v, 1, "")?.into_pointer_value());
                        p.ty = *inner;
                    }
                    // The value is inside the slot, after its vtable.
                    Ty::Slot(inner, n) => {
                        let st = self.cg.slot_ty(n);
                        let vp = self.b.build_struct_gep(st, p.ptr, 0, "")?;
                        p.vtable = Some(
                            self.b
                                .build_load(self.cg.ptr(), vp, "vtable")?
                                .into_pointer_value(),
                        );
                        p.ptr = self.b.build_struct_gep(st, p.ptr, 1, "")?;
                        p.ty = *inner;
                    }
                    Ty::Ref { inner, .. } | Ty::Owned(inner) | Ty::Box(inner, _) => {
                        p.ptr = self.b.build_load(self.cg.ptr(), p.ptr, "")?.into_pointer_value();
                        p.ty = *inner;
                    }
                    t => unreachable!("deref of `{t:?}`"),
                },
                Proj::Field(i) => {
                    let (st, ty) = match variant.take() {
                        Some((et, v)) => (self.cg.payload_ty(&et, v), self.cg.air.fields(&et, Some(v))),
                        None => (
                            self.cg.llty(&p.ty).into_struct_type(),
                            self.cg.air.fields(&p.ty, None),
                        ),
                    };
                    p.ptr = self.b.build_struct_gep(st, p.ptr, *i, "")?;
                    p.ty = ty[*i as usize].clone();
                }
                Proj::Index(l) => {
                    let i = self.load(self.locals[l.0 as usize], &Ty::Int(IntTy::Size))?;
                    let elem = match &p.ty {
                        Ty::Array(x, _) | Ty::Slice(x) => (**x).clone(),
                        t => unreachable!("index of `{t:?}`"),
                    };
                    let et = self.cg.llty(&elem);
                    p.ptr = unsafe { self.b.build_in_bounds_gep(et, p.ptr, &[i.into_int_value()], "")? };
                    p.ty = elem;
                    p.len = None;
                }
                Proj::Variant(v) => {
                    let et = self.cg.llty(&p.ty).into_struct_type();
                    p.ptr = self.b.build_struct_gep(et, p.ptr, 1, "")?;
                    variant = Some((p.ty.clone(), *v));
                }
            }
        }
        Ok(p)
    }

    // ---- values ---------------------------------------------------------

    pub fn load(&self, ptr: PointerValue<'ctx>, t: &Ty) -> R<BasicValueEnum<'ctx>> {
        load_value(self.cg, &self.b, ptr, t)
    }

    pub fn store(&self, ptr: PointerValue<'ctx>, v: BasicValueEnum<'ctx>, t: &Ty) -> R<()> {
        store_value(self.cg, &self.b, ptr, v, t)
    }

    pub fn operand_ty(&self, o: &Operand) -> Ty {
        match o {
            Operand::Copy(p) | Operand::Move(p) => self.cg.air.place_ty(&self.f.locals, p),
            Operand::Const(c) => match c {
                Const::Int(_, i) => Ty::Int(*i),
                Const::Float(_, f) => Ty::Float(*f),
                Const::Bool(_) => Ty::Bool,
                Const::Char(_) => Ty::Char,
                Const::Str(_) => Ty::Str,
                Const::Unit => Ty::unit(),
            },
        }
    }

    /// A scalar operand's value, in registers.
    pub fn scalar(&mut self, o: &Operand) -> R<BasicValueEnum<'ctx>> {
        match o {
            Operand::Copy(p) | Operand::Move(p) => {
                let p = self.place(p)?;
                self.load(p.ptr, &p.ty)
            }
            Operand::Const(c) => Ok(self.constant(c)),
        }
    }

    fn constant(&mut self, c: &Const) -> BasicValueEnum<'ctx> {
        match c {
            Const::Int(v, i) => self.cg.int_ty(*i).const_int(*v as u64, i.signed()).into(),
            Const::Float(v, f) => self.cg.float_ty(*f).const_float(*v).into(),
            Const::Bool(v) => self.cg.ctx.bool_type().const_int(u64::from(*v), false).into(),
            Const::Char(c) => self.cg.ctx.i32_type().const_int(u64::from(*c), false).into(),
            Const::Str(s) => {
                let g = self.cg.string(s);
                let len = self.cg.size_ty().const_int(s.len() as u64, false);
                self.cg
                    .fat()
                    .const_named_struct(&[g.as_pointer_value().into(), len.into()])
                    .into()
            }
            Const::Unit => self.cg.ctx.const_struct(&[], false).into(),
        }
    }

    /// Writes an operand's value to `dest`.
    pub fn write(&mut self, dest: PointerValue<'ctx>, o: &Operand) -> R<()> {
        let t = self.operand_ty(o);
        if self.cg.is_zst(&t) {
            return Ok(());
        }
        match o {
            Operand::Const(c) => {
                let v = self.constant(c);
                self.store(dest, v, &t)
            }
            Operand::Copy(p) | Operand::Move(p) => {
                let src = self.place(p)?;
                self.copy(dest, src.ptr, &t)
            }
        }
    }

    /// Copies a value of type `t`; the two may overlap.
    pub fn copy(&self, dest: PointerValue<'ctx>, src: PointerValue<'ctx>, t: &Ty) -> R<()> {
        if self.cg.is_scalar(t) {
            let v = self.load(src, t)?;
            return self.store(dest, v, t);
        }
        let size = self.cg.size_ty().const_int(self.cg.size_of(t), false);
        let align = self.cg.align_of(t);
        self.b
            .build_memmove(dest, align, src, align, size)
            .map_err(|e| CgError(format!("internal error: {e}")))?;
        Ok(())
    }

    /// An operand in memory, for operations on aggregates.
    pub fn operand_ptr(&mut self, o: &Operand) -> R<PointerValue<'ctx>> {
        match o {
            Operand::Copy(p) | Operand::Move(p) => Ok(self.place(p)?.ptr),
            Operand::Const(_) => {
                let t = self.operand_ty(o);
                let tmp = self.alloca(&t, "const")?;
                self.write(tmp, o)?;
                Ok(tmp)
            }
        }
    }

    // ---- rvalues --------------------------------------------------------

    fn rvalue(&mut self, dest: &PlaceRef<'ctx>, rv: &Rvalue) -> R<()> {
        match rv {
            Rvalue::Use(o) => self.write(dest.ptr, o),
            Rvalue::Closure { func, env } => {
                let st = self.cg.closure_ty();
                let code = self.cg.fns[func.0 as usize].as_global_value().as_pointer_value();
                let env = match env {
                    Some(o) => self.scalar(o)?.into_pointer_value(),
                    None => self.cg.ptr().const_null(),
                };
                let p0 = self.b.build_struct_gep(st, dest.ptr, 0, "")?;
                self.b.build_store(p0, code)?;
                let p1 = self.b.build_struct_gep(st, dest.ptr, 1, "")?;
                self.b.build_store(p1, env)?;
                Ok(())
            }
            Rvalue::DynSlot { value, vtable, size } => {
                let st = self.cg.slot_ty(*size);
                let v = self.cg.vtables[vtable.0 as usize].as_pointer_value();
                self.b
                    .build_store(self.b.build_struct_gep(st, dest.ptr, 0, "")?, v)?;
                let at = self.b.build_struct_gep(st, dest.ptr, 1, "")?;
                self.write(at, value)
            }
            Rvalue::DynBox { value, vtable } => {
                let p = self.scalar(value)?.into_pointer_value();
                let v = self.cg.vtables[vtable.0 as usize].as_pointer_value();
                self.store_dyn(dest.ptr, p, v)
            }
            Rvalue::DynRef { place, vtable, .. } => {
                let p = self.place(place)?;
                let v = self.cg.vtables[vtable.0 as usize].as_pointer_value();
                self.store_dyn(dest.ptr, p.ptr, v)
            }
            Rvalue::Ref { place, .. } => {
                let p = self.place(place)?;
                match &p.ty {
                    Ty::Slice(_) => self.store_fat(dest.ptr, p.ptr, p.len.unwrap()),
                    Ty::Dyn(_) => self.store_dyn(dest.ptr, p.ptr, p.vtable.unwrap()),
                    _ => {
                        self.b.build_store(dest.ptr, p.ptr)?;
                        Ok(())
                    }
                }
            }
            Rvalue::Subslice { place, lo, hi, .. } => {
                let p = self.place(place)?;
                let elem = match &p.ty {
                    Ty::Array(x, _) | Ty::Slice(x) => self.cg.llty(x),
                    t => unreachable!("slice of `{t:?}`"),
                };
                let lo = self.scalar(lo)?.into_int_value();
                let hi = self.scalar(hi)?.into_int_value();
                let ptr = unsafe { self.b.build_in_bounds_gep(elem, p.ptr, &[lo], "")? };
                let len = self.b.build_int_sub(hi, lo, "")?;
                self.store_fat(dest.ptr, ptr, len)
            }
            Rvalue::Binary(op, a, b) => {
                let v = self.binary(*op, a, b)?;
                self.store(dest.ptr, v, &dest.ty)
            }
            Rvalue::Checked(op, a, b) => {
                let (v, failed) = self.checked(*op, a, b)?;
                let st = self.cg.llty(&dest.ty).into_struct_type();
                let p0 = self.b.build_struct_gep(st, dest.ptr, 0, "")?;
                let t = self.operand_ty(a);
                self.store(p0, v.into(), &t)?;
                let p1 = self.b.build_struct_gep(st, dest.ptr, 1, "")?;
                self.store(p1, failed.into(), &Ty::Bool)
            }
            Rvalue::Unary(op, o) => {
                let v = self.scalar(o)?;
                let r: BasicValueEnum = match op {
                    UnOp::Neg => self.b.build_float_neg(v.into_float_value(), "")?.into(),
                    UnOp::Not | UnOp::BitNot => self.b.build_not(v.into_int_value(), "")?.into(),
                    UnOp::Abs | UnOp::Sqrt | UnOp::Sin | UnOp::Cos => {
                        let v = v.into_float_value();
                        let name = match op {
                            UnOp::Abs => "llvm.fabs",
                            UnOp::Sqrt => "llvm.sqrt",
                            UnOp::Sin => "llvm.sin",
                            _ => "llvm.cos",
                        };
                        let f = self.intrinsic(name, &[v.get_type().into()])?;
                        basic(self.b.build_call(f, &[v.into()], "")?.try_as_basic_value())
                    }
                };
                self.store(dest.ptr, r, &dest.ty)
            }
            Rvalue::Cast(o, to) => {
                let from = self.operand_ty(o);
                let v = self.scalar(o)?;
                let r = self.cast(v, &from, to)?;
                self.store(dest.ptr, r, &dest.ty)
            }
            Rvalue::FloatToInt(rounding, o, to) => {
                let v = self.scalar(o)?.into_float_value();
                let ft = v.get_type();
                let name = match rounding {
                    Rounding::Round => "llvm.round",
                    Rounding::Floor => "llvm.floor",
                    Rounding::Ceil => "llvm.ceil",
                };
                let round = self.intrinsic(name, &[ft.into()])?;
                let r = basic(self.b.build_call(round, &[v.into()], "")?.try_as_basic_value());
                let it = self.cg.int_ty(*to);
                let sat = if to.signed() {
                    "llvm.fptosi.sat"
                } else {
                    "llvm.fptoui.sat"
                };
                let conv = self.intrinsic(sat, &[it.into(), ft.into()])?;
                let r = basic(self.b.build_call(conv, &[r.into()], "")?.try_as_basic_value());
                self.store(dest.ptr, r, &dest.ty)
            }
            Rvalue::Aggregate(kind, ops) => self.aggregate(dest, kind, ops),
            Rvalue::Repeat(o, n) => {
                let Ty::Array(elem, _) = &dest.ty else {
                    unreachable!("repeat into `{:?}`", dest.ty)
                };
                let et = self.cg.llty(elem);
                let o = o.clone();
                self.count(*n, |fx, i| {
                    let p = unsafe { fx.b.build_in_bounds_gep(et, dest.ptr, &[i], "")? };
                    fx.write(p, &o)
                })
            }
            Rvalue::Variant(place) => {
                let p = self.place(place)?;
                let v = self.variant_index(p.ptr, &p.ty)?;
                self.store(dest.ptr, v.into(), &dest.ty)
            }
            Rvalue::Len(place) => {
                let p = self.place(place)?;
                let len = match (&p.ty, p.len) {
                    (Ty::Array(_, n), _) => self.cg.size_ty().const_int(*n, false),
                    (_, Some(len)) => len,
                    (t, None) => unreachable!("len of `{t:?}`"),
                };
                self.store(dest.ptr, len.into(), &dest.ty)
            }
        }
    }

    /// A call of a function value: its environment goes before the
    /// arguments, after the result's address (see `declare_functions`).
    fn call_value(
        &mut self,
        f: &Operand,
        args: &[Operand],
        dest: &Place,
        next: Option<aether_air::BlockId>,
        unwind: Unwind,
    ) -> R<()> {
        let Ty::Fn { params, ret } = self.operand_ty(f) else {
            return Err(CgError(
                "internal error: a call of a value that isn't a function".into(),
            ));
        };
        let st = self.cg.closure_ty();
        let fp = self.operand_ptr(f)?;
        let p0 = self.b.build_struct_gep(st, fp, 0, "")?;
        let code = self.b.build_load(self.cg.ptr(), p0, "code")?.into_pointer_value();
        let p1 = self.b.build_struct_gep(st, fp, 1, "")?;
        let env = self.b.build_load(self.cg.ptr(), p1, "env")?;
        let mut tys: Vec<inkwell::types::BasicMetadataTypeEnum> = Vec::new();
        let mut values: Vec<BasicMetadataValueEnum> = Vec::new();
        if !self.cg.is_zst(&ret) {
            tys.push(self.cg.ptr().into());
            values.push(self.place(dest)?.ptr.into());
        }
        tys.push(self.cg.ptr().into());
        values.push(env.into());
        for (a, t) in args.iter().zip(&params) {
            if self.cg.is_scalar(t) {
                tys.push(self.cg.value_ty(t).into());
                values.push(self.scalar(a)?.into());
            } else {
                tys.push(self.cg.ptr().into());
                let tmp = self.alloca(t, "arg")?;
                self.write(tmp, a)?;
                values.push(tmp.into());
            }
        }
        let fn_ty = self.cg.ctx.bool_type().fn_type(&tys, false);
        let raised = basic(
            self.b
                .build_indirect_call(fn_ty, code, &values, "")?
                .try_as_basic_value(),
        )
        .into_int_value();
        let ok = match next {
            Some(bb) => self.blocks[bb.0 as usize],
            None => self.unreachable_block()?,
        };
        let fail = self.unwind_to(unwind);
        self.b.build_conditional_branch(raised, fail, ok)?;
        Ok(())
    }

    /// `&dyn Trait`: the value's address and its vtable's (SPEC F.12).
    fn store_dyn(
        &self,
        dest: PointerValue<'ctx>,
        ptr: PointerValue<'ctx>,
        vtable: PointerValue<'ctx>,
    ) -> R<()> {
        let st = self.cg.closure_ty();
        let p0 = self.b.build_struct_gep(st, dest, 0, "")?;
        self.b.build_store(p0, ptr)?;
        let p1 = self.b.build_struct_gep(st, dest, 1, "")?;
        self.b.build_store(p1, vtable)?;
        Ok(())
    }

    /// A call through a trait object: method `n` of its vtable, with the
    /// value's address as `self` (SPEC F.12). Every implementation of the
    /// method has the same LLVM type, so any vtable of the trait gives it.
    fn call_dyn(
        &mut self,
        n: u32,
        args: &[Operand],
        dest: &Place,
        next: Option<aether_air::BlockId>,
        unwind: Unwind,
    ) -> R<()> {
        let Some(Ty::Ref { inner, .. }) = args.first().map(|a| self.operand_ty(a)) else {
            return Err(CgError("internal error: a `dyn` call without a receiver".into()));
        };
        let Ty::Dyn(trait_) = *inner else {
            return Err(CgError(
                "internal error: a `dyn` call on a value that isn't `dyn`".into(),
            ));
        };
        let prefix = format!("{trait_} for ");
        let Some(rep) = self
            .cg
            .air
            .vtables
            .iter()
            .find(|v| v.name.starts_with(&prefix))
            .and_then(|v| v.methods.get(n as usize))
            .copied()
        else {
            // No value was ever made into this trait object.
            self.b.build_unreachable()?;
            return Ok(());
        };
        let st = self.cg.closure_ty();
        let fp = self.operand_ptr(&args[0])?;
        let p0 = self.b.build_struct_gep(st, fp, 0, "")?;
        let data = self.b.build_load(self.cg.ptr(), p0, "data")?;
        let p1 = self.b.build_struct_gep(st, fp, 1, "")?;
        let table = self
            .b
            .build_load(self.cg.ptr(), p1, "vtable")?
            .into_pointer_value();
        let slot = self
            .cg
            .size_ty()
            .const_int(crate::boxed::VTABLE_HEADER + u64::from(n), false);
        let at = unsafe { self.b.build_in_bounds_gep(self.cg.ptr(), table, &[slot], "")? };
        let code = self
            .b
            .build_load(self.cg.ptr(), at, "method")?
            .into_pointer_value();
        let g = self.cg.air.function(rep);
        let fn_ty = self.cg.fns[rep.0 as usize].get_type();
        let mut values: Vec<BasicMetadataValueEnum> = Vec::new();
        if !self.cg.is_zst(g.ret()) {
            values.push(self.place(dest)?.ptr.into());
        }
        values.push(data.into());
        for (i, a) in args.iter().enumerate().skip(1) {
            let t = &g.locals[i + 1].ty;
            if self.cg.is_scalar(t) {
                values.push(self.scalar(a)?.into());
            } else {
                let tmp = self.alloca(t, "arg")?;
                self.write(tmp, a)?;
                values.push(tmp.into());
            }
        }
        let raised = basic(
            self.b
                .build_indirect_call(fn_ty, code, &values, "")?
                .try_as_basic_value(),
        )
        .into_int_value();
        let ok = match next {
            Some(bb) => self.blocks[bb.0 as usize],
            None => self.unreachable_block()?,
        };
        let fail = self.unwind_to(unwind);
        self.b.build_conditional_branch(raised, fail, ok)?;
        Ok(())
    }

    fn store_fat(&self, dest: PointerValue<'ctx>, ptr: PointerValue<'ctx>, len: IntValue<'ctx>) -> R<()> {
        let fat = self.cg.fat();
        let p0 = self.b.build_struct_gep(fat, dest, 0, "")?;
        self.b.build_store(p0, ptr)?;
        let p1 = self.b.build_struct_gep(fat, dest, 1, "")?;
        self.b.build_store(p1, len)?;
        Ok(())
    }

    pub fn intrinsic(&self, name: &str, types: &[BasicTypeEnum<'ctx>]) -> R<FunctionValue<'ctx>> {
        Intrinsic::find(name)
            .and_then(|i| i.get_declaration(&self.cg.module, types))
            .ok_or_else(|| CgError(format!("internal error: no intrinsic `{name}`")))
    }

    /// Runs `body(i)` for `i` in `0..n`, as a loop.
    pub fn count(&mut self, n: u64, body: impl FnMut(&mut Self, IntValue<'ctx>) -> R<()>) -> R<()> {
        let n = self.cg.size_ty().const_int(n, false);
        self.count_to(n, body)
    }

    pub fn count_to(
        &mut self,
        n: IntValue<'ctx>,
        mut body: impl FnMut(&mut Self, IntValue<'ctx>) -> R<()>,
    ) -> R<()> {
        let ctx = self.cg.ctx;
        let it = n.get_type();
        let i = self.entry.build_alloca(it, "i")?;
        self.b.build_store(i, it.const_zero())?;
        let head = ctx.append_basic_block(self.fv, "loop");
        let step = ctx.append_basic_block(self.fv, "loop.body");
        let done = ctx.append_basic_block(self.fv, "loop.end");
        self.b.build_unconditional_branch(head)?;
        self.b.position_at_end(head);
        let iv = self.b.build_load(it, i, "")?.into_int_value();
        let more = self.b.build_int_compare(IntPredicate::ULT, iv, n, "")?;
        self.b.build_conditional_branch(more, step, done)?;
        self.b.position_at_end(step);
        body(self, iv)?;
        let next = self.b.build_int_add(iv, it.const_int(1, false), "")?;
        self.b.build_store(i, next)?;
        self.b.build_unconditional_branch(head)?;
        self.b.position_at_end(done);
        Ok(())
    }

    fn aggregate(&mut self, dest: &PlaceRef<'ctx>, kind: &Aggregate, ops: &[Operand]) -> R<()> {
        let (base, payload) = match kind {
            Aggregate::Tuple | Aggregate::Struct(_) => (dest.ptr, self.cg.llty(&dest.ty)),
            Aggregate::Array(elem) => {
                let et = self.cg.llty(elem);
                for (i, o) in ops.iter().enumerate() {
                    let idx = self.cg.size_ty().const_int(i as u64, false);
                    let p = unsafe { self.b.build_in_bounds_gep(et, dest.ptr, &[idx], "")? };
                    self.write(p, o)?;
                }
                return Ok(());
            }
            Aggregate::Enum(_, v) | Aggregate::Option(_, v) | Aggregate::Result(_, v) => {
                let t = &dest.ty;
                let tag = match t {
                    Ty::Adt(id) => match &self.cg.air.adt(*id).kind {
                        aether_air::AdtKind::Enum { variants, .. } => variants[*v as usize].discriminant,
                        _ => unreachable!(),
                    },
                    _ => i128::from(*v),
                };
                let et = self.cg.llty(t).into_struct_type();
                let tt = self.cg.tag_ty(t);
                let p = self.b.build_struct_gep(et, dest.ptr, 0, "")?;
                self.b.build_store(p, tt.const_int(tag as u64, true))?;
                let p = self.b.build_struct_gep(et, dest.ptr, 1, "")?;
                (p, self.cg.payload_ty(t, *v).into())
            }
        };
        let st = payload.into_struct_type();
        for (i, o) in ops.iter().enumerate() {
            let p = self.b.build_struct_gep(st, base, i as u32, "")?;
            self.write(p, o)?;
        }
        Ok(())
    }

    /// The variant index of an enum, `Option` or `Result` at `ptr`, as `i32`.
    pub fn variant_index(&self, ptr: PointerValue<'ctx>, t: &Ty) -> R<IntValue<'ctx>> {
        let et = self.cg.llty(t).into_struct_type();
        let tt = self.cg.tag_ty(t);
        let p = self.b.build_struct_gep(et, ptr, 0, "")?;
        let tag = self.b.build_load(tt, p, "tag")?.into_int_value();
        let i32t = self.cg.ctx.i32_type();
        let discriminants: Vec<i128> = match t {
            Ty::Adt(id) => match &self.cg.air.adt(*id).kind {
                aether_air::AdtKind::Enum { variants, .. } => {
                    variants.iter().map(|v| v.discriminant).collect()
                }
                _ => unreachable!(),
            },
            _ => vec![0, 1],
        };
        if discriminants.iter().enumerate().all(|(i, d)| *d == i as i128) {
            return Ok(self.b.build_int_z_extend_or_bit_cast(tag, i32t, "")?);
        }
        // Discriminants that aren't indices: compare with each.
        let mut index = i32t.const_zero();
        for (i, d) in discriminants.iter().enumerate().skip(1) {
            let is = self
                .b
                .build_int_compare(IntPredicate::EQ, tag, tt.const_int(*d as u64, true), "")?;
            index = self
                .b
                .build_select(is, i32t.const_int(i as u64, false), index, "")?
                .into_int_value();
        }
        Ok(index)
    }

    fn cast(&self, v: BasicValueEnum<'ctx>, from: &Ty, to: &Ty) -> R<BasicValueEnum<'ctx>> {
        let signed = matches!(from, Ty::Int(i) if i.signed());
        Ok(match (from, to) {
            (Ty::Int(_) | Ty::Bool | Ty::Char, Ty::Int(_) | Ty::Char) => {
                let target = self.cg.llty(to).into_int_type();
                self.b
                    .build_int_cast_sign_flag(v.into_int_value(), target, signed, "")?
                    .into()
            }
            (Ty::Int(_), Ty::Float(f)) => {
                let target = self.cg.float_ty(*f);
                if signed {
                    self.b
                        .build_signed_int_to_float(v.into_int_value(), target, "")?
                        .into()
                } else {
                    self.b
                        .build_unsigned_int_to_float(v.into_int_value(), target, "")?
                        .into()
                }
            }
            (Ty::Float(a), Ty::Float(b)) => {
                let target = self.cg.float_ty(*b);
                match (a, b) {
                    (FloatTy::F32, FloatTy::F64) => {
                        self.b.build_float_ext(v.into_float_value(), target, "")?.into()
                    }
                    (FloatTy::F64, FloatTy::F32) => {
                        self.b.build_float_trunc(v.into_float_value(), target, "")?.into()
                    }
                    _ => v,
                }
            }
            (a, b) if a == b => v,
            (a, b) => return Err(CgError(format!("internal error: cast from `{a:?}` to `{b:?}`"))),
        })
    }

    fn binary(&mut self, op: BinOp, a: &Operand, b: &Operand) -> R<BasicValueEnum<'ctx>> {
        let t = self.operand_ty(a);
        // `==` on references compares the values (SPEC 5.6).
        if let Ty::Ref { inner, .. } = &t
            && !matches!(**inner, Ty::Slice(_))
            && matches!(op, BinOp::Eq | BinOp::Ne)
        {
            let eq = self.cg.eq_fn(inner)?;
            let pa = self.scalar(a)?;
            let pb = self.scalar(b)?;
            let r = basic(
                self.b
                    .build_call(eq, &[pa.into(), pb.into()], "")?
                    .try_as_basic_value(),
            )
            .into_int_value();
            return Ok(match op {
                BinOp::Eq => r.into(),
                _ => self.b.build_not(r, "")?.into(),
            });
        }
        if !self.cg.is_scalar(&t) {
            // `==` and `!=` on records, enums and strings.
            let eq = self.cg.eq_fn(&t)?;
            let pa = self.operand_ptr(a)?;
            let pb = self.operand_ptr(b)?;
            let r = basic(
                self.b
                    .build_call(eq, &[pa.into(), pb.into()], "")?
                    .try_as_basic_value(),
            )
            .into_int_value();
            return Ok(match op {
                BinOp::Eq => r.into(),
                BinOp::Ne => self.b.build_not(r, "")?.into(),
                _ => unreachable!("`{op:?}` on `{t:?}`"),
            });
        }
        let x = self.scalar(a)?;
        let y = self.scalar(b)?;
        scalar_binary(self.cg, &self.b, op, &t, x, y)
    }

    /// Integer arithmetic giving the result and whether it failed.
    fn checked(&mut self, op: BinOp, a: &Operand, b: &Operand) -> R<(IntValue<'ctx>, IntValue<'ctx>)> {
        let Ty::Int(i) = self.operand_ty(a) else {
            unreachable!("checked arithmetic on a non-integer")
        };
        let rhs_ty = self.operand_ty(b);
        let x = self.scalar(a)?.into_int_value();
        let y = self.scalar(b)?.into_int_value();
        let it = x.get_type();
        let signed = i.signed();
        let bld = &self.b;
        Ok(match op {
            BinOp::Add | BinOp::Sub | BinOp::Mul => {
                let name = match (op, signed) {
                    (BinOp::Add, true) => "llvm.sadd.with.overflow",
                    (BinOp::Add, false) => "llvm.uadd.with.overflow",
                    (BinOp::Sub, true) => "llvm.ssub.with.overflow",
                    (BinOp::Sub, false) => "llvm.usub.with.overflow",
                    (_, true) => "llvm.smul.with.overflow",
                    (_, false) => "llvm.umul.with.overflow",
                };
                let f = self.intrinsic(name, &[it.into()])?;
                let r = basic(bld.build_call(f, &[x.into(), y.into()], "")?.try_as_basic_value())
                    .into_struct_value();
                (
                    bld.build_extract_value(r, 0, "")?.into_int_value(),
                    bld.build_extract_value(r, 1, "")?.into_int_value(),
                )
            }
            BinOp::Div | BinOp::Rem => {
                let mut failed = bld.build_int_compare(IntPredicate::EQ, y, it.const_zero(), "")?;
                if signed {
                    let min = it.const_int(1u64 << (it.get_bit_width() - 1), false);
                    let is_min = bld.build_int_compare(IntPredicate::EQ, x, min, "")?;
                    let minus_one = bld.build_int_compare(IntPredicate::EQ, y, it.const_all_ones(), "")?;
                    let ov = bld.build_and(is_min, minus_one, "")?;
                    failed = bld.build_or(failed, ov, "")?;
                }
                let y = bld
                    .build_select(failed, it.const_int(1, false), y, "")?
                    .into_int_value();
                let r = match (op, signed) {
                    (BinOp::Div, true) => bld.build_int_signed_div(x, y, "")?,
                    (BinOp::Div, false) => bld.build_int_unsigned_div(x, y, "")?,
                    (_, true) => bld.build_int_signed_rem(x, y, "")?,
                    (_, false) => bld.build_int_unsigned_rem(x, y, "")?,
                };
                (r, failed)
            }
            BinOp::Shl | BinOp::Shr => {
                // A shift by the width or more fails; a negative amount is
                // a large one, unsigned.
                let width = y.get_type().const_int(u64::from(it.get_bit_width()), false);
                let failed = bld.build_int_compare(IntPredicate::UGE, y, width, "")?;
                let y_signed = matches!(rhs_ty, Ty::Int(r) if r.signed());
                let amount = bld.build_int_cast_sign_flag(y, it, y_signed, "")?;
                let amount = bld
                    .build_select(failed, it.const_zero(), amount, "")?
                    .into_int_value();
                let r = match (op, signed) {
                    (BinOp::Shl, _) => bld.build_left_shift(x, amount, "")?,
                    (_, s) => bld.build_right_shift(x, amount, s, "")?,
                };
                (r, failed)
            }
            _ => unreachable!("`{op:?}` is never checked"),
        })
    }

    // ---- terminators ----------------------------------------------------

    fn unwind_to(&mut self, u: Unwind) -> BasicBlock<'ctx> {
        match u {
            Unwind::Cleanup(bb) => self.blocks[bb.0 as usize],
            Unwind::Continue => self.raised(),
        }
    }

    fn raised(&mut self) -> BasicBlock<'ctx> {
        if let Some(bb) = self.raised {
            return bb;
        }
        let bb = self.cg.ctx.append_basic_block(self.fv, "raised");
        let b = self.cg.ctx.create_builder();
        b.position_at_end(bb);
        b.build_return(Some(&self.code(true))).expect("positioned");
        self.raised = Some(bb);
        bb
    }

    /// What this function returns when it ends: by raising, or not.
    fn code(&self, raised: bool) -> IntValue<'ctx> {
        match (self.frame, raised) {
            (Some(_), true) => self.cg.ctx.i8_type().const_int(POLL_RAISED, false),
            (Some(_), false) => self.cg.ctx.i8_type().const_int(POLL_READY, false),
            (None, r) => self.cg.ctx.bool_type().const_int(u64::from(r), false),
        }
    }

    /// `start[f](&var frame, args...)`: the arguments into the frame, at
    /// state 0.
    fn start(&mut self, id: FnId, args: &[Operand]) -> R<()> {
        let frame = self.scalar(&args[0])?.into_pointer_value();
        self.start_in(id, frame, &args[1..])
    }

    /// Puts a call's arguments in `frame`, at state 0.
    fn start_in(&mut self, id: FnId, frame: PointerValue<'ctx>, args: &[Operand]) -> R<()> {
        let st = self.cg.frames[&id];
        let p = self.b.build_struct_gep(st, frame, 0, "")?;
        self.b.build_store(p, self.cg.ctx.i32_type().const_zero())?;
        for (i, a) in args.iter().enumerate() {
            let k = self
                .cg
                .frame_field(id, Local(i as u32 + 1))
                .expect("parameters are in the frame");
            let p = self.b.build_struct_gep(st, frame, k, "")?;
            self.write(p, a)?;
        }
        Ok(())
    }

    /// `spawn[f](&var group, capacity, args...) -> Bool` (SPEC E.19): the
    /// runtime gives a frame for the new task, or null when the group is
    /// full; the call starts in the frame, and the runtime polls it from
    /// then on. When there's no frame, the arguments are dropped.
    fn spawn(&mut self, id: FnId, args: &[Operand], dest: &Place) -> R<()> {
        let ctx = self.cg.ctx;
        let group = self.scalar(&args[0])?;
        let capacity = self.scalar(&args[1])?;
        let frame_ty = Ty::Frame(id);
        let size = ctx.i64_type().const_int(self.cg.size_of(&frame_ty), false);
        let align = ctx
            .i64_type()
            .const_int(u64::from(self.cg.align_of(&frame_ty)), false);
        let poll = self.cg.fns[id.0 as usize].as_global_value().as_pointer_value();
        let frame = self
            .rt(
                "aether_rt_group_spawn",
                &[
                    group.into(),
                    capacity.into(),
                    poll.into(),
                    size.into(),
                    align.into(),
                ],
            )?
            .unwrap()
            .into_pointer_value();
        let d = self.place(dest)?.ptr;
        let full = self.b.build_is_null(frame, "")?;
        let rest = args[2..].to_vec();
        let params: Vec<Ty> = {
            let g = self.cg.air.function(id);
            (1..=g.params).map(|i| g.locals[i as usize].ty.clone()).collect()
        };
        self.branch(
            full,
            |fx| {
                for (a, t) in rest.iter().zip(&params) {
                    if fx.cg.needs_drop(t) {
                        let glue = fx.cg.drop_glue(t)?;
                        let p = fx.operand_ptr(a)?;
                        fx.b.build_call(glue, &[p.into()], "")?;
                    }
                }
                fx.b.build_store(d, ctx.i8_type().const_zero())?;
                Ok(())
            },
            |fx| {
                fx.start_in(id, frame, &rest)?;
                fx.b.build_store(d, ctx.i8_type().const_int(1, false))?;
                Ok(())
            },
        )
    }

    /// `poll[f](&var frame) -> T?`: `Some` of its result once it has
    /// returned, `None` while it waits; a raise goes to `fail`.
    fn poll(
        &mut self,
        id: FnId,
        args: &[Operand],
        dest: &Place,
        next: BasicBlock<'ctx>,
        fail: BasicBlock<'ctx>,
    ) -> R<()> {
        let ctx = self.cg.ctx;
        let st = self.cg.frames[&id];
        let frame = self.scalar(&args[0])?.into_pointer_value();
        let fv = self.cg.fns[id.0 as usize];
        let r = basic(self.b.build_call(fv, &[frame.into()], "")?.try_as_basic_value()).into_int_value();
        let d = self.place(dest)?;
        let (ready, pending) = (
            ctx.append_basic_block(self.fv, "ready"),
            ctx.append_basic_block(self.fv, "pending"),
        );
        let i8t = ctx.i8_type();
        self.b.build_switch(
            r,
            fail,
            &[
                (i8t.const_int(POLL_READY, false), ready),
                (i8t.const_int(POLL_PENDING, false), pending),
            ],
        )?;
        self.b.position_at_end(ready);
        self.cg.set_variant(&self.b, d.ptr, &d.ty, 1)?;
        let ret = self.cg.air.function(id).ret().clone();
        let to = self.cg.payload_field(&self.b, d.ptr, &d.ty, 1, 0)?;
        let k = self.cg.frame_field(id, Local(0)).expect("`_0` is in the frame");
        let from = self.b.build_struct_gep(st, frame, k, "")?;
        if !self.cg.is_zst(&ret) {
            self.copy(to, from, &ret)?;
        }
        self.b.build_unconditional_branch(next)?;
        self.b.position_at_end(pending);
        self.cg.set_variant(&self.b, d.ptr, &d.ty, 0)?;
        self.b.build_unconditional_branch(next)?;
        Ok(())
    }

    fn unreachable_block(&self) -> R<BasicBlock<'ctx>> {
        let bb = self.cg.ctx.append_basic_block(self.fv, "unreachable");
        let b = self.cg.ctx.create_builder();
        b.position_at_end(bb);
        b.build_unreachable()?;
        Ok(bb)
    }

    fn terminator(&mut self, term: &Terminator) -> R<()> {
        let ctx = self.cg.ctx;
        match term {
            Terminator::Goto(bb) => {
                self.b.build_unconditional_branch(self.blocks[bb.0 as usize])?;
            }
            Terminator::If { cond, then, else_ } => {
                let c = self.scalar(cond)?.into_int_value();
                self.b.build_conditional_branch(
                    c,
                    self.blocks[then.0 as usize],
                    self.blocks[else_.0 as usize],
                )?;
            }
            Terminator::Switch {
                value,
                cases,
                default,
            } => {
                let v = self.scalar(value)?.into_int_value();
                let it = v.get_type();
                let default = match default {
                    Some(bb) => self.blocks[bb.0 as usize],
                    None => self.unreachable_block()?,
                };
                let cases: Vec<_> = cases
                    .iter()
                    .map(|(k, bb)| (it.const_int(*k as u64, true), self.blocks[bb.0 as usize]))
                    .collect();
                self.b.build_switch(v, default, &cases)?;
            }
            Terminator::Call {
                callee,
                args,
                dest,
                next,
                unwind,
            } => {
                if let Callee::Spawn(id) = callee {
                    self.spawn(*id, args, dest)?;
                    let next = next.expect("a spawn returns");
                    self.b.build_unconditional_branch(self.blocks[next.0 as usize])?;
                    return Ok(());
                }
                if let Callee::Start(id) = callee {
                    self.start(*id, args)?;
                    let next = next.expect("a start returns");
                    self.b.build_unconditional_branch(self.blocks[next.0 as usize])?;
                    return Ok(());
                }
                if let Callee::Poll(id) = callee {
                    let next = self.blocks[next.expect("a poll returns").0 as usize];
                    let fail = self.unwind_to(*unwind);
                    return self.poll(*id, args, dest, next, fail);
                }
                if let Callee::Value(f) = callee {
                    return self.call_value(f, args, dest, *next, *unwind);
                }
                if let Callee::Dyn(n) = callee {
                    return self.call_dyn(*n, args, dest, *next, *unwind);
                }
                let Callee::Fn(id) = callee else {
                    let Callee::Builtin(b) = callee else {
                        unreachable!()
                    };
                    let raised = self.builtin(b, args, dest)?;
                    let to = match next {
                        Some(bb) => self.blocks[bb.0 as usize],
                        None => self.unreachable_block()?,
                    };
                    match raised {
                        Some(r) => {
                            let fail = self.unwind_to(*unwind);
                            self.b.build_conditional_branch(r, fail, to)?;
                        }
                        None => {
                            self.b.build_unconditional_branch(to)?;
                        }
                    }
                    return Ok(());
                };
                let g = self.cg.air.function(*id);
                let fv = self.cg.fns[id.0 as usize];
                let mut values: Vec<BasicMetadataValueEnum> = Vec::new();
                if !self.cg.is_zst(g.ret()) {
                    values.push(self.place(dest)?.ptr.into());
                }
                for (i, a) in args.iter().enumerate() {
                    let t = &g.locals[i + 1].ty;
                    if self.cg.is_scalar(t) {
                        values.push(self.scalar(a)?.into());
                    } else {
                        // The callee owns its copy.
                        let tmp = self.alloca(t, "arg")?;
                        self.write(tmp, a)?;
                        values.push(tmp.into());
                    }
                }
                let raised = basic(self.b.build_call(fv, &values, "")?.try_as_basic_value()).into_int_value();
                let ok = match next {
                    Some(bb) => self.blocks[bb.0 as usize],
                    None => self.unreachable_block()?,
                };
                let fail = self.unwind_to(*unwind);
                self.b.build_conditional_branch(raised, fail, ok)?;
            }
            Terminator::Assert {
                cond,
                expected,
                fault,
                next,
                unwind,
            } => {
                let c = self.scalar(cond)?.into_int_value();
                let fail = ctx.append_basic_block(self.fv, "fault");
                let ok = self.blocks[next.0 as usize];
                if *expected {
                    self.b.build_conditional_branch(c, ok, fail)?;
                } else {
                    self.b.build_conditional_branch(c, fail, ok)?;
                }
                self.b.position_at_end(fail);
                let kind = match fault {
                    RuntimeFault::Arithmetic => FAULT_ARITHMETIC,
                    RuntimeFault::Contract => FAULT_CONTRACT,
                    RuntimeFault::Memory => FAULT_MEMORY,
                };
                let null = self.cg.ptr().const_null();
                let zero = ctx.i32_type().const_zero();
                self.raise(kind, zero, null, 0)?;
                let to = self.unwind_to(*unwind);
                self.b.build_unconditional_branch(to)?;
            }
            Terminator::Raise { value, unwind } => {
                let t = self.operand_ty(value);
                let Ty::Adt(id) = t else {
                    unreachable!("raise of `{t:?}`")
                };
                let tmp = self.alloca(&t, "fault")?;
                self.write(tmp, value)?;
                let size = self.cg.size_of(&t);
                let variant = self.variant_index(tmp, &t)?;
                self.raise(id.0, variant, tmp, size)?;
                let to = self.unwind_to(*unwind);
                self.b.build_unconditional_branch(to)?;
            }
            Terminator::Resume => {
                self.b.build_return(Some(&self.code(true)))?;
            }
            Terminator::Return => {
                self.b.build_return(Some(&self.code(false)))?;
            }
            Terminator::Suspend { resume } => {
                let (id, frame) = self.frame.expect("`suspend` is in an async function");
                let state = self
                    .f
                    .frame
                    .as_ref()
                    .and_then(|fr| fr.resumes.iter().position(|b| b == resume));
                let state = state.expect("a resume point") as u64 + 1;
                let p = self.b.build_struct_gep(self.cg.frames[&id], frame, 0, "")?;
                self.b.build_store(p, ctx.i32_type().const_int(state, false))?;
                self.b
                    .build_return(Some(&ctx.i8_type().const_int(POLL_PENDING, false)))?;
            }
            Terminator::Unreachable => {
                self.b.build_unreachable()?;
            }
        }
        Ok(())
    }

    /// Adds a block's work to the simulator's cycle count
    /// (`aether_rt_cycles`): one cycle per AIR statement and terminator.
    /// Counting AIR rather than machine code gives the same time in debug
    /// and release builds.
    fn count_cycles(&self, n: u64) -> R<()> {
        if !self.cg.counts_cycles {
            return Ok(());
        }
        let g = self.cg.cycles();
        let i64t = self.cg.ctx.i64_type();
        if self.cg.threads {
            // `par` workers add to it at once: the simulator counts every
            // thread's work, as if one core ran them in turn.
            self.b.build_atomicrmw(
                inkwell::AtomicRMWBinOp::Add,
                g,
                i64t.const_int(n, false),
                inkwell::AtomicOrdering::Monotonic,
            )?;
            return Ok(());
        }
        let c = self.b.build_load(i64t, g, "cycles")?.into_int_value();
        let c = self.b.build_int_add(c, i64t.const_int(n, false), "")?;
        self.b.build_store(g, c)?;
        Ok(())
    }

    /// Records a fault: its kind, variant and value.
    fn raise(&self, kind: u32, variant: IntValue<'ctx>, value: PointerValue<'ctx>, size: u64) -> R<()> {
        let f = self.cg.runtime(RT_RAISE);
        let ctx = self.cg.ctx;
        self.b.build_call(
            f,
            &[
                ctx.i32_type().const_int(u64::from(kind), false).into(),
                variant.into(),
                value.into(),
                ctx.i64_type().const_int(size, false).into(),
            ],
            "",
        )?;
        Ok(())
    }
}

/// Loads a value; `Bool` becomes `i1`.
pub(crate) fn load_value<'ctx>(
    cg: &Codegen<'ctx, '_>,
    b: &Builder<'ctx>,
    ptr: PointerValue<'ctx>,
    t: &Ty,
) -> R<BasicValueEnum<'ctx>> {
    let v = b.build_load(cg.llty(t), ptr, "")?;
    if *t == Ty::Bool {
        let byte = v.into_int_value();
        return Ok(b
            .build_int_compare(IntPredicate::NE, byte, byte.get_type().const_zero(), "")?
            .into());
    }
    Ok(v)
}

/// Stores a value; an `i1` is widened to a byte.
pub(crate) fn store_value<'ctx>(
    cg: &Codegen<'ctx, '_>,
    b: &Builder<'ctx>,
    ptr: PointerValue<'ctx>,
    v: BasicValueEnum<'ctx>,
    t: &Ty,
) -> R<()> {
    if *t == Ty::Bool {
        let byte = b.build_int_z_extend(v.into_int_value(), cg.ctx.i8_type(), "")?;
        b.build_store(ptr, byte)?;
    } else {
        b.build_store(ptr, v.as_basic_value_enum())?;
    }
    Ok(())
}

/// An operation on two scalars of type `t`, that can't fail.
pub(crate) fn scalar_binary<'ctx>(
    cg: &Codegen<'ctx, '_>,
    b: &Builder<'ctx>,
    op: BinOp,
    t: &Ty,
    x: BasicValueEnum<'ctx>,
    y: BasicValueEnum<'ctx>,
) -> R<BasicValueEnum<'ctx>> {
    if let Ty::Float(_) = t {
        let (x, y) = (x.into_float_value(), y.into_float_value());
        let cmp = |p| -> R<BasicValueEnum<'ctx>> { Ok(b.build_float_compare(p, x, y, "")?.into()) };
        return match op {
            BinOp::Add => Ok(b.build_float_add(x, y, "")?.into()),
            BinOp::Sub => Ok(b.build_float_sub(x, y, "")?.into()),
            BinOp::Mul => Ok(b.build_float_mul(x, y, "")?.into()),
            BinOp::Div => Ok(b.build_float_div(x, y, "")?.into()),
            BinOp::Rem => Ok(b.build_float_rem(x, y, "")?.into()),
            BinOp::Eq => cmp(FloatPredicate::OEQ),
            BinOp::Ne => cmp(FloatPredicate::UNE),
            BinOp::Lt => cmp(FloatPredicate::OLT),
            BinOp::Le => cmp(FloatPredicate::OLE),
            BinOp::Gt => cmp(FloatPredicate::OGT),
            BinOp::Ge => cmp(FloatPredicate::OGE),
            _ => Err(CgError(format!("internal error: `{op:?}` on a float"))),
        };
    }
    if let Ty::Ref { .. } | Ty::Owned(_) = t {
        let x = b.build_ptr_to_int(x.into_pointer_value(), cg.size_ty(), "")?;
        let y = b.build_ptr_to_int(y.into_pointer_value(), cg.size_ty(), "")?;
        return scalar_binary(cg, b, op, &Ty::Int(IntTy::Size), x.into(), y.into());
    }
    let signed = matches!(t, Ty::Int(i) if i.signed());
    let (x, y) = (x.into_int_value(), y.into_int_value());
    let cmp = |p| -> R<BasicValueEnum<'ctx>> { Ok(b.build_int_compare(p, x, y, "")?.into()) };
    let shift_amount = || b.build_int_cast_sign_flag(y, x.get_type(), false, "");
    match op {
        BinOp::Add => Ok(b.build_int_add(x, y, "")?.into()),
        BinOp::Sub => Ok(b.build_int_sub(x, y, "")?.into()),
        BinOp::Mul => Ok(b.build_int_mul(x, y, "")?.into()),
        BinOp::Div if signed => Ok(b.build_int_signed_div(x, y, "")?.into()),
        BinOp::Div => Ok(b.build_int_unsigned_div(x, y, "")?.into()),
        BinOp::Rem if signed => Ok(b.build_int_signed_rem(x, y, "")?.into()),
        BinOp::Rem => Ok(b.build_int_unsigned_rem(x, y, "")?.into()),
        BinOp::Shl => Ok(b.build_left_shift(x, shift_amount()?, "")?.into()),
        BinOp::Shr => Ok(b.build_right_shift(x, shift_amount()?, signed, "")?.into()),
        BinOp::BitAnd => Ok(b.build_and(x, y, "")?.into()),
        BinOp::BitOr => Ok(b.build_or(x, y, "")?.into()),
        BinOp::BitXor => Ok(b.build_xor(x, y, "")?.into()),
        BinOp::Eq => cmp(IntPredicate::EQ),
        BinOp::Ne => cmp(IntPredicate::NE),
        BinOp::Lt => cmp(if signed {
            IntPredicate::SLT
        } else {
            IntPredicate::ULT
        }),
        BinOp::Le => cmp(if signed {
            IntPredicate::SLE
        } else {
            IntPredicate::ULE
        }),
        BinOp::Gt => cmp(if signed {
            IntPredicate::SGT
        } else {
            IntPredicate::UGT
        }),
        BinOp::Ge => cmp(if signed {
            IntPredicate::SGE
        } else {
            IntPredicate::UGE
        }),
    }
}
