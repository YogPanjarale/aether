//! Linking: the program's object file and the runtime library.
//!
//! Native Linux programs, and every program from a release, link
//! statically against musl with `ld.lld`: the C library and its start-up
//! files come from Rust's musl target, or from the release
//! (DISTRIBUTION.md), so no C compiler or glibc files are needed and the
//! program runs on any x86-64 Linux. A simulator runtime built for the
//! host during development links against the system's C library through
//! `cc -fuse-ld=lld`, as before. `lld` comes from the LLVM install
//! (DEVELOPING.md).

use std::ffi::OsString;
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

/// The Rust target the musl runtimes are built for.
pub const MUSL_RUST_TARGET: &str = "x86_64-unknown-linux-musl";

/// Whether `runtime` was built for musl: by `cargo build-os`, or for a
/// release, whose runtimes all are.
fn is_musl(runtime: &Path) -> bool {
    runtime.components().any(|c| c.as_os_str() == MUSL_RUST_TARGET)
        || runtime
            .parent()
            .and_then(Path::parent)
            .is_some_and(|d| d.ends_with("lib/aether"))
}

/// Where musl's `libc.a`, `libunwind.a` and start-up files are: in a
/// release, `lib/aether/musl/`; otherwise `AETHER_MUSL_DIR`, or Rust's
/// musl target (`rustup target add x86_64-unknown-linux-musl`).
fn musl_dir() -> Result<PathBuf, backend::Error> {
    if let Some(p) = bundled("musl", "libc.a") {
        return Ok(p.parent().unwrap().to_path_buf());
    }
    if let Some(p) = std::env::var_os("AETHER_MUSL_DIR") {
        return Ok(PathBuf::from(p));
    }
    // The toolchain `aether` was built with (rustup names it while
    // building), since `rustc` outside the repository may be another.
    let mut rustc = Command::new("rustc");
    if let Some(t) = option_env!("RUSTUP_TOOLCHAIN") {
        rustc.arg(format!("+{t}"));
    }
    let sysroot = rustc
        .args(["--print", "sysroot"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()));
    let dir = sysroot.map(|s| s.join(format!("lib/rustlib/{MUSL_RUST_TARGET}/lib/self-contained")));
    match dir {
        Some(d) if d.join("libc.a").is_file() => Ok(d),
        _ => Err(backend::Error::new(format!(
            "can't find musl's C library: run `rustup target add {MUSL_RUST_TARGET}`, \
             or set `AETHER_MUSL_DIR` to a folder with `libc.a` and the `crt` files"
        ))),
    }
}

/// Runs lld as `tool` (`ld.lld`, `lld-link` or `wasm-ld`) with `args`.
/// `var` names a linker to use instead. Without one, a compiler built
/// with `bundled-lld` links in its own process, and otherwise `tool` is
/// looked up on `PATH`.
fn lld(tool: &str, var: &str, args: Vec<OsString>, out: &Path) -> Result<(), backend::Error> {
    let external = std::env::var_os(var);
    #[cfg(all(feature = "bundled-lld", unix))]
    if external.is_none() {
        return builtin::run(tool, &args).map_err(|text| link_failed(out, &text));
    }
    let mut cmd = Command::new(external.unwrap_or_else(|| tool.into()));
    cmd.args(args);
    run_linker(cmd, tool, out)
}

fn link_failed(out: &Path, text: &str) -> backend::Error {
    backend::Error::new(format!(
        "linking `{}` failed:\n{}",
        out.display(),
        text.trim_end()
    ))
}

/// lld in the compiler's process (`src/lld.cpp`).
#[cfg(all(feature = "bundled-lld", unix))]
mod builtin {
    use std::ffi::{CStr, CString, OsString, c_char, c_int};
    use std::os::unix::ffi::OsStrExt;
    use std::sync::Mutex;

    unsafe extern "C" {
        fn aether_lld(argc: c_int, argv: *const *const c_char, messages: *mut *mut c_char) -> c_int;
        fn aether_lld_free(p: *mut c_char);
    }

    /// lld keeps global state, so one link at a time (tests link from
    /// several threads).
    static LOCK: Mutex<()> = Mutex::new(());

