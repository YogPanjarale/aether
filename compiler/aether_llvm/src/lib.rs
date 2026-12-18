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
//! Compiled code calls the runtime (`runtime/aether_rt`) for what it
//! can't do itself. [`RUNTIME`] lists every function and its signature.
//! The main ones:
//!
//! - `void aether_rt_raise(i32 kind, i32 variant, ptr value, i64 size)`
//!   records a fault. For a user fault, `kind` is the fault type's index in
//!   the AIR module, `variant` the variant's index, and `value` points to
//!   the fault value. Runtime faults use [`FAULT_ARITHMETIC`] and
//!   [`FAULT_CONTRACT`], with no value.
//! - `void aether_rt_owned_drop(ptr slot)` returns a pool slot. Whatever
//!   the slot held has been dropped already.
//! - `ptr aether_rt_heap_grow(heap, old, old_size, new_size, align)` and
//!   `aether_rt_heap_free(heap, buffer, size, align)` manage a list's
//!   buffer in a heap (`list.rs`). A heap at its limit raises
//!   [`FAULT_MEMORY`], or gives the value back.
//! - `aether_rt_text_begin(text, heap)`, then the log piece calls, then
//!   `u8 aether_rt_text_end()` append formatted text to a `Text`; the end
//!   gives 0, with the text unchanged, if the heap couldn't grow it.
//! - Channels and pools are passed as pointers to their entries in the
//!   system tables; peripherals are `i64` handles. A status of 0 means
//!   success, and `k` means the error enum's variant `k - 1`.
//! - A log line is `aether_rt_log_begin(level)`, one call per piece of
//!   text or value, then `aether_rt_log_end()`.
//!
//! `Vec`, `Ring`, `clamp`, `try_from`, `from_counts` and packet encoding
//! are compiled inline (`builtin.rs`, `encode.rs`), and `{x:?}` through a
//! function per type (`debug.rs`).
//!
//! # Systems
//!
//! Each system becomes tables laid out as in `runtime/aether_rt/src/abi.rs`
//! (`system.rs`): channels with their buffers, pools with their slots and
//! bitmaps, and tasks with static storage for their `owns` and `state`.
//! `aether_program` points to them and to the fault names, and `main`
//! passes it to `aether_rt_main`. [`link`] makes the executable.

mod boxed;
mod builtin;
mod debug;
mod dwarf;
mod encode;
mod func;
mod glue;
pub mod jit;
pub mod js;
mod link;
mod list;
mod map;
mod rt;
mod stack;
mod system;
mod ty;
pub mod uf2;

pub use link::{
    WINDOWS_RUST_TARGET, link, link_rp2040, link_wasm, link_windows, os_runtime_library,
    rp2040_runtime_library, runtime_library, wasm_runtime_library, windows_runtime_library,
};

pub use inkwell;

use std::collections::HashMap;

use aether_air::backend::{self, Backend, OptLevel, Output, Request, Target};
use aether_air::{AdtId, ChannelId, FnId, Local, Module, PoolId, Ty};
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
use inkwell::types::{BasicMetadataTypeEnum, BasicTypeEnum, StructType};
use inkwell::values::{FunctionValue, GlobalValue, PointerValue};

/// The `kind` of an `ArithmeticFault` given to `aether_rt_raise`.
pub const FAULT_ARITHMETIC: u32 = 0xFFFF_FF01;
/// The `kind` of a `ContractFault` given to `aether_rt_raise`.
pub const FAULT_CONTRACT: u32 = 0xFFFF_FF02;
/// The `kind` of `MemoryFault.Exhausted`: a heap at its limit. (`0xFFFF_FF03`
/// is the runtime's `TimingFault`.)
pub const FAULT_MEMORY: u32 = 0xFFFF_FF04;

/// The runtime functions compiled code calls.
pub const RT_RAISE: &str = "aether_rt_raise";
pub const RT_OWNED_DROP: &str = "aether_rt_owned_drop";
/// The runtime's preemption point at each loop iteration (`Builtin::Tick`).
pub const RT_TICK: &str = "aether_rt_tick";
/// The runtime's flag saying whether a tick has anything to do.
pub const RT_TICKING: &str = "aether_rt_ticking";
/// The runtime's cycle count, which compiled code adds to.
pub const RT_CYCLES: &str = "aether_rt_cycles";

