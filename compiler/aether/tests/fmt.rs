//! `aether fmt` (SPEC 12.6): rewriting files, `--check`, and leaving files
//! with errors alone.

use std::process::Command;

fn aether(args: &[&str]) -> (bool, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_aether"))
        .args(args)
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

#[test]
fn fmt_rewrites_checks_and_refuses() {
    let dir = std::env::temp_dir().join(format!("aether-fmt-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("src")).unwrap();
    let messy = dir.join("src/messy.ae");
    let tidy = dir.join("src/tidy.ae");
    let broken = dir.join("broken.ae");
    std::fs::write(&messy, "fn f()->Int32{\n  1\n}\n").unwrap();
    std::fs::write(&tidy, "fn g() -> Int32 {\n    2\n}\n").unwrap();
    std::fs::write(&broken, "fn h( {\n").unwrap();
    let src = dir.join("src");
    let src = src.to_str().unwrap();

    let (ok, out, _) = aether(&["fmt", "--check", src]);
    assert!(!ok);
    assert!(
        out.contains("would format") && out.contains("messy.ae") && !out.contains("tidy.ae"),
        "{out}"
    );
    assert_eq!(
        std::fs::read_to_string(&messy).unwrap(),
        "fn f()->Int32{\n  1\n}\n"
    );

    let (ok, out, _) = aether(&["fmt", src]);
    assert!(ok);
    assert!(out.contains("formatted") && out.contains("messy.ae"), "{out}");
    assert_eq!(
        std::fs::read_to_string(&messy).unwrap(),
        "fn f() -> Int32 {\n    1\n}\n"
    );
    assert!(aether(&["fmt", "--check", src]).0);

    let (ok, _, err) = aether(&["fmt", broken.to_str().unwrap()]);
    assert!(!ok);
    assert!(err.contains("has syntax errors"), "{err}");
    assert_eq!(std::fs::read_to_string(&broken).unwrap(), "fn h( {\n");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The repository's own examples are kept formatted.
#[test]
fn examples_are_formatted() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples");
    let (ok, out, err) = aether(&["fmt", "--check", root]);
    assert!(ok, "{out}{err}");
}
