//! Sitting 1 spike: can we go from Rust, through LLVM, to a native binary?
//!
//! [`build`] makes an LLVM module by hand with `inkwell`:
//!
//! ```c
//! int puts(const char *);
//! int main(void) { puts("hello from aether"); return 0; }
//! ```
//!
//! verifies it, writes the textual IR (`hello.ll`) and an object file
//! (`hello.o`) for the host, then links `hello` with lld. The real backend
//! (sittings 29–37) lowers AIR the same way.
//!
//! Linking goes through `cc -fuse-ld=lld` rather than `ld.lld` alone: the
//! object calls `puts` from the C library, and `cc` knows where the C start-up
//! files and libc live. The Aether runtime replaces libc for the simulator and
//! embedded targets, where `ld.lld` will be called directly.

use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::Command;

use inkwell::context::Context;
use inkwell::targets::{CodeModel, FileType, InitializationConfig, RelocMode, Target, TargetMachine};
use inkwell::{AddressSpace, OptimizationLevel};

pub const MESSAGE: &str = "hello from aether";

/// Files produced by [`build`].
pub struct Built {
    pub ir: PathBuf,
    pub object: PathBuf,
    pub executable: PathBuf,
}

/// Emits, verifies, compiles and links the hello program into `out_dir`.
pub fn build(out_dir: &Path) -> Result<Built, Box<dyn Error>> {
    std::fs::create_dir_all(out_dir)?;
    let ir = out_dir.join("hello.ll");
    let object = out_dir.join("hello.o");
    let executable = out_dir.join("hello");

    // Target set-up: the host, position-independent (Ubuntu links PIE by default).
    Target::initialize_native(&InitializationConfig::default())?;
    let triple = TargetMachine::get_default_triple();
    let target = Target::from_triple(&triple).map_err(|e| e.to_string())?;
    let machine = target
        .create_target_machine(
            &triple,
            "generic",
            "",
            OptimizationLevel::Default,
            RelocMode::PIC,
            CodeModel::Default,
        )
        .ok_or("LLVM could not create a target machine for the host")?;

    // The module.
    let context = Context::create();
    let module = context.create_module("hello");
    module.set_triple(&triple);
    module.set_data_layout(&machine.get_target_data().get_data_layout());

    let i32_type = context.i32_type();
    let ptr_type = context.ptr_type(AddressSpace::default());
    let puts = module.add_function("puts", i32_type.fn_type(&[ptr_type.into()], false), None);
    let main = module.add_function("main", i32_type.fn_type(&[], false), None);

    let builder = context.create_builder();
    builder.position_at_end(context.append_basic_block(main, "entry"));
    let text = builder.build_global_string_ptr(MESSAGE, "message")?;
    builder.build_call(puts, &[text.as_pointer_value().into()], "")?;
    builder.build_return(Some(&i32_type.const_zero()))?;

    module.verify().map_err(|e| format!("invalid LLVM module: {e}"))?;
    module.print_to_file(&ir).map_err(|e| e.to_string())?;
    machine
        .write_to_file(&module, FileType::Object, &object)
        .map_err(|e| e.to_string())?;

    // Link.
    let status = Command::new("cc")
        .arg("-fuse-ld=lld")
        .arg(&object)
        .arg("-o")
        .arg(&executable)
        .status()
        .map_err(|e| format!("cannot run `cc`: {e}"))?;
    if !status.success() {
        return Err(format!("linking failed: `cc -fuse-ld=lld` exited with {status}").into());
    }

    Ok(Built {
        ir,
        object,
        executable,
    })
}
