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
/// downlink never fails, so all it prints is the telemetry the ground side
/// receives.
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
    // One housekeeping packet a second reaches the ground, and nothing
    // else is printed.
    let out = String::from_utf8_lossy(&run.stdout);
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 5, "{out}");
    for (seq, line) in lines.iter().enumerate() {
        assert!(
            line.contains(&format!(
                "] ground uart1: Housekeeping seq={seq} op_mode=Nominal temp="
            )),
            "{out}"
        );
        assert!(line.ends_with(" faults=0"), "{out}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn build_needs_a_file() {
    let r = aether(&["build"]);
    assert_eq!(r.status.code(), Some(2));
    let r = aether(&["build", "--fast", "x.ae"]);
    assert_eq!(r.status.code(), Some(2));
}

/// `aether sim` builds the demo and runs it with its eclipse script: every
/// expectation is met, and the run ends with the summary line.
#[test]
fn aether_sim_runs_the_demo_with_its_script() {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_aether"));
    cmd.args([
        "sim",
        "--script",
        "examples/obc/test/eclipse.sim",
        "examples/obc/src/main.ae",
    ])
    .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    if let Some(rt) = aether_tests::build_runtime() {
        cmd.env("AETHER_RT_LIB", rt);
    }
    let r = cmd.output().unwrap();
    let out = String::from_utf8_lossy(&r.stdout);
    assert_eq!(
        r.status.code(),
        Some(0),
        "{out}{}",
        String::from_utf8_lossy(&r.stderr)
    );
    let lines: Vec<&str> = out.lines().collect();
    let summary = lines
        .iter()
        .position(|l| l.contains("finished ·"))
        .expect("a summary line");
    assert_eq!(
        lines[summary],
        "[10 s] finished · 0 deadline misses · 44 faults · 9 packets received · 0 writes refused as busy"
    );
    assert_eq!(lines.len() - summary - 1, 5, "{out}");
    assert!(lines[summary + 1..].iter().all(|l| l.contains(": met")), "{out}");
    assert!(
        out.contains("] warn downlink: downlink failed: Disconnected"),
        "{out}"
    );
}

/// A bad option for `sim` is a usage error.
#[test]
fn aether_sim_rejects_unknown_options() {
    let r = Command::new(env!("CARGO_BIN_EXE_aether"))
        .args(["sim", "--fast", "main.ae"])
        .output()
        .unwrap();
    assert_eq!(r.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&r.stderr).contains("unknown option `--fast` for `sim`"));
}