/// Every runtime function and its signature: the result, then the
/// parameters. `v` is void, `p` a pointer, `b` `u8`, `h` `u16`, `i` `u32`,
/// `l` 64 bits, `f` `f32` and `d` `f64`. `runtime/aether_rt` defines them.
pub const RUNTIME: &[(&str, &str)] = &[
    (RT_RAISE, "viipl"),
    (RT_OWNED_DROP, "vp"),
    ("aether_rt_pool_take", "pp"),
    ("aether_rt_heap_grow", "ppplll"),
    ("aether_rt_heap_free", "vppll"),
    ("aether_rt_text_begin", "vpp"),
    ("aether_rt_text_end", "b"),
    ("aether_rt_map_find", "pppp"),
    ("aether_rt_map_entry", "pppppp"),
    ("aether_rt_map_entry_tagged", "ppppppi"),
    ("aether_rt_group_spawn", "pplpll"),
    ("aether_rt_group_len", "lp"),
    ("aether_rt_core_channel", "ppl"),
    ("aether_rt_core_send", "bpp"),
    ("aether_rt_core_try_send", "bpp"),
    ("aether_rt_core_try_recv", "bpp"),
    ("aether_rt_core_recv", "bpp"),
    ("aether_rt_core_id", "l"),
    ("aether_rt_core_count", "l"),
    ("aether_rt_reply_reserve", "lp"),
    ("aether_rt_reply_answer", "bplp"),
    ("aether_rt_reply_owns", "bpl"),
    ("aether_rt_reply_wait", "bplp"),
    ("aether_rt_map_remove", "bpppp"),
    ("aether_rt_map_free", "vppp"),
    ("aether_rt_hash_bytes", "lpl"),
    ("aether_rt_send", "bpp"),
    ("aether_rt_try_send", "bpp"),
    ("aether_rt_try_recv", "bpp"),
    ("aether_rt_recv", "bpp"),
    ("aether_rt_wait_until", "bl"),
    ("aether_rt_par", "blpp"),
    ("aether_rt_scope", "bpp"),
    ("aether_rt_spawn", "vlppl"),
    ("aether_rt_js_raised", "vb"),
    ("aether_rt_wait_signal", "bi"),
    ("aether_rt_take", "vpp"),
    ("aether_rt_clock_now", "l"),
    ("aether_rt_fault_count", "h"),
    ("aether_rt_tick", "b"),
    ("aether_rt_ccsds_sequence", "hh"),
    ("aether_rt_crc16", "hpl"),
    ("aether_rt_peripheral", "li"),
    ("aether_rt_adc_read", "blbp"),
    ("aether_rt_uart_read", "blplp"),
    ("aether_rt_uart_write", "blpl"),
    ("aether_rt_pin_into_output", "ll"),
    ("aether_rt_pin_set", "vlb"),
    ("aether_rt_log_begin", "vb"),
    ("aether_rt_log_end", "v"),
    ("aether_rt_log_text", "vpl"),
    ("aether_rt_log_i64", "vl"),
    ("aether_rt_log_u64", "vl"),
    ("aether_rt_log_f32", "vf"),
    ("aether_rt_log_f64", "vd"),
    ("aether_rt_log_bool", "vb"),
    ("aether_rt_log_char", "vi"),
    ("aether_rt_log_quantity", "vdpl"),
    ("aether_rt_log_duration", "vl"),
    ("aether_rt_main", "iipp"),
];

/// The LLVM backend.
#[derive(Debug, Default)]
pub struct LlvmBackend;

