//! The LLVM backend: AIR to object files, through `inkwell`.
//!
//! [`LlvmBackend`] implements [`aether_air::backend::Backend`]. [`codegen`]
//! turns an AIR module into an LLVM module, which the backend optimises (in
//! release builds) and writes as an object file. Tests run the LLVM module
//! in LLVM's JIT instead.
//!
//! # Code
//!
//! Every AIR local gets a stack slot (`alloca`) and every use loads or
//! stores it, as rustc does without optimisation. LLVM's `mem2reg` turns
//! the slots into registers in release builds.
//!
//! # Data
//!
//! Layouts follow SPEC 4, so they match the memory report:
//!
//! - **Scalars:** integers by width; `Size` is `i64`. Quantities are
//!   `float`. `Duration` and `Instant` are `i64`. `Char` is `i32`. `Bool`
//!   is `i8` in memory and `i1` in registers.
//! - **Records:** tuples, structs and packets are LLVM structs, with fields
//!   in order and natural alignment. `[T; N]` is `[N x T]`.
//! - **Enums,** `Option` and `Result` are `{ tag, union }`. The union is an
//!   integer array as large and as aligned as the largest payload, and each
//!   variant's payload is a struct of its fields. The tag holds the
//!   variant's discriminant; for `Option` and `Result` it holds the
//!   variant's index.
//! - **Strings and references:** `Str` and `&[T]` are `{ ptr, i64 }`. Other
//!   references are pointers. `Owned<T>` is a pointer to the pool slot,
//!   where the `T` sits. Peripherals are `i64` handles.
//! - **Collections:** `Vec<T, N>` is `{ [N x T], i64 len }`.
//!   `Ring<T, N>` is `{ [N x T], i32 head, i32 len }`, where `head` is the
//!   index of the oldest item.
//!
//! # Calls and faults
//!
//! An Aether function compiles to
//! `zeroext i1 @"qualified.name"(ptr %ret, params...)`:
//!
//! - **`%ret`** points to where the result goes. It is left out when the
//!   result has no size (`()` or `!`).
//! - **Parameters:** scalars (integers, floats, `Bool`, `Char`, thin
//!   references, `Owned<T>`, peripherals) are passed by value. Everything
//!   else is passed as a pointer to a copy that the callee owns.
//! - **The `i1` result says whether the call raised.** On a raise, the
//!   fault has been recorded with `aether_rt_raise`, and the caller follows
//!   its unwind edge: it drops what it owns and returns `true` in turn.
//!
//! So a raise is a status flag checked after every call, not LLVM's
//! exception unwinding. This needs no unwind tables, personality function
//! or unwinder library, and works the same on `wasm32`. Each call costs a
//! branch, and a raise takes time in proportion to how deep it is.
//!
//! # The runtime
//!
//! Compiled code calls the runtime for what it can't do itself:
//!
//! - `void aether_rt_raise(i32 kind, ptr value, i64 size)` records a fault.
//!   For a user fault, `kind` is the fault type's index in the AIR module,
//!   and `value` points to the fault value. Runtime faults use
//!   [`FAULT_ARITHMETIC`] and [`FAULT_CONTRACT`], with no value.
//! - `void aether_rt_owned_drop(ptr slot)` returns a pool slot. Whatever
//!   the slot held has been dropped already.
//!
//! `clamp`, `try_from` and `from_counts` are computed inline. The other
//! built-in operations (channels, pools, collections, peripherals, `log`
//! and the rest) aren't compiled yet: they call the runtime from sitting 32.

mod func;
mod glue;
mod ty;

pub use inkwell;

use std::collections::HashMap;

use aether_air::backend::{self, Backend, OptLevel, Output, Request, Target};
use aether_air::{AdtId, Module, Ty};
use inkwell::OptimizationLevel;
use inkwell::attributes::{Attribute, AttributeLoc};
use inkwell::builder::BuilderError;
use inkwell::context::Context;
use inkwell::module::{Linkage, Module as LlModule};
use inkwell::passes::PassBuilderOptions;
use inkwell::targets::{
    CodeModel, FileType, InitializationConfig, RelocMode, Target as LlTarget, TargetData, TargetMachine,
    TargetTriple,
};
use inkwell::types::{BasicMetadataTypeEnum, StructType};
use inkwell::values::{FunctionValue, GlobalValue};

