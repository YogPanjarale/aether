//! The interface every backend implements.
//!
//! A backend turns a whole [`Module`] into object files for one target. It
//! is kept small on purpose, as rustc does with `rustc_codegen_ssa`: the
//! LLVM backend (sittings 29 onwards) implements it first, and a Cranelift
//! backend for fast debug builds can be added later without touching
//! lowering.
//!
//! [`build`] is the only way the driver reaches a backend: it validates the
//! module and checks the target before handing it over, so a backend can
//! assume well-formed AIR.

use std::path::{Path, PathBuf};

use crate::{FnId, Module};

/// What a program is built for (`PLAN.md`: one backend, three targets).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// The `SimSat` simulator, running on the host (M1).
    SimSat,
    /// WebAssembly for the browser (M2).
    Wasm32,
    /// A native program for the host OS (M3).
    Host,
    /// A native program for Windows (x86-64, the MSVC ABI), built from
    /// Linux with `aether build --target windows` (WINDOWS.md).
    Windows,
    /// The RP2040 microcontroller (Cortex-M0+), bare metal: the
    /// Shrike-Lite board.
    Rp2040,
}

impl Target {
    pub fn name(self) -> &'static str {
        match self {
            Target::SimSat => "simsat",
            Target::Wasm32 => "wasm32",
            Target::Host => "host",
            Target::Windows => "windows",
            Target::Rp2040 => "rp2040",
        }
    }

    /// The machine code runs on: the simulator is a host program.
    pub fn is_host_machine(self) -> bool {
        matches!(self, Target::SimSat | Target::Host)
    }

    /// What a program for `board` (`SimSat`, `ShrikeLite`) runs on.
    pub fn for_board(board: Option<&str>) -> Target {
        match board {
            Some("ShrikeLite") => Target::Rp2040,
            _ => Target::SimSat,
        }
    }

    /// What a module is built for: WebAssembly for a web page, otherwise
    /// its board's machine.
    pub fn for_module(module: &crate::Module) -> Target {
        if module.browser {
            Target::Wasm32
        } else if module.native {
            Target::Host
        } else {
            Target::for_board(module.board.as_deref())
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum OptLevel {
    /// No optimisation: quick builds, code that's easy to follow.
    #[default]
    Debug,
    Release,
}

/// What a backend is asked to build.
#[derive(Clone, Debug)]
pub struct Request<'a> {
    pub module: &'a Module,
    /// The program's name, for file names: `main` gives `main.o`.
    pub name: &'a str,
    pub target: Target,
    pub opt: OptLevel,
    /// The directory object files go into.
    pub out_dir: &'a Path,
    /// Link an executable, `<out_dir>/<name>`, as well.
    pub link: bool,
}

/// What a backend built.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Output {
    /// The object files, for the linker.
    pub objects: Vec<PathBuf>,
    /// The linked program, when the request asked for one.
    pub executable: Option<PathBuf>,
    /// The stack a call to each function uses, in bytes, where the backend
    /// knows it: the return address, the function's frame, and its deepest
    /// call path. [`task_stacks`] turns these into the memory report's
    /// stack table and `E0501` (SPEC 10.1, 12.4).
    pub stacks: Vec<(FnId, u64)>,
    /// The size of each async function's frame, in bytes (SPEC D.4).
    /// [`task_frames`] gives the async tasks' frames, which are static
    /// memory.
    pub frames: Vec<(FnId, u64)>,
}

/// Why a build failed. Programs that pass `aether check` should never
/// cause one; this reports a missing tool, an I/O problem or a bug.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub message: String,
}

impl Error {
    pub fn new(message: impl Into<String>) -> Error {
        Error {
            message: message.into(),
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

pub trait Backend {
    /// A short name for messages: `llvm`.
    fn name(&self) -> &'static str;

    /// The targets this backend can build for.
    fn targets(&self) -> &[Target];

    /// Builds the module. The module is valid (see [`crate::validate`]) and
    /// the target is one of [`Backend::targets`].
    fn build(&mut self, request: &Request) -> Result<Output, Error>;
}

/// Validates the module, checks the target, then runs the backend.
pub fn build(backend: &mut dyn Backend, request: &Request) -> Result<Output, Error> {
    let problems = crate::validate::module(request.module);
    if let Some(first) = problems.first() {
        let n = problems.len();
        let s = if n == 1 { "" } else { "s" };
        return Err(Error::new(format!(
            "invalid AIR ({n} problem{s}), first: {first}"
        )));
    }
    if !backend.targets().contains(&request.target) {
        return Err(Error::new(format!(
            "the {} backend can't build for `{}`",
            backend.name(),
            request.target.name()
        )));
    }
    backend.build(request)
}

/// One task's stack: the most any of its `owns` setup, its `state`
/// initialisation or its body uses, since they run on the same stack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskStack {
    /// The system's name, without its module: `Obc`.
    pub system: String,
    pub task: String,
    pub bytes: u64,
}

/// Each async task's frame, from a backend's [`Output::frames`]: static
/// memory, which holds the frames of the calls it awaits too.
pub fn task_frames(module: &Module, frames: &[(FnId, u64)]) -> Vec<TaskStack> {
    let mut out = Vec::new();
    for system in &module.systems {
        let short = system.name.rsplit('.').next().unwrap_or(&system.name);
        for task in &system.tasks {
            if let Some((_, bytes)) = frames.iter().find(|(f, _)| *f == task.body) {
                out.push(TaskStack {
                    system: short.to_string(),
                    task: task.name.clone(),
                    bytes: *bytes,
                });
            }
        }
    }
    out
}

/// Each task's stack, from a backend's [`Output::stacks`]. Tasks whose
/// functions the backend didn't measure are left out.
pub fn task_stacks(module: &Module, stacks: &[(FnId, u64)]) -> Vec<TaskStack> {
    let of = |f: FnId| stacks.iter().find(|(g, _)| *g == f).map(|(_, b)| *b);
    let mut out = Vec::new();
    for system in &module.systems {
        let short = system.name.rsplit('.').next().unwrap_or(&system.name);
        for task in &system.tasks {
            let parts = [of(task.setup), of(task.init), of(task.body)];
            if let [Some(a), Some(b), Some(c)] = parts {
                out.push(TaskStack {
                    system: short.to_string(),
                    task: task.name.clone(),
                    bytes: a.max(b).max(c),
                });
            }
        }
    }
    out
}