impl Backend for LlvmBackend {
    fn name(&self) -> &'static str {
        "llvm"
    }

    fn targets(&self) -> &[Target] {
        &[
            Target::SimSat,
            Target::Host,
            Target::Windows,
            Target::Rp2040,
            Target::Wasm32,
        ]
    }

    fn build(&mut self, request: &Request) -> Result<Output, backend::Error> {
        let context = Context::create();
        let machine = machine(request.target, request.opt)?;
        let module = optimised(
            &context,
            request.module,
            &machine,
            request.name,
            request.opt,
            request.target,
        )?;
        std::fs::create_dir_all(request.out_dir).map_err(|e| {
            backend::Error::new(format!("cannot create `{}`: {e}", request.out_dir.display()))
        })?;
        let object = request.out_dir.join(format!("{}.o", request.name));
        let deepest = stack::measure(&context, &module, &stack::scoped(request.module), || {
            machine
                .write_to_file(&module, FileType::Object, &object)
                .map_err(|e| backend::Error::new(format!("cannot write `{}`: {e}", object.display())))
        })?;
        let stacks = by_function(request.module, &deepest);
        let frames = frame_sizes(request.module, &module, &machine);
        let mut executable = None;
        if request.link {
            if request.module.systems.is_empty()
                && !(request.module.browser && !request.module.js_exports.is_empty())
            {
                return Err(backend::Error::new(
                    "nothing to run: the program has no `system`; `--no-link` builds just the object file",
                ));
            }
            executable = Some(if request.target == Target::Rp2040 {
                flash_image(&object, request.out_dir, request.name)?
            } else if request.target == Target::Wasm32 {
                web_module(
                    request.module,
                    &object,
                    request.out_dir,
                    request.name,
                    request.opt == OptLevel::Release,
                )?
            } else {
                let exe = request.out_dir.join(request.name);
                // A native program runs on the operating system's
                // runtime; everything else here is the simulator's.
                if request.target == Target::Windows {
                    let exe = exe.with_extension("exe");
                    let runtime = windows_runtime_library(request.opt == OptLevel::Release)?;
                    link_windows(std::slice::from_ref(&object), &runtime, &exe)?;
                    return Ok(Output {
                        objects: vec![object],
                        executable: Some(exe),
                        stacks,
                        frames,
                    });
                }
                let runtime = if request.target == Target::Host {
                    os_runtime_library(request.opt == OptLevel::Release)?
                } else {
                    runtime_library()?
                };
                link(std::slice::from_ref(&object), &runtime, &exe)?;
                exe
            });
        }
        Ok(Output {
            objects: vec![object],
            executable,
            stacks,
            frames,
        })
    }
}

/// Links an RP2040 program into `<name>.elf` and writes `<name>.uf2`, the
/// file that goes on the board; returns the `.uf2` file's path.
fn flash_image(
    object: &std::path::Path,
    dir: &std::path::Path,
    name: &str,
) -> Result<std::path::PathBuf, backend::Error> {
    let elf = dir.join(format!("{name}.elf"));
    link_rp2040(&[object.to_path_buf()], &rp2040_runtime_library()?, &elf)?;
    let bytes = std::fs::read(&elf)
        .map_err(|e| backend::Error::new(format!("cannot read `{}`: {e}", elf.display())))?;
    let segments =
        uf2::segments(&bytes).map_err(|e| backend::Error::new(format!("`{}`: {e}", elf.display())))?;
    let image = dir.join(format!("{name}.uf2"));
    std::fs::write(&image, uf2::uf2(&segments, uf2::RP2040_FAMILY))
        .map_err(|e| backend::Error::new(format!("cannot write `{}`: {e}", image.display())))?;
    Ok(image)
}

/// Links a browser program's object file again, with the release runtime
/// and without stripping, so `aether report size` can read the function
/// names (SPEC D.9). The code and data are the release module's.
pub fn wasm_with_names(
    air: &Module,
    object: &std::path::Path,
    out: &std::path::Path,
) -> Result<(), backend::Error> {
    link_wasm(
        &[object.to_path_buf()],
        &wasm_runtime_library(true)?,
        out,
        false,
        &wasm_exports(air),
    )
}

