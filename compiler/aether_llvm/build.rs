//! With the `bundled-lld` feature, compiles `src/lld.cpp` and links lld's
//! static libraries into the compiler (DISTRIBUTION.md, D2).
//!
//! - `AETHER_LLD_DIR`: lld's CMake build folder, with `lib/liblld*.a` and
//!   `include/` (default `~/.cache/aether-lld/build`).
//! - `AETHER_LLD_SRC`: lld's sources, for its headers (default
//!   `~/.cache/aether-lld/llvm-project-23.1.7.src/lld`).
//! - `LLVM_CONFIG`: LLVM's `llvm-config` (default: the one on `PATH`).
//!
//! DEVELOPING.md says how to build lld's libraries.

use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=src/lld.cpp");
    for v in ["AETHER_LLD_DIR", "AETHER_LLD_SRC", "LLVM_CONFIG", "CXX"] {
        println!("cargo:rerun-if-env-changed={v}");
    }
    if std::env::var_os("CARGO_FEATURE_BUNDLED_LLD").is_none() {
        return;
    }
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let dir = std::env::var_os("AETHER_LLD_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".cache/aether-lld/build"));
    let src = std::env::var_os("AETHER_LLD_SRC")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".cache/aether-lld/llvm-project-23.1.7.src/lld"));
    let llvm_config = std::env::var("LLVM_CONFIG").unwrap_or_else(|_| "llvm-config".into());
    let flags = Command::new(&llvm_config)
        .arg("--cxxflags")
        .output()
        .unwrap_or_else(|e| panic!("can't run `{llvm_config}`: {e}"));
    let flags = String::from_utf8(flags.stdout).unwrap();
    for lib in ["lldCommon", "lldELF", "lldCOFF", "lldMinGW", "lldWasm"] {
        let a = dir.join(format!("lib/lib{lib}.a"));
        assert!(
            a.is_file(),
            "`bundled-lld` needs {}: see DEVELOPING.md",
            a.display()
        );
    }

    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let obj = out.join("lld.o");
    let cxx = std::env::var("CXX").unwrap_or_else(|_| "g++".into());
    let status = Command::new(&cxx)
        .args(flags.split_whitespace())
        .args(["-O2", "-fPIC", "-c", "src/lld.cpp", "-o"])
        .arg(&obj)
        .arg(format!("-I{}", src.join("include").display()))
        .arg(format!("-I{}", dir.join("include").display()))
        .status()
        .unwrap_or_else(|e| panic!("can't run `{cxx}`: {e}"));
    assert!(status.success(), "compiling src/lld.cpp failed");
    let status = Command::new("ar")
        .arg("crs")
        .arg(out.join("libaether_lld.a"))
        .arg(&obj)
        .status()
        .expect("can't run `ar`");
    assert!(status.success(), "`ar` failed");

    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-search=native={}", dir.join("lib").display());
    // Users first: the drivers need lldCommon, and all of them need LLVM,
    // which llvm-sys links after these.
    for lib in [
        "aether_lld",
        "lldMinGW",
        "lldELF",
        "lldCOFF",
        "lldWasm",
        "lldCommon",
    ] {
        println!("cargo:rustc-link-lib=static={lib}");
    }
}