    pub fn run(tool: &str, args: &[OsString]) -> Result<(), String> {
        let argv: Vec<CString> = std::iter::once(CString::new(tool).unwrap())
            .chain(
                args.iter()
                    .map(|a| CString::new(a.as_bytes()).expect("no NUL in a path")),
            )
            .collect();
        let ptrs: Vec<*const c_char> = argv.iter().map(|a| a.as_ptr()).collect();
        let mut messages = std::ptr::null_mut();
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: `ptrs` holds `argv.len()` valid C strings that outlive
        // the call, and `messages` is written by `aether_lld` and freed
        // here with its own free function.
        let (code, text) = unsafe {
            let code = aether_lld(ptrs.len() as c_int, ptrs.as_ptr(), &mut messages);
            let text = if messages.is_null() {
                String::new()
            } else {
                let t = CStr::from_ptr(messages).to_string_lossy().into_owned();
                aether_lld_free(messages);
                t
            };
            (code, text)
        };
        if code == 0 { Ok(()) } else { Err(text) }
    }
}

/// Links `objects` and a musl runtime into a static executable.
fn link_musl(objects: &[PathBuf], runtime: &Path, out: &Path) -> Result<(), backend::Error> {
    let m = musl_dir()?;
    let mut args: Vec<OsString> = ["-static", "--eh-frame-hdr", "--gc-sections", "-z", "noexecstack"]
        .map(OsString::from)
        .to_vec();
    args.extend(["crt1.o", "crti.o", "crtbegin.o"].map(|f| m.join(f).into()));
    args.extend(objects.iter().map(|o| o.into()));
    args.push(runtime.into());
    args.extend(["libunwind.a", "libc.a", "crtend.o", "crtn.o"].map(|f| m.join(f).into()));
    args.extend(["-o".into(), out.into()]);
    lld("ld.lld", "AETHER_LLD", args, out)
}

/// Runs a linker, turning a failure into an error that shows its output.
fn run_linker(mut cmd: Command, name: &str, out: &Path) -> Result<(), backend::Error> {
    let output = cmd
        .output()
        .map_err(|e| backend::Error::new(format!("cannot run the linker `{name}`: {e}")))?;
    if !output.status.success() {
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return Err(link_failed(out, &text));
    }
    Ok(())
}

/// Links object files and the runtime into the executable `out`.
pub fn link(objects: &[PathBuf], runtime: &Path, out: &Path) -> Result<(), backend::Error> {
    if is_musl(runtime) {
        return link_musl(objects, runtime, out);
    }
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
    let mut args: Vec<OsString> = vec![
        "/nologo".into(),
        "/subsystem:console".into(),
        format!("/out:{}", out.display()).into(),
        format!("/libpath:{}", libs.display()).into(),
    ];
    args.extend(objects.iter().map(|o| o.into()));
    args.push(runtime.into());
    args.extend(WINDOWS_LIBS.iter().map(OsString::from));
    lld("lld-link", "AETHER_LLD_LINK", args, out)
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
pub const OS_RUST_TARGET: &str = MUSL_RUST_TARGET;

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
    let mut args: Vec<OsString> = Vec::new();
    if strip {
        args.push("--strip-all".into());
    }
    args.push("--no-entry".into());
    args.extend(exports.iter().map(|e| format!("--export={e}").into()));
    args.push("--gc-sections".into());
    args.extend(objects.iter().map(|o| o.into()));
    args.extend([runtime.into(), "-o".into(), out.into()]);
    lld("wasm-ld", "AETHER_WASM_LD", args, out)
}

/// Links object files and the RP2040 runtime into the ELF file `out`, with
/// the runtime's linker script, through `ld.lld`.
pub fn link_rp2040(objects: &[PathBuf], runtime: &Path, out: &Path) -> Result<(), backend::Error> {
    let script = out.with_extension("ld");
    std::fs::write(&script, RP2040_SCRIPT)
        .map_err(|e| backend::Error::new(format!("cannot write `{}`: {e}", script.display())))?;
    let mut args: Vec<OsString> = vec!["-T".into(), script.clone().into(), "--gc-sections".into()];
    args.extend(objects.iter().map(|o| o.into()));
    args.extend([runtime.into(), "-o".into(), out.into()]);
    let r = lld("ld.lld", "AETHER_LLD", args, out);
    let _ = std::fs::remove_file(&script);
    r
}