/// Links a browser program into `<name>.wasm` and writes its loader,
/// `<name>.js`; returns the `.wasm` file's path.
fn web_module(
    air: &Module,
    object: &std::path::Path,
    dir: &std::path::Path,
    name: &str,
    release: bool,
) -> Result<std::path::PathBuf, backend::Error> {
    let wasm = dir.join(format!("{name}.wasm"));
    link_wasm(
        &[object.to_path_buf()],
        &wasm_runtime_library(release)?,
        &wasm,
        release,
        &wasm_exports(air),
    )?;
    let write = |path: std::path::PathBuf, text: String| {
        std::fs::write(&path, text)
            .map_err(|e| backend::Error::new(format!("cannot write `{}`: {e}", path.display())))
    };
    write(dir.join(format!("{name}.js")), js::loader(name, air))?;
    write(dir.join(format!("{name}.d.ts")), js::types(air))?;
    // The JavaScript modules `extern "js"` blocks name go in `js/` beside
    // the loader, which imports them.
    let mut copied: Vec<(&str, String)> = Vec::new();
    for i in &air.js_imports {
        let Some(m) = &i.module else { continue };
        if copied.iter().any(|(from, _)| from == m) {
            continue;
        }
        let file = js::module_file(m);
        if let Some((other, _)) = copied.iter().find(|(_, f)| *f == file) {
            return Err(backend::Error::new(format!(
                "the JavaScript modules `{other}` and `{m}` have the same file name; rename one of them"
            )));
        }
        let to = dir.join(&file);
        let copy = std::fs::create_dir_all(dir.join("js")).and_then(|()| std::fs::copy(m, &to));
        copy.map_err(|e| {
            backend::Error::new(format!(
                "cannot copy the JavaScript module `{m}` to `{}`: {e}",
                to.display()
            ))
        })?;
        copied.push((m, file));
    }
    Ok(wasm)
}

/// What a web module exports besides its `@export(js)` functions: the
/// entry point and the scheduler, and the scratch area and fault report if
/// JavaScript calls it.
fn wasm_exports(air: &Module) -> Vec<&'static str> {
    let mut e = vec!["main", "aether_step"];
    if js::uses_signals(air) {
        e.push("aether_js_signal");
    }
    if !air.js_exports.is_empty() {
        e.extend([
            "aether_js_alloc",
            "aether_js_enter",
            "aether_js_leave",
            "aether_js_fault",
            "aether_js_fault_text",
        ]);
    }
    e
}

/// The module, compiled and, for release builds, optimised.
fn optimised<'ctx>(
    context: &'ctx Context,
    air: &Module,
    machine: &TargetMachine,
    name: &str,
    opt: OptLevel,
    target: Target,
) -> Result<LlModule<'ctx>, backend::Error> {
    // Debug builds carry debug information, except for a web page, whose
    // download size is checked (and browsers' DWARF support is an
    // extension).
    let debug_info = opt == OptLevel::Debug && target != Target::Wasm32;
    let module = codegen_for(context, air, machine, name, target, debug_info)?;
    if opt == OptLevel::Release {
        // Native programs get O3, whose loop unswitching makes a copy of a
        // loop without ticks (`Builtin::Tick`) that can be vectorised; the
        // others keep O2's smaller code.
        let pipeline = if matches!(target, Target::Host | Target::Windows) {
            "default<O3>"
        } else {
            "default<O2>"
        };
        module
            .run_passes(pipeline, machine, PassBuilderOptions::create())
            .map_err(|e| backend::Error::new(format!("LLVM optimisation failed: {e}")))?;
    }
    Ok(module)
}

/// The deepest stack below each AIR function that was compiled.
fn by_function(air: &Module, deepest: &HashMap<String, u64>) -> Vec<(aether_air::FnId, u64)> {
    air.functions
        .iter()
        .enumerate()
        .filter_map(|(i, f)| Some((aether_air::FnId(i as u32), *deepest.get(&f.name)?)))
        .collect()
}

/// The size of each async function's frame on the target, in bytes.
fn frame_sizes(air: &Module, module: &LlModule, machine: &TargetMachine) -> Vec<(aether_air::FnId, u64)> {
    let td = machine.get_target_data();
    air.functions
        .iter()
        .enumerate()
        .filter(|(_, f)| f.frame.is_some())
        .filter_map(|(i, f)| {
            let st = module.get_struct_type(&format!("frame.{}", f.name))?;
            Some((aether_air::FnId(i as u32), td.get_abi_size(&st)))
        })
        .collect()
}

