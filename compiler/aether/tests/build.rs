//! `aether build`: object files, and programs linked with the runtime.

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
        "--no-link",
        "--out-dir",
        out,
        "compiler/aether_llvm/tests/programs/basics.ae",
    ]);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    assert!(dir.join("basics.o").is_file());
    let r = aether(&[
        "build",
        "--release",
        "--no-link",
        "--out-dir",
        out,
        "compiler/aether_llvm/tests/programs/more.ae",
    ]);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    assert!(dir.join("more.o").is_file());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_program_without_a_system_has_nothing_to_link() {
    let dir = std::env::temp_dir().join(format!("aether-build-none-{}", std::process::id()));
    let r = aether(&[
        "build",
        "--out-dir",
        dir.to_str().unwrap(),
        "compiler/aether_llvm/tests/programs/collections.ae",
    ]);
    assert_eq!(r.status.code(), Some(1));
    let err = String::from_utf8_lossy(&r.stderr);
    assert!(err.contains("nothing to run"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The demo builds, links and runs for 5 simulated seconds. Its battery
/// and temperature stay in range on the simulated board, and the
/// downlink never fails, so it prints nothing.
#[test]
fn the_demo_builds_and_runs() {
    let dir = std::env::temp_dir().join(format!("aether-build-demo-{}", std::process::id()));
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_aether"));
    cmd.args([
        "build",
        "--out-dir",
        dir.to_str().unwrap(),
        "examples/obc/src/main.ae",
    ])
    .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    if let Some(rt) = aether_tests::build_runtime() {
        cmd.env("AETHER_RT_LIB", rt);
    }
    let r = cmd.output().unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let run = Command::new(dir.join("main"))
        .args(["--for", "5s"])
        .output()
        .unwrap();
    assert_eq!(run.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&run.stdout), "");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn build_needs_a_file() {
    let r = aether(&["build"]);
    assert_eq!(r.status.code(), Some(2));
    let r = aether(&["build", "--fast", "x.ae"]);
    assert_eq!(r.status.code(), Some(2));
}