/// The `kind` of an `ArithmeticFault` given to `aether_rt_raise`.
pub const FAULT_ARITHMETIC: u32 = 0xFFFF_FF01;
/// The `kind` of a `ContractFault` given to `aether_rt_raise`.
pub const FAULT_CONTRACT: u32 = 0xFFFF_FF02;

/// The runtime functions compiled code calls.
pub const RT_RAISE: &str = "aether_rt_raise";
pub const RT_OWNED_DROP: &str = "aether_rt_owned_drop";

/// The LLVM backend.
#[derive(Debug, Default)]
pub struct LlvmBackend;

impl Backend for LlvmBackend {
    fn name(&self) -> &'static str {
        "llvm"
    }

    /// `wasm32` waits for M2: SPEC 4's sizes are the host's.
    fn targets(&self) -> &[Target] {
        &[Target::SimSat, Target::Host]
    }

    fn build(&mut self, request: &Request) -> Result<Output, backend::Error> {
        let context = Context::create();
        let machine = machine(request.target, request.opt)?;
        let module = codegen(&context, request.module, &machine, request.name)?;
        if request.opt == OptLevel::Release {
            module
                .run_passes("default<O2>", &machine, PassBuilderOptions::create())
                .map_err(|e| backend::Error::new(format!("LLVM optimisation failed: {e}")))?;
        }
        std::fs::create_dir_all(request.out_dir).map_err(|e| {
            backend::Error::new(format!("cannot create `{}`: {e}", request.out_dir.display()))
        })?;
        let object = request.out_dir.join(format!("{}.o", request.name));
        machine
            .write_to_file(&module, FileType::Object, &object)
            .map_err(|e| backend::Error::new(format!("cannot write `{}`: {e}", object.display())))?;
        Ok(Output {
            objects: vec![object],
            frames: Vec::new(),
        })
    }
}

/// The LLVM target machine for a target.
pub fn machine(target: Target, opt: OptLevel) -> Result<TargetMachine, backend::Error> {
    let triple = match target {
        Target::SimSat | Target::Host => {
            LlTarget::initialize_native(&InitializationConfig::default())
                .map_err(|e| backend::Error::new(format!("LLVM can't target this machine: {e}")))?;
            TargetMachine::get_default_triple()
        }
        Target::Wasm32 => {
            LlTarget::initialize_webassembly(&InitializationConfig::default());
            TargetTriple::create("wasm32-unknown-unknown")
        }
    };
    let llvm_target = LlTarget::from_triple(&triple).map_err(|e| backend::Error::new(e.to_string()))?;
    let level = match opt {
        OptLevel::Debug => OptimizationLevel::None,
        OptLevel::Release => OptimizationLevel::Default,
    };
    llvm_target
        .create_target_machine(&triple, "generic", "", level, RelocMode::PIC, CodeModel::Default)
        .ok_or_else(|| backend::Error::new(format!("LLVM has no target machine for `{}`", target.name())))
}

/// Compiles a valid AIR module into a verified LLVM module for `machine`.
pub fn codegen<'ctx>(
    context: &'ctx Context,
    air: &Module,
    machine: &TargetMachine,
    name: &str,
) -> Result<LlModule<'ctx>, backend::Error> {
    codegen_with(context, air, machine, name, false)
}

/// Like [`codegen`], but each built-in operation the backend can't compile
/// yet becomes a call to a declared function `aether.stub.N` that nothing
/// defines. For tests: the rest of a program can be compiled and verified
/// before the runtime exists. Such a module can't be linked.
pub fn codegen_stubbed<'ctx>(
    context: &'ctx Context,
    air: &Module,
    machine: &TargetMachine,
    name: &str,
) -> Result<LlModule<'ctx>, backend::Error> {
    codegen_with(context, air, machine, name, true)
}

