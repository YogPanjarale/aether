//! Linking: the program's object file and the runtime library, through
//! `cc -fuse-ld=lld`.
//!
//! On the simulator the runtime uses Rust's `std`, so the executable
//! links against the C library, and `cc` knows where it and the C
//! start-up files are. `lld` comes from the LLVM install (DEVELOPING.md).

use std::path::{Path, PathBuf};
use std::process::Command;

use aether_air::backend;

/// The file name of the runtime's static library.
pub const RUNTIME_LIB: &str = "libaether_rt.a";

/// Where the runtime library is: `AETHER_RT_LIB` if set, otherwise next
/// to the running `aether` binary, as `cargo build` leaves it.
pub fn runtime_library() -> Result<PathBuf, backend::Error> {
    if let Some(p) = std::env::var_os("AETHER_RT_LIB") {
        let p = PathBuf::from(p);
        return if p.is_file() {
            Ok(p)
        } else {
            Err(backend::Error::new(format!(
                "`AETHER_RT_LIB` names `{}`, which doesn't exist",
                p.display()
            )))
        };
    }
    let exe = std::env::current_exe().ok();
    // `target/debug/aether` or `target/debug/deps/<test>`.
    let dirs = exe
        .iter()
        .flat_map(|e| e.ancestors().skip(1).take(2))
        .map(Path::to_path_buf);
    for dir in dirs {
        let p = dir.join(RUNTIME_LIB);
        if p.is_file() {
            return Ok(p);
        }
    }
    Err(backend::Error::new(format!(
        "can't find the runtime library `{RUNTIME_LIB}`: build it with `cargo build -p aether_rt`, \
         or set `AETHER_RT_LIB` to its path"
    )))
}

/// Links object files and the runtime into the executable `out`.
pub fn link(objects: &[PathBuf], runtime: &Path, out: &Path) -> Result<(), backend::Error> {
    let mut cmd = Command::new(std::env::var_os("AETHER_CC").unwrap_or_else(|| "cc".into()));
    cmd.arg("-fuse-ld=lld").args(objects).arg(runtime);
    // What Rust's `std` needs from the system on Linux.
    cmd.args(["-lpthread", "-ldl", "-lm", "-lc"]).arg("-o").arg(out);
    let output = cmd
        .output()
        .map_err(|e| backend::Error::new(format!("cannot run the linker `cc`: {e}")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(backend::Error::new(format!(
            "linking `{}` failed:\n{}",
            out.display(),
            stderr.trim_end()
        )));
    }
    Ok(())
}
