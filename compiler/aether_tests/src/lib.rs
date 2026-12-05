//! Runner for the `.ae` UI tests, in the style of rustc's UI tests.
//!
//! Every `tests/ui/**/*.ae` file is a test. Its first comment lines hold
//! directives:
//!
//! - `//@ check-pass`: `aether check` must succeed.
//! - `//@ check-fail`: `aether check` must fail with errors (exit code 1).
//! - `//@ run-pass`: build and run the program (needs codegen; reported as
//!   ignored until the backend exists).
//!
//! The compiler's output is compared with `name.stderr` and `name.stdout`
//! next to the test; a missing file means "expect no output". Run with
//! `BLESS=1` to write the actual output into those files instead.
//!
//! The compiler runs with the repository root as its working directory and
//! gets the test's path relative to it, so paths in the output look like
//! `tests/ui/check/empty.ae` on every machine.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    CheckPass,
    CheckFail,
    RunPass,
}

pub struct Config {
    /// The `aether` binary under test.
    pub aether: PathBuf,
    /// The repository root; tests are found in `<root>/tests/ui`.
    pub root: PathBuf,
    /// Rewrite expected-output files instead of comparing.
    pub bless: bool,
    /// Run only tests whose path contains one of these strings.
    pub filters: Vec<String>,
}

pub enum Outcome {
    Passed,
    Ignored(String),
    Failed(String),
}

/// Runs every test and prints a cargo-style report. Returns true if no test
/// failed.
pub fn run(config: &Config) -> bool {
    let ui = config.root.join("tests/ui");
    let mut tests = Vec::new();
    collect(&ui, &mut tests);
    tests.sort();
    tests.retain(|p| {
        let rel = rel_path(&config.root, p);
        config.filters.is_empty() || config.filters.iter().any(|f| rel.contains(f.as_str()))
    });

    println!("\nrunning {} ui tests", tests.len());
    let (mut passed, mut ignored, mut failures) = (0, 0, Vec::new());
    for test in &tests {
        let rel = rel_path(&config.root, test);
        match run_one(config, test) {
            Outcome::Passed => {
                passed += 1;
                println!("test {rel} ... ok");
            }
            Outcome::Ignored(why) => {
                ignored += 1;
                println!("test {rel} ... ignored, {why}");
            }
            Outcome::Failed(why) => {
                println!("test {rel} ... FAILED");
                failures.push((rel, why));
            }
        }
    }

    if !failures.is_empty() {
        println!("\nfailures:");
        for (rel, why) in &failures {
            println!("\n---- {rel} ----\n{why}");
        }
        println!("\nTo accept new output, run: BLESS=1 cargo test --test ui");
    }
    let status = if failures.is_empty() { "ok" } else { "FAILED" };
    println!(
        "\ntest result: {status}. {passed} passed; {} failed; {ignored} ignored\n",
        failures.len()
    );
    failures.is_empty()
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, out);
        } else if path.extension().is_some_and(|e| e == "ae") {
            out.push(path);
        }
    }
}

fn rel_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Reads the `//@` directives from the leading comment lines.
pub fn parse_mode(source: &str) -> Result<Mode, String> {
    let mut mode = None;
    for line in source.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some(comment) = line.strip_prefix("//") else {
            break;
        };
        let Some(directive) = comment.strip_prefix('@') else {
            continue;
        };
        let found = match directive.trim() {
            "check-pass" => Mode::CheckPass,
            "check-fail" => Mode::CheckFail,
            "run-pass" => Mode::RunPass,
            other => return Err(format!("unknown directive `//@ {other}`")),
        };
        if mode.replace(found).is_some() {
            return Err("more than one mode directive".into());
        }
    }
    mode.ok_or_else(|| {
        "missing a mode directive: `//@ check-pass`, `//@ check-fail` or `//@ run-pass`".into()
    })
}

fn run_one(config: &Config, test: &Path) -> Outcome {
    let source = match std::fs::read_to_string(test) {
        Ok(s) => s,
        Err(e) => return Outcome::Failed(format!("cannot read test: {e}")),
    };
    let mode = match parse_mode(&source) {
        Ok(m) => m,
        Err(e) => return Outcome::Failed(e),
    };
    if mode == Mode::RunPass {
        return Outcome::Ignored("run-pass needs the backend".into());
    }

    let rel = rel_path(&config.root, test);
    let output = match Command::new(&config.aether)
        .arg("check")
        .arg(&rel)
        .current_dir(&config.root)
        .output()
    {
        Ok(o) => o,
        Err(e) => return Outcome::Failed(format!("cannot run {}: {e}", config.aether.display())),
    };

    let mut problems = String::new();
    let code = output.status.code();
    match (mode, code) {
        (Mode::CheckPass, Some(0)) | (Mode::CheckFail, Some(1)) => {}
        (Mode::CheckPass, _) => {
            let _ = writeln!(
                problems,
                "expected `aether check` to succeed, exit status was {code:?}"
            );
        }
        (Mode::CheckFail, _) => {
            let _ = writeln!(
                problems,
                "expected `aether check` to fail with exit code 1, got {code:?}"
            );
        }
        (Mode::RunPass, _) => unreachable!(),
    }

    for (stream, actual) in [("stdout", &output.stdout), ("stderr", &output.stderr)] {
        let actual = normalize(&String::from_utf8_lossy(actual));
        let expected_path = test.with_extension(stream);
        if config.bless {
            let result = if actual.is_empty() {
                match std::fs::remove_file(&expected_path) {
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                    other => other,
                }
            } else {
                std::fs::write(&expected_path, &actual)
            };
            if let Err(e) = result {
                let _ = writeln!(problems, "cannot bless {}: {e}", expected_path.display());
            }
            continue;
        }
        let expected = std::fs::read_to_string(&expected_path)
            .map(|s| normalize(&s))
            .unwrap_or_default();
        if actual != expected {
            let _ = writeln!(
                problems,
                "{stream} differs from {}:",
                rel_path(&config.root, &expected_path)
            );
            problems.push_str(&diff(&expected, &actual));
        }
    }

    if problems.is_empty() {
        Outcome::Passed
    } else {
        Outcome::Failed(problems)
    }
}

fn normalize(text: &str) -> String {
    text.replace("\r\n", "\n")
}

/// A simple line diff: good enough to read, not minimal.
fn diff(expected: &str, actual: &str) -> String {
    let (e, a): (Vec<_>, Vec<_>) = (expected.lines().collect(), actual.lines().collect());
    let mut out = String::new();
    for i in 0..e.len().max(a.len()) {
        match (e.get(i), a.get(i)) {
            (Some(x), Some(y)) if x == y => {
                let _ = writeln!(out, "  {x}");
            }
            (x, y) => {
                if let Some(x) = x {
                    let _ = writeln!(out, "- {x}");
                }
                if let Some(y) = y {
                    let _ = writeln!(out, "+ {y}");
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directives() {
        assert_eq!(parse_mode("//@ check-pass\nfn main() {}"), Ok(Mode::CheckPass));
        assert_eq!(
            parse_mode("// about this test\n\n//@ check-fail\n"),
            Ok(Mode::CheckFail)
        );
        assert!(parse_mode("fn main() {}\n//@ check-pass").is_err());
        assert!(parse_mode("//@ check-pass\n//@ run-pass").is_err());
        assert!(parse_mode("//@ check-pas").is_err());
    }

    #[test]
    fn diff_marks_changes() {
        assert_eq!(diff("a\nb\n", "a\nc\n"), "  a\n- b\n+ c\n");
    }
}
