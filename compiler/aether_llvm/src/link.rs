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

/// A runtime in an installed release (DISTRIBUTION.md):
/// `<bin>/../lib/aether/<name>/<file>`, beside the running `aether`.
/// Looked for first, so an unpacked archive needs no Cargo build folder.
fn bundled(name: &str, file: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let p = exe.parent()?.parent()?.join("lib/aether").join(name).join(file);
    p.is_file().then_some(p)
}

/// The folder a release keeps a Rust target's runtime in.
pub fn bundle_name(rust_target: &str) -> &'static str {
    match rust_target {
        t if t.contains("windows") => "windows-x86_64",
        t if t.starts_with("wasm32") => "wasm32",
        t if t.starts_with("thumbv6m") => "rp2040",
        _ => "linux-x86_64",
    }
}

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
    if let Some(p) = bundled("sim", RUNTIME_LIB) {
        return Ok(p);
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

/// The RP2040 runtime's linker script, from `runtime/aether_rt`.
pub const RP2040_SCRIPT: &str = include_str!("../../../runtime/aether_rt/rp2040.ld");

/// The Rust target the RP2040 runtime is built for.
pub const RP2040_RUST_TARGET: &str = "thumbv6m-none-eabi";

/// Where the RP2040 runtime library is: `AETHER_RT_RP2040_LIB` if set,
/// otherwise where `cargo build` leaves it for the RP2040 target, under the
/// directory the running `aether` was built into.
pub fn rp2040_runtime_library() -> Result<PathBuf, backend::Error> {
    cross_runtime_library(
        "AETHER_RT_RP2040_LIB",
        RP2040_RUST_TARGET,
        "RP2040",
        "cargo build-rp2040",
        false,
    )
}

/// The Rust target the Windows runtime is built for (WINDOWS.md).
pub const WINDOWS_RUST_TARGET: &str = "x86_64-pc-windows-msvc";

/// Where the runtime for Windows programs is: `AETHER_RT_WINDOWS_LIB` if
/// set, otherwise where `cargo build-windows` leaves it.
pub fn windows_runtime_library(release: bool) -> Result<PathBuf, backend::Error> {
    cross_runtime_library(
        "AETHER_RT_WINDOWS_LIB",
        WINDOWS_RUST_TARGET,
        "Windows",
        "cargo build-windows",
        release,
    )
}

/// What the Windows runtime needs from the system, as `rustc
/// --print native-static-libs` lists it, and the C runtime.
const WINDOWS_LIBS: &[&str] = &[
    "kernel32.lib",
    "ntdll.lib",
    "userenv.lib",
    "ws2_32.lib",
    "dbghelp.lib",
    "synchronization.lib",
    "msvcrt.lib",
    "ucrt.lib",
    "vcruntime.lib",
];

/// The folders holding Microsoft's libraries (the C runtime from Visual
/// Studio's build tools, and the Windows SDK's), seen from WSL through
/// `/mnt/c`. `AETHER_WINDOWS_LIBS` names one folder holding them all
/// instead.
fn windows_lib_dirs() -> Result<Vec<PathBuf>, backend::Error> {
    if let Some(d) = std::env::var_os("AETHER_WINDOWS_LIBS") {
        return Ok(vec![PathBuf::from(d)]);
    }
    let newest = |dir: PathBuf| -> Option<PathBuf> {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).collect();
        entries.sort();
        entries.pop()
    };
    let mut dirs = Vec::new();
    for root in [
        "/mnt/c/Program Files/Microsoft Visual Studio",
        "/mnt/c/Program Files (x86)/Microsoft Visual Studio",
    ] {
        // `<year>/<edition>/VC/Tools/MSVC/<version>/lib/x64`.
        let Ok(years) = std::fs::read_dir(root) else {
            continue;
        };
        for year in years.flatten() {
            let Ok(editions) = std::fs::read_dir(year.path()) else {
                continue;
            };
            for edition in editions.flatten() {
                if let Some(v) = newest(edition.path().join("VC/Tools/MSVC")) {
                    let lib = v.join("lib/x64");
                    if lib.is_dir() && dirs.is_empty() {
                        dirs.push(lib);
                    }
                }
            }
        }
    }
    let msvc_found = !dirs.is_empty();
    if let Some(sdk) = newest(PathBuf::from("/mnt/c/Program Files (x86)/Windows Kits/10/Lib")) {
        dirs.push(sdk.join("um/x64"));
        dirs.push(sdk.join("ucrt/x64"));
    }
    if !msvc_found || dirs.len() < 3 {
        return Err(backend::Error::new(
            "can't find Microsoft's libraries for linking a Windows program: install Visual Studio's build \
             tools with the Windows SDK, or set `AETHER_WINDOWS_LIBS` to a folder holding them",
        ));
    }
    Ok(dirs)
}

