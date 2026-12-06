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
}

impl Target {
    pub fn name(self) -> &'static str {
        match self {
            Target::SimSat => "simsat",
            Target::Wasm32 => "wasm32",
            Target::Host => "host",
        }
    }

    /// The machine code runs on: the simulator is a host program.
    pub fn is_host_machine(self) -> bool {
        matches!(self, Target::SimSat | Target::Host)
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
    /// Each function's stack frame in bytes, where the backend knows it.
    /// The memory report's stack line comes from these (SPEC 12.4).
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
