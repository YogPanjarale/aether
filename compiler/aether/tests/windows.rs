//! `aether build --target windows` (WINDOWS.md, sitting W1): a native
//! program built in WSL as a Windows `.exe`, run through WSL's interop.
//!
//! It needs `ld.lld`, the Windows runtime (`cargo build-windows`) and the
//! MinGW-w64 libraries (DEVELOPING.md). Without them it says so and passes.

use std::process::Command;

fn aether(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_aether"))
        .args(args)
        .output()
        .unwrap()
}

/// Why this machine can't build and run Windows programs, if it can't.
fn missing() -> Option<String> {
    if Command::new("ld.lld").arg("--version").output().is_err() {
        return Some("no `ld.lld`".into());
    }
    if !std::path::Path::new("/proc/sys/fs/binfmt_misc/WSLInterop").exists()
        && !std::path::Path::new("/proc/sys/fs/binfmt_misc/WSLInterop-late").exists()
    {
        return Some("not WSL, so a `.exe` can't run here".into());
    }
    None
}

#[test]
fn a_native_program_builds_and_runs_on_windows() {
    if let Some(why) = missing() {
        eprintln!("skipped: {why}");
        return;
    }
    let dir = std::env::temp_dir().join(format!("aether-windows-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("tick.ae");
    std::fs::write(
        &src,
        "@profile(native)\nsystem Tick {\n    task tick every 20 ms {\n        log.info(\"tick\")\n    }\n}\n",
    )
    .unwrap();
    let out = dir.join("out");
    let r = aether(&[
        "build",
        "--target",
        "windows",
        "--out-dir",
        out.to_str().unwrap(),
        src.to_str().unwrap(),
    ]);
    let stderr = String::from_utf8_lossy(&r.stderr);
    if stderr.contains("can't find the runtime")
        || stderr.contains("can't find the Windows runtime")
        || stderr.contains("Microsoft's libraries")
    {
        eprintln!("skipped: {stderr}");
        std::fs::remove_dir_all(&dir).unwrap();
        return;
    }
    assert!(r.status.success(), "{stderr}");
    // Named after the file, as on Linux.
    let exe = out.join("tick.exe");
    let run = Command::new(&exe).args(["--for", "90ms"]).output().unwrap();
    let text = String::from_utf8_lossy(&run.stdout).replace('\r', "");
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(run.status.code(), Some(0), "{text}");
    // Releases at 0, 20, 40, 60 and 80 ms.
    let ticks = text.lines().filter(|l| l.ends_with("info tick: tick")).count();
    assert!((4..=5).contains(&ticks), "{text}");
}

#[test]
fn only_native_programs_build_for_windows() {
    let dir = std::env::temp_dir().join(format!("aether-windows-sat-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("sat.ae");
    std::fs::write(
        &src,
        "@profile(realtime)\nsystem S {\n    task t every 10 ms {\n        log.info(\"x\")\n    }\n}\n",
    )
    .unwrap();
    let r = aether(&["build", "--target", "windows", "--no-link", src.to_str().unwrap()]);
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(!r.status.success());
    assert!(String::from_utf8_lossy(&r.stderr).contains("`--target windows` builds native programs"));
}