/// One folder of links to Microsoft's libraries, by lower-case name:
/// their files are named `kernel32.Lib` and `WS2_32.Lib`, and on Linux
/// `lld-link` matches names exactly. Kept next to `runtime`.
#[cfg(unix)]
fn windows_lib_links(runtime: &Path) -> Result<PathBuf, backend::Error> {
    let links = runtime.parent().unwrap_or(Path::new(".")).join("windows-libs");
    let fail = |e: std::io::Error| {
        backend::Error::new(format!(
            "cannot link Microsoft's libraries into `{}`: {e}",
            links.display()
        ))
    };
    std::fs::create_dir_all(&links).map_err(fail)?;
    for dir in windows_lib_dirs()? {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let link = links.join(e.file_name().to_string_lossy().to_lowercase());
            if std::fs::symlink_metadata(&link).is_err() {
                std::os::unix::fs::symlink(e.path(), &link).map_err(fail)?;
            }
        }
    }
    Ok(links)
}

/// Links object files and the Windows runtime into `out`, a `.exe`, with
/// `lld-link` (`AETHER_LLD_LINK` to use another).
#[cfg(unix)]
pub fn link_windows(objects: &[PathBuf], runtime: &Path, out: &Path) -> Result<(), backend::Error> {
    let libs = windows_lib_links(runtime)?;
    let mut cmd = Command::new(std::env::var_os("AETHER_LLD_LINK").unwrap_or_else(|| "lld-link".into()));
    cmd.args(["/nologo", "/subsystem:console"])
        .arg(format!("/out:{}", out.display()))
        .arg(format!("/libpath:{}", libs.display()))
        .args(objects)
        .arg(runtime)
        .args(WINDOWS_LIBS);
    let output = cmd
        .output()
        .map_err(|e| backend::Error::new(format!("cannot run the linker `lld-link`: {e}")))?;
    if !output.status.success() {
        let text = std::format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return Err(backend::Error::new(format!(
            "linking `{}` failed:\n{}",
            out.display(),
            text.trim_end()
        )));
    }
    Ok(())
}

/// The compiler running on Windows itself comes in sitting W4.
#[cfg(not(unix))]
pub fn link_windows(_: &[PathBuf], _: &Path, _: &Path) -> Result<(), backend::Error> {
    Err(backend::Error::new(
        "building for Windows from Windows comes later (WINDOWS.md, W4)",
    ))
}

/// The Rust target the operating-system runtime is built for: this
/// machine's, named so that its build stays apart from the simulator's.
pub const OS_RUST_TARGET: &str = "x86_64-unknown-linux-gnu";

/// Where the runtime for native programs is: `AETHER_RT_OS_LIB` if set,
/// otherwise where `cargo build-os` leaves it. A release build prefers the
/// runtime's release build (`cargo build-os --release`): runtime calls,
/// such as a map's inserts, take about half the time in it.
pub fn os_runtime_library(release: bool) -> Result<PathBuf, backend::Error> {
    cross_runtime_library(
        "AETHER_RT_OS_LIB",
        OS_RUST_TARGET,
        "native",
        "cargo build-os",
        release,
    )
}

/// The Rust target the browser runtime is built for.
pub const WASM_RUST_TARGET: &str = "wasm32-unknown-unknown";

/// Where the browser runtime library is: `AETHER_RT_WASM_LIB` if set,
/// otherwise where `cargo build-browser` leaves it. A release build
/// prefers the runtime's release build, which is much smaller.
pub fn wasm_runtime_library(release: bool) -> Result<PathBuf, backend::Error> {
    cross_runtime_library(
        "AETHER_RT_WASM_LIB",
        WASM_RUST_TARGET,
        "browser",
        "cargo build-browser",
        release,
    )
}

