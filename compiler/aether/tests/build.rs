//! `aether build`: a program without built-in operations compiles to an
//! object file; one with them says it must wait for the runtime.

use std::process::Command;

fn aether(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_aether"))
        .args(args)
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
        .output()
        .unwrap()
}

#[test]
fn build_writes_an_object_file() {
    let dir = std::env::temp_dir().join(format!("aether-build-{}", std::process::id()));
    let out = dir.to_str().unwrap();
    let r = aether(&[
        "build",
        "--out-dir",
        out,
        "compiler/aether_llvm/tests/programs/basics.ae",
    ]);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    assert!(dir.join("basics.o").is_file());
    let r = aether(&[
        "build",
        "--release",
        "--out-dir",
        out,
        "compiler/aether_llvm/tests/programs/more.ae",
    ]);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    assert!(dir.join("more.o").is_file());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn build_of_the_demo_waits_for_the_runtime() {
    let dir = std::env::temp_dir().join(format!("aether-build-demo-{}", std::process::id()));
    let r = aether(&[
        "build",
        "--out-dir",
        dir.to_str().unwrap(),
        "examples/obc/src/main.ae",
    ]);
    assert_eq!(r.status.code(), Some(1));
    let err = String::from_utf8_lossy(&r.stderr);
    assert!(err.contains("can't compile the built-in"), "{err}");
    assert!(err.contains("(sitting 32)"), "{err}");
}

#[test]
fn build_needs_a_file() {
    let r = aether(&["build"]);
    assert_eq!(r.status.code(), Some(2));
    let r = aether(&["build", "--fast", "x.ae"]);
    assert_eq!(r.status.code(), Some(2));
}