fn codegen_with<'ctx>(
    context: &'ctx Context,
    air: &Module,
    machine: &TargetMachine,
    name: &str,
    stub_builtins: bool,
) -> Result<LlModule<'ctx>, backend::Error> {
    let module = context.create_module(name);
    module.set_triple(&machine.get_triple());
    module.set_data_layout(&machine.get_target_data().get_data_layout());
    let mut cg = Codegen {
        ctx: context,
        module,
        td: machine.get_target_data(),
        air,
        fns: Vec::new(),
        adts: HashMap::new(),
        eqs: HashMap::new(),
        drops: HashMap::new(),
        strings: HashMap::new(),
        stub_builtins,
        stubs: 0,
    };
    for i in 0..air.adts.len() {
        cg.adt_ty(AdtId(i as u32));
    }
    cg.declare_functions();
    for (i, f) in air.functions.iter().enumerate() {
        func::define(&mut cg, i).map_err(|e| backend::Error::new(format!("in `{}`: {}", f.name, e.0)))?;
    }
    cg.module
        .verify()
        .map_err(|e| backend::Error::new(format!("internal error: invalid LLVM IR: {e}")))?;
    Ok(cg.module)
}

/// An error while compiling; becomes a [`backend::Error`].
#[derive(Debug)]
pub(crate) struct CgError(pub String);

impl From<BuilderError> for CgError {
    fn from(e: BuilderError) -> CgError {
        CgError(format!("internal error: {e}"))
    }
}

pub(crate) type R<T> = Result<T, CgError>;

/// The state shared by all functions of one module.
pub(crate) struct Codegen<'ctx, 'm> {
    pub ctx: &'ctx Context,
    pub module: LlModule<'ctx>,
    pub td: TargetData,
    pub air: &'m Module,
    /// The LLVM function of each AIR function, by index.
    pub fns: Vec<FunctionValue<'ctx>>,
    pub adts: HashMap<AdtId, StructType<'ctx>>,
    /// Equality and drop functions, made on first use, per type.
    pub eqs: HashMap<Ty, FunctionValue<'ctx>>,
    pub drops: HashMap<Ty, FunctionValue<'ctx>>,
    pub strings: HashMap<String, GlobalValue<'ctx>>,
    /// See [`codegen_stubbed`].
    pub stub_builtins: bool,
    pub stubs: u32,
}

impl<'ctx> Codegen<'ctx, '_> {
    fn declare_functions(&mut self) {
        let zeroext = self
            .ctx
            .create_enum_attribute(Attribute::get_named_enum_kind_id("zeroext"), 0);
        for f in &self.air.functions {
            let mut params: Vec<BasicMetadataTypeEnum> = Vec::new();
            if !self.is_zst(f.ret()) {
                params.push(self.ptr().into());
            }
            let mut bools = Vec::new();
            for l in &f.locals[1..=f.params as usize] {
                if self.is_scalar(&l.ty) {
                    if l.ty == Ty::Bool {
                        bools.push(params.len() as u32);
                    }
                    params.push(self.value_ty(&l.ty).into());
                } else {
                    params.push(self.ptr().into());
                }
            }
            let fv = self
                .module
                .add_function(&f.name, self.ctx.bool_type().fn_type(&params, false), None);
            fv.add_attribute(AttributeLoc::Return, zeroext);
            for i in bools {
                fv.add_attribute(AttributeLoc::Param(i), zeroext);
            }
            self.fns.push(fv);
        }
    }

    /// A runtime function, declared on first use.
    pub fn runtime(&self, name: &str) -> FunctionValue<'ctx> {
        if let Some(f) = self.module.get_function(name) {
            return f;
        }
        let void = self.ctx.void_type();
        let t = match name {
            RT_RAISE => void.fn_type(
                &[
                    self.ctx.i32_type().into(),
                    self.ptr().into(),
                    self.ctx.i64_type().into(),
                ],
                false,
            ),
            RT_OWNED_DROP => void.fn_type(&[self.ptr().into()], false),
            _ => unreachable!("no runtime function `{name}`"),
        };
        self.module.add_function(name, t, Some(Linkage::External))
    }

    /// A string literal's bytes, as a private constant.
    pub fn string(&mut self, s: &str) -> GlobalValue<'ctx> {
        if let Some(g) = self.strings.get(s) {
            return *g;
        }
        let bytes = self.ctx.const_string(s.as_bytes(), false);
        let g = self.module.add_global(bytes.get_type(), None, "str");
        g.set_initializer(&bytes);
        g.set_constant(true);
        g.set_linkage(Linkage::Private);
        g.set_unnamed_addr(true);
        self.strings.insert(s.to_string(), g);
        g
    }
}
