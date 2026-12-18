//! The release layout (DISTRIBUTION.md, D1): a compiler copied into
//! `<dir>/bin/` finds its runtimes in `<dir>/lib/aether/<target>/`, with no
//! Cargo build folder around it. `dist/smoke.sh` checks a real release.

use std::path::PathBuf;
use std::process::Command;

/// Cargo's build folder, where the tests' `aether` was built.
fn target_dir() -> PathBuf {
    let exe = PathBuf::from(env!("CARGO_BIN_EXE_aether"));
    exe.parent().unwrap().parent().unwrap().to_path_buf()
}

#[test]
fn an_unpacked_release_finds_its_runtimes() {
    let sim_rt = target_dir().join("debug/libaether_rt.a");
    if !sim_rt.is_file() {
        eprintln!("skipped: no simulator runtime at {}", sim_rt.display());
        return;
    }
    let dir = std::env::temp_dir().join(format!("aether-dist-{}", std::process::id()));
    let bin = dir.join("bin");
    let lib = dir.join("lib/aether/sim");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(&lib).unwrap();
    std::fs::copy(env!("CARGO_BIN_EXE_aether"), bin.join("aether")).unwrap();
    std::fs::copy(&sim_rt, lib.join("libaether_rt.a")).unwrap();
    let src = dir.join("sat.ae");
    std::fs::write(
        &src,
        "@profile(realtime)\nsystem Sat {\n    task tick every 10 ms {\n        log.info(\"tick\")\n    }\n}\n",
    )
    .unwrap();
    let run = |args: &[&str]| {
        Command::new(bin.join("aether"))
            .args(args)
            .env_remove("AETHER_RT_LIB")
            .current_dir(&dir)
            .output()
            .unwrap()
    };
    let r = run(&["sim", "--for", "15ms", "sat.ae"]);
    let out = String::from_utf8_lossy(&r.stdout).to_string();
    let err = String::from_utf8_lossy(&r.stderr).to_string();
    // Without the runtime in the layout, the same copy can't find one.
    std::fs::remove_file(lib.join("libaether_rt.a")).unwrap();
    let missing = run(&["sim", "--for", "15ms", "sat.ae"]);
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(
        r.status.success() && out.contains("info tick: tick"),
        "{out}{err}"
    );
    assert!(!missing.status.success());
}