/// A runtime library built for another Rust target: `var` if set,
/// otherwise in the target directory beside the running `aether` binary.
fn cross_runtime_library(
    var: &str,
    rust_target: &str,
    what: &str,
    build: &str,
    release_first: bool,
) -> Result<PathBuf, backend::Error> {
    if let Some(p) = std::env::var_os(var) {
        let p = PathBuf::from(p);
        return if p.is_file() {
            Ok(p)
        } else {
            Err(backend::Error::new(format!(
                "`{var}` names `{}`, which doesn't exist",
                p.display()
            )))
        };
    }
    // Windows names a static library `aether_rt.lib`.
    let lib = if rust_target.contains("windows") {
        "aether_rt.lib"
    } else {
        RUNTIME_LIB
    };
    if let Some(p) = bundled(bundle_name(rust_target), lib) {
        return Ok(p);
    }
    let exe = std::env::current_exe().ok();
    // `target/debug/aether` or `target/debug/deps/<test>`: the target
    // directory is two or three levels up.
    let roots = exe.iter().flat_map(|e| e.ancestors().skip(2).take(2));
    let modified = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    for root in roots {
        let [release, debug] =
            ["release", "debug"].map(|profile| root.join(rust_target).join(profile).join(lib));
        let (release, debug) = (
            release.is_file().then_some(release),
            debug.is_file().then_some(debug),
        );
        let p = match (release, debug) {
            // With both, a release build is used only if it's at least as
            // new as the debug one: an older one may be out of date with
            // the compiler.
            (Some(r), Some(d)) => {
                if release_first && modified(&r) >= modified(&d) {
                    r
                } else {
                    d
                }
            }
            (Some(p), None) | (None, Some(p)) => p,
            (None, None) => continue,
        };
        return Ok(p);
    }
    Err(backend::Error::new(format!(
        "can't find the {what} runtime library: build it with `{build}` \
         (in the repository), or set `{var}` to its path"
    )))
}

/// Links object files and the browser runtime into the WebAssembly module
/// `out`, through `wasm-ld`. The module exports the program's `main`, the
/// runtime's `aether_step` and its memory, and imports `aether.now` and
/// `aether.write` from the loader. `strip` drops names and debug
/// information, for release builds.
pub fn link_wasm(
    objects: &[PathBuf],
    runtime: &Path,
    out: &Path,
    strip: bool,
    exports: &[&str],
) -> Result<(), backend::Error> {
    let mut cmd = Command::new(std::env::var_os("AETHER_WASM_LD").unwrap_or_else(|| "wasm-ld".into()));
    if strip {
        cmd.arg("--strip-all");
    }
    cmd.arg("--no-entry");
    for e in exports {
        cmd.arg(format!("--export={e}"));
    }
    cmd.arg("--gc-sections")
        .args(objects)
        .arg(runtime)
        .arg("-o")
        .arg(out);
    let output = cmd
        .output()
        .map_err(|e| backend::Error::new(format!("cannot run the linker `wasm-ld`: {e}")))?;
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

/// Links object files and the RP2040 runtime into the ELF file `out`, with
/// the runtime's linker script, through `ld.lld`.
pub fn link_rp2040(objects: &[PathBuf], runtime: &Path, out: &Path) -> Result<(), backend::Error> {
    let script = out.with_extension("ld");
    std::fs::write(&script, RP2040_SCRIPT)
        .map_err(|e| backend::Error::new(format!("cannot write `{}`: {e}", script.display())))?;
    let mut cmd = Command::new(std::env::var_os("AETHER_LLD").unwrap_or_else(|| "ld.lld".into()));
    cmd.arg("-T")
        .arg(&script)
        .arg("--gc-sections")
        .args(objects)
        .arg(runtime)
        .arg("-o")
        .arg(out);
    let output = cmd
        .output()
        .map_err(|e| backend::Error::new(format!("cannot run the linker `ld.lld`: {e}")))?;
    let _ = std::fs::remove_file(&script);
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
