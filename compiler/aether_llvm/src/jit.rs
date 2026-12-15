//! Running a simulator program in LLVM's JIT (`aether sim --jit`): the
//! module is compiled in memory and run in the compiler's own process, with
//! the simulator's runtime loaded as a shared library, so nothing is written
//! or linked but that library, once.

use std::path::{Path, PathBuf};

use aether_air::Module;
use aether_air::backend::{self, OptLevel, Target};
use inkwell::OptimizationLevel;
use inkwell::context::Context;
use inkwell::targets::FileType;

use crate::{by_function, frame_sizes, machine, optimised, stack};

/// The stack sizes `aether build` would measure, for the `E0501` check
/// before the program runs.
pub struct Measured {
    pub stacks: Vec<(aether_air::FnId, u64)>,
    pub frames: Vec<(aether_air::FnId, u64)>,
}

/// Compiles `air` for the simulator, measures its stacks, and if `check`
/// accepts them runs its `main` in the JIT with `args` (the first is the
/// program's name). The program's exit code, or `None` if `check` said no.
/// The runtime's global state lives in the shared library, so a process
/// runs one program.
pub fn run(
    air: &Module,
    opt: OptLevel,
    args: &[&str],
    check: impl FnOnce(&Measured) -> bool,
) -> Result<Option<i32>, backend::Error> {
    let context = Context::create();
    let machine = machine(Target::SimSat, opt)?;
    let module = optimised(&context, air, &machine, "main", opt, Target::SimSat)?;
    let deepest = stack::measure(&context, &module, &stack::scoped(air), || {
        machine
            .write_to_memory_buffer(&module, FileType::Object)
            .map(drop)
            .map_err(|e| backend::Error::new(format!("LLVM couldn't compile the program: {e}")))
    })?;
    // The JIT compiles it again; it needn't report the frames again.
    for f in module.get_functions() {
        f.remove_string_attribute(inkwell::attributes::AttributeLoc::Function, "warn-stack-size");
    }
    let measured = Measured {
        stacks: by_function(air, &deepest),
        frames: frame_sizes(air, &module, &machine),
    };
    if !check(&measured) {
        return Ok(None);
    }
    if air.systems.is_empty() {
        return Err(backend::Error::new("nothing to run: the program has no `system`"));
    }
    let runtime = runtime_library()?;
    inkwell::support::load_library_permanently(&runtime)
        .map_err(|e| backend::Error::new(format!("can't load the runtime `{}`: {e:?}", runtime.display())))?;
    let level = match opt {
        OptLevel::Debug => OptimizationLevel::None,
        OptLevel::Release => OptimizationLevel::Default,
    };
    let ee = module
        .create_jit_execution_engine(level)
        .map_err(|e| backend::Error::new(format!("LLVM's JIT didn't start: {e}")))?;
    let main = module
        .get_function("main")
        .ok_or_else(|| backend::Error::new("the program has no `main`"))?;
    // SAFETY: `main` is the program's entry point, `int main(int, char**)`,
    // which the runtime it calls into was built for.
    let code = unsafe { ee.run_function_as_main(main, args) };
    Ok(Some(code))
}

/// The simulator's runtime as a shared library, for the JIT: linked from
/// the static library `aether build` uses (position-independent on x86-64
/// Linux), next to it, again whenever the static library is newer.
pub fn runtime_library() -> Result<PathBuf, backend::Error> {
    let lib = crate::runtime_library()?;
    let shared = lib.with_file_name("libaether_rt_jit.so");
    if newer_or_same(&shared, &lib) {
        return Ok(shared);
    }
    // Linked under a name of its own, then renamed, so two compilers
    // doing this at once never load half a file.
    let partial = lib.with_file_name(format!("libaether_rt_jit.so.{}", std::process::id()));
    let cc = std::env::var_os("AETHER_CC").unwrap_or_else(|| "cc".into());
    let out = std::process::Command::new(&cc)
        .arg("-shared")
        .arg("-o")
        .arg(&partial)
        .arg("-Wl,--whole-archive")
        .arg(&lib)
        .arg("-Wl,--no-whole-archive")
        .args(["-lm", "-lpthread", "-ldl"])
        .output()
        .map_err(|e| backend::Error::new(format!("can't run `{}`: {e}", cc.to_string_lossy())))?;
    if !out.status.success() {
        let _ = std::fs::remove_file(&partial);
        return Err(backend::Error::new(format!(
            "linking the runtime for the JIT failed:\n{}",
            String::from_utf8_lossy(&out.stderr)
        )));
    }
    std::fs::rename(&partial, &shared)
        .map_err(|e| backend::Error::new(format!("cannot write `{}`: {e}", shared.display())))?;
    Ok(shared)
}

/// Whether `a` exists and was modified no earlier than `b`.
fn newer_or_same(a: &Path, b: &Path) -> bool {
    let time = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    matches!((time(a), time(b)), (Some(x), Some(y)) if x >= y)
}
