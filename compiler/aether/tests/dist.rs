//! The release layout (DISTRIBUTION.md, D1): a compiler copied into
//! `<dir>/bin/` finds its runtimes in `<dir>/lib/aether/<target>/`, with no
//! Cargo build folder around it. `dist/smoke.sh` checks a real release.

use std::process::Command;

#[test]
fn an_unpacked_release_finds_its_runtimes() {
    let Some(os_rt) = aether_tests::build_os_runtime() else {
        eprintln!("skipped: can't build the runtime for native programs");
        return;
    };
    let dir = std::env::temp_dir().join(format!("aether-dist-{}", std::process::id()));
    let bin = dir.join("bin");
    let lib = dir.join("lib/aether/linux-x86_64");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(&lib).unwrap();
    std::fs::copy(env!("CARGO_BIN_EXE_aether"), bin.join("aether")).unwrap();
    std::fs::copy(&os_rt, lib.join("libaether_rt.a")).unwrap();
    std::fs::write(
        dir.join("hello.ae"),
        "@profile(native)\nsystem Hello {\n    async task main {\n        log.info(\"hello\")\n    }\n}\n",
    )
    .unwrap();
    let build = || {
        Command::new(bin.join("aether"))
            .args(["build", "--out-dir", "out", "hello.ae"])
            .env_remove("AETHER_RT_OS_LIB")
            .current_dir(&dir)
            .output()
            .unwrap()
    };
    let r = build();
    let err = String::from_utf8_lossy(&r.stderr).to_string();
    let run = Command::new(dir.join("out/hello")).output();
    // Without the runtime in the layout, the same copy can't find one.
    std::fs::remove_file(lib.join("libaether_rt.a")).unwrap();
    let missing = build();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(r.status.success(), "{err}");
    let out = String::from_utf8_lossy(&run.unwrap().stdout).to_string();
    assert!(out.contains("info main: hello"), "{out}");
    assert!(!missing.status.success());
}
