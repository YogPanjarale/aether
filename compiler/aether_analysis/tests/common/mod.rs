//! Shared by the analysis tests.
#![allow(dead_code)]

use aether_resolve::{MemoryFs, check};
use aether_syntax::SourceFile;
use aether_types::analyse;

/// The analysis errors of a program that type-checks, each as
/// "code: message @ line:col (label) [secondary @ line:col]", then notes
/// and help.
pub fn errors(src: &str) -> Vec<String> {
    let (program, res, diags) = check(SourceFile::new("main.ae", src), &MemoryFs::default());
    assert!(diags.is_empty(), "resolution errors: {diags:#?}");
    let res = res.unwrap();
    let (types, errors) = analyse(&program, &res);
    assert!(errors.is_empty(), "type errors: {errors:#?}");
    let mut errors = aether_analysis::check(&program, &res, &types);
    aether_resolve::sort(&program, &mut errors);
    errors
        .iter()
        .map(|d| {
            let l = d.main_label().unwrap();
            let mut s = format!(
                "{}: {} @ {}:{} ({})",
                d.code.unwrap_or("-"),
                d.message,
                l.line,
                l.column,
                l.text
            );
            for l in d.labels.iter().filter(|l| !l.primary) {
                s.push_str(&format!(" [{} @ {}:{}]", l.text, l.line, l.column));
            }
            for n in &d.notes {
                s.push_str(&format!(" note: {n}"));
            }
            for h in &d.help {
                s.push_str(&format!(" help: {h}"));
            }
            s
        })
        .collect()
}

pub fn ok(src: &str) {
    let e = errors(src);
    assert!(e.is_empty(), "{src}\n{e:#?}");
}

/// The first error without its notes, help and secondary labels.
pub fn first(src: &str) -> String {
    let e = errors(src);
    assert!(!e.is_empty(), "no errors for:\n{src}");
    e[0].split(" (").next().unwrap().to_string()
}
