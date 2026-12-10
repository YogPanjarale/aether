//! Every file of the M1 demo parses without errors (SPEC.md Appendix C).

use aether_syntax::{SourceFile, parse_source};

#[test]
fn every_demo_file_parses() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/obc/src");
    let mut names: Vec<_> = std::fs::read_dir(dir)
        .expect("demo directory")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "ae"))
        .collect();
    names.sort();
    assert_eq!(
        names.len(),
        5,
        "expected commands, main, sensors, telemetry and types: {names:?}"
    );
    for path in names {
        let src = std::fs::read_to_string(&path).expect("demo file");
        let file = SourceFile::new(path.display().to_string(), src.clone());
        let (ast, errors) = parse_source(&file);
        let rendered: Vec<String> = errors.iter().map(|e| e.render(Some(&src))).collect();
        assert!(errors.is_empty(), "{}:\n{}", path.display(), rendered.join("\n"));
        assert!(!ast.items.is_empty(), "{} has no items", path.display());
    }
}