/// The deepest stack below each function, and the size of each async
/// function's frame, as `aether build` would give them for `opt`, without
/// writing any files: for `aether report memory`.
#[allow(clippy::type_complexity)]
pub fn stack_sizes(
    air: &Module,
    opt: OptLevel,
) -> Result<(Vec<(aether_air::FnId, u64)>, Vec<(aether_air::FnId, u64)>), backend::Error> {
    let context = Context::create();
    let target = Target::for_module(air);
    let machine = machine(target, opt)?;
    let module = optimised(&context, air, &machine, "main", opt, target)?;
    let deepest = stack::measure(&context, &module, &stack::scoped(air), || {
        machine
            .write_to_memory_buffer(&module, FileType::Object)
            .map(drop)
            .map_err(|e| backend::Error::new(format!("LLVM couldn't compile the program: {e}")))
    })?;
    Ok((by_function(air, &deepest), frame_sizes(air, &module, &machine)))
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
        Target::Windows => {
            LlTarget::initialize_x86(&InitializationConfig::default());
            TargetTriple::create(WINDOWS_RUST_TARGET)
        }
        Target::Rp2040 => {
            LlTarget::initialize_arm(&InitializationConfig::default());
            TargetTriple::create("thumbv6m-none-eabi")
        }
    };
    // The RP2040's Cortex-M0+ runs code from fixed addresses in flash.
    let (cpu, reloc) = match target {
        Target::Rp2040 => ("cortex-m0plus", RelocMode::Static),
        // One module, linked statically.
        Target::Wasm32 => ("generic", RelocMode::Static),
        _ => ("generic", RelocMode::PIC),
    };
    let llvm_target = LlTarget::from_triple(&triple).map_err(|e| backend::Error::new(e.to_string()))?;
    let level = match opt {
        OptLevel::Debug => OptimizationLevel::None,
        OptLevel::Release => OptimizationLevel::Default,
    };
    llvm_target
        .create_target_machine(&triple, cpu, "", level, reloc, CodeModel::Default)
        .ok_or_else(|| backend::Error::new(format!("LLVM has no target machine for `{}`", target.name())))
}

/// Whether any function runs a `par` or a `thread.scope` (SPEC E.16,
/// F.11).
fn uses_par(air: &Module) -> bool {
    air.functions.iter().flat_map(|f| &f.blocks).any(|b| {
        matches!(
            b.term,
            aether_air::Terminator::Call {
                callee: aether_air::Callee::Builtin(
                    aether_air::Builtin::Par(_) | aether_air::Builtin::ThreadScope
                ),
                ..
            }
        )
    })
}

/// Compiles a valid AIR module into a verified LLVM module for `machine`,
/// for the simulator.
pub fn codegen<'ctx>(
    context: &'ctx Context,
    air: &Module,
    machine: &TargetMachine,
    name: &str,
) -> Result<LlModule<'ctx>, backend::Error> {
    codegen_for(context, air, machine, name, Target::SimSat, false)
}

/// [`codegen`] for `target`, with debug information if `debug_info`.
/// Only the simulator's time comes from the cycle count, so code for Linux
/// doesn't count cycles.
pub fn codegen_for<'ctx>(
    context: &'ctx Context,
    air: &Module,
    machine: &TargetMachine,
    name: &str,
    target: Target,
    debug_info: bool,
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
        channels: HashMap::new(),
        core_channels: HashMap::new(),
        replies: HashMap::new(),
        pools: HashMap::new(),
        encoders: HashMap::new(),
        decoders: HashMap::new(),
        debugs: HashMap::new(),
        frames: HashMap::new(),
        vtables: Vec::new(),
        threads: uses_par(air),
        counts_cycles: !matches!(target, Target::Host | Target::Windows),
        target,
        dwarf: None,
    };
    if debug_info {
        cg.dwarf = Some(dwarf::Dwarf::new(context, &cg.module, air));
    }
    for i in 0..air.adts.len() {
        cg.adt_ty(AdtId(i as u32));
    }
    cg.frame_types().map_err(|e| backend::Error::new(e.0))?;
    cg.declare_functions();
    cg.declare_vtables().map_err(|e| backend::Error::new(e.0))?;
    cg.declare_systems().map_err(|e| backend::Error::new(e.0))?;
    for (i, f) in air.functions.iter().enumerate() {
        let done = match f.kind {
            aether_air::FnKind::ExternJs => cg.define_import(i),
            aether_air::FnKind::ExternRt => cg.define_rt_import(i),
            _ => func::define(&mut cg, i),
        };
        done.map_err(|e| backend::Error::new(format!("in `{}`: {}", f.name, e.0)))?;
    }
    cg.define_exports().map_err(|e| backend::Error::new(e.0))?;
    // A web module without systems still has a program table: its faults'
    // names (SPEC D.5).
    if !air.systems.is_empty() || air.browser {
        cg.emit_program().map_err(|e| backend::Error::new(e.0))?;
    }
    if let Some(d) = &cg.dwarf {
        d.finish();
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
    /// Each channel's and pool's table entry (see `runtime/aether_rt`).
    pub channels: HashMap<ChannelId, PointerValue<'ctx>>,
    /// The template record of each `PerCore` channel (SPEC E.21).
    pub core_channels: HashMap<ChannelId, PointerValue<'ctx>>,
    /// The template record of each system's reply slots (SPEC E.22).
    pub replies: HashMap<ChannelId, PointerValue<'ctx>>,
    pub pools: HashMap<PoolId, PointerValue<'ctx>>,
    /// `encode` and `{x:?}` functions, per type.
    pub encoders: HashMap<AdtId, FunctionValue<'ctx>>,
    pub decoders: HashMap<AdtId, FunctionValue<'ctx>>,
    pub debugs: HashMap<Ty, FunctionValue<'ctx>>,
    /// The frame of each async function: `{ i32 state, the frame's locals }`.
    pub frames: HashMap<FnId, StructType<'ctx>>,
    /// Each vtable: a constant array of its methods' addresses (SPEC F.12).
    pub vtables: Vec<GlobalValue<'ctx>>,
    /// The program uses `par`, so threads may add to the cycle count at
    /// once (see `func.rs`).
    pub threads: bool,
    /// Whether blocks add to the cycle count: not on Linux, where the
    /// clock is real.
    pub counts_cycles: bool,
    /// What the program is for: a loop step's tick depends on it.
    pub target: Target,
    /// Debug information, in debug builds (see `dwarf.rs`).
    pub dwarf: Option<dwarf::Dwarf<'ctx>>,
}

impl<'ctx> Codegen<'ctx, '_> {
    /// Each vtable, as a constant array of function addresses.
    /// Each vtable: the header `Box<dyn Trait>` drops with (`boxed.rs`),
    /// then the methods in the trait's order.
    fn declare_vtables(&mut self) -> R<()> {
        for i in 0..self.air.vtables.len() {
            let v = &self.air.vtables[i];
            let (t, methods) = (v.ty.clone(), v.methods.clone());
            let mut ptrs = self.vtable_header(&t)?.to_vec();
            ptrs.extend(
                methods
                    .iter()
                    .map(|f| self.fns[f.0 as usize].as_global_value().as_pointer_value()),
            );
            let init = self.ptr().const_array(&ptrs);
            let g = self
                .module
                .add_global(init.get_type(), None, &format!("aether.vtable.{i}"));
            g.set_initializer(&init);
            g.set_constant(true);
            g.set_linkage(Linkage::Private);
            self.vtables.push(g);
        }
        Ok(())
    }

    fn declare_functions(&mut self) {
        let zeroext = self
            .ctx
            .create_enum_attribute(Attribute::get_named_enum_kind_id("zeroext"), 0);
        for f in &self.air.functions {
            if f.frame.is_some() {
                // `poll(frame) -> i8`: 0 returned, 1 suspended, 2 raised.
                let t = self.ctx.i8_type().fn_type(&[self.ptr().into()], false);
                let fv = self.module.add_function(&f.name, t, None);
                fv.add_attribute(AttributeLoc::Return, zeroext);
                self.fns.push(fv);
                continue;
            }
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

    /// Names a struct for each async function's frame, then gives each its
    /// fields: a frame can hold the frames of the calls it awaits, in any
    /// order. The front end rejects async functions that await themselves
    /// (`E0210`), so no frame contains itself.
    fn frame_types(&mut self) -> R<()> {
        for (i, f) in self.air.functions.iter().enumerate() {
            if f.frame.is_some() {
                let st = self.ctx.opaque_struct_type(&format!("frame.{}", f.name));
                self.frames.insert(FnId(i as u32), st);
            }
        }
        let mut done = std::collections::HashSet::new();
        for i in 0..self.air.functions.len() {
            self.frame_body(FnId(i as u32), &mut Vec::new(), &mut done)?;
        }
        Ok(())
    }

    fn frame_body(
        &mut self,
        id: FnId,
        path: &mut Vec<FnId>,
        done: &mut std::collections::HashSet<FnId>,
    ) -> R<()> {
        let f = self.air.function(id);
        let Some(frame) = &f.frame else { return Ok(()) };
        if done.contains(&id) {
            return Ok(());
        }
        if path.contains(&id) {
            return Err(CgError(format!(
                "internal error: the frame of `{}` contains itself",
                f.name
            )));
        }
        path.push(id);
        // The frames it holds get their fields first, so they have a size.
        for l in &frame.locals {
            if let Ty::Frame(g) = &f.local(*l).ty {
                self.frame_body(*g, path, done)?;
            }
        }
        path.pop();
        let mut fields: Vec<BasicTypeEnum> = vec![self.ctx.i32_type().into()];
        fields.extend(frame.locals.iter().map(|l| self.llty(&f.local(*l).ty)));
        self.frames[&id].set_body(&fields, false);
        done.insert(id);
        Ok(())
    }

    /// Where local `l` of async function `id` is in its frame: the field
    /// index, after the state.
    pub fn frame_field(&self, id: FnId, l: Local) -> Option<u32> {
        let frame = self.air.function(id).frame.as_ref()?;
        frame.locals.iter().position(|x| *x == l).map(|i| i as u32 + 1)
    }

    /// The runtime's cycle count, `aether_rt_cycles` (see `func.rs`).
    pub fn cycles(&self) -> PointerValue<'ctx> {
        let g = self.module.get_global(RT_CYCLES).unwrap_or_else(|| {
            let g = self.module.add_global(self.ctx.i64_type(), None, RT_CYCLES);
            g.set_linkage(Linkage::External);
            g
        });
        g.as_pointer_value()
    }

    /// A runtime function, declared on first use (see [`RUNTIME`]).
    pub fn runtime(&self, name: &str) -> FunctionValue<'ctx> {
        if let Some(f) = self.module.get_function(name) {
            return f;
        }
        let (_, sig) = RUNTIME
            .iter()
            .find(|(n, _)| *n == name)
            .unwrap_or_else(|| unreachable!("no runtime function `{name}`"));
        let ty = |c: char| -> BasicMetadataTypeEnum<'ctx> {
            match c {
                'p' => self.ptr().into(),
                'b' => self.ctx.i8_type().into(),
                'h' => self.ctx.i16_type().into(),
                'i' => self.ctx.i32_type().into(),
                'l' => self.ctx.i64_type().into(),
                'f' => self.ctx.f32_type().into(),
                'd' => self.ctx.f64_type().into(),
                _ => unreachable!("signature `{sig}`"),
            }
        };
        let mut chars = sig.chars();
        let ret = chars.next().unwrap();
        let params: Vec<BasicMetadataTypeEnum> = chars.clone().map(ty).collect();
        let t = match ret {
            'v' => self.ctx.void_type().fn_type(&params, false),
            'p' => self.ptr().fn_type(&params, false),
            c => match ty(c) {
                BasicMetadataTypeEnum::IntType(t) => t.fn_type(&params, false),
                _ => unreachable!("signature `{sig}`"),
            },
        };
        let f = self.module.add_function(name, t, Some(Linkage::External));
        // Rust expects small integers widened by the caller.
        let zeroext = self
            .ctx
            .create_enum_attribute(Attribute::get_named_enum_kind_id("zeroext"), 0);
        for (i, c) in chars.enumerate() {
            if matches!(c, 'b' | 'h') {
                f.add_attribute(AttributeLoc::Param(i as u32), zeroext);
            }
        }
        if matches!(ret, 'b' | 'h') {
            f.add_attribute(AttributeLoc::Return, zeroext);
        }
        f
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
