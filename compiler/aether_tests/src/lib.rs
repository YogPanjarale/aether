//! Runner for the `.ae` UI tests, in the style of rustc's UI tests.
//!
//! Every `tests/ui/**/*.ae` file is a test. Its first comment lines hold
//! directives:
//!
//! - `//@ check-pass`: `aether check` must succeed.
//! - `//@ check-fail`: `aether check` must fail with errors (exit code 1).
//! - `//@ run-pass`: the program runs on the simulator in LLVM's JIT
//!   (`aether sim --jit`), and its output, less `sim`'s summary line, is
//!   compared instead of the compiler's. The release build is built with
//!   `aether build`, which must succeed silently, and run too, and must give
//!   the same output: so each test also compares the JIT with a linked
//!   program.
//!   `//@ run-for: <duration>` sets its `--for` (default `1s`), and
//!   `//@ run-exit: <code>` the exit code it must give (default 0).
//!   `//@ script: <file>` runs it with `--script`, the file being next to
//!   the test.
//! - `//@ build-fail`: `aether build --no-link` must fail with errors (exit
//!   code 1), for errors found after code generation, such as `E0501`.
//! - `//@ report: memory`, `schedule` or `assumptions`: `aether report <kind>`
//!   must succeed; its report is compared with `name.stdout`.
//!
//! With `check-pass` or `check-fail`, `//@ debug: <stage>` runs `aether
//! debug <stage>` instead (`parse`, `parse-stmts`, `resolve`, `types` or
//! `air`).
//!
//! One more directive can go with any mode:
//!
//! - `//@ known-bug: <when>`: the expected output was written by hand for a
//!   check that doesn't exist yet. A mismatch is reported as ignored. A
//!   match is a failure, so the directive gets removed when the check lands.
//!   `BLESS=1` never rewrites these tests' expected files.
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
    BuildFail,
    RunPass,
    Report(ReportKind),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportKind {
    Memory,
    Schedule,
    Assumptions,
}

impl ReportKind {
    fn as_str(self) -> &'static str {
        match self {
            ReportKind::Memory => "memory",
            ReportKind::Schedule => "schedule",
            ReportKind::Assumptions => "assumptions",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Directives {
    pub mode: Mode,
    /// From `//@ known-bug: <when>`.
    pub known_bug: Option<String>,
    /// From `//@ debug: <what>`: run `aether debug <what>` instead of
    /// `check`, for testing a compiler stage on its own.
    pub debug: Option<String>,
    /// From `//@ run-for: <duration>`, with `run-pass`.
    pub run_for: Option<String>,
    /// From `//@ run-exit: <code>`, with `run-pass`.
    pub run_exit: i32,
    /// From `//@ script: <file>`, with `run-pass`: a simulation script next
    /// to the test.
    pub script: Option<String>,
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
    /// The runtime library `run-pass` programs (and `report schedule`, for
    /// estimates) link with, passed to the compiler as `AETHER_RT_LIB`.
    /// `None` leaves the compiler to find it.
    pub runtime: Option<PathBuf>,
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
            // `auxiliary/` holds modules that tests import; they aren't
            // tests themselves.
            if path.file_name().is_some_and(|n| n == "auxiliary") {
                continue;
            }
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
pub fn parse_directives(source: &str) -> Result<Directives, String> {
    let mut mode = None;
    let mut known_bug = None;
    let mut debug = None;
    let mut run_for = None;
    let mut run_exit = None;
    let mut script = None;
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
        let directive = directive.trim();
        if let Some(when) = directive.strip_prefix("known-bug:") {
            let when = when.trim();
            if when.is_empty() {
                return Err("`//@ known-bug:` needs to say when it gets fixed".into());
            }
            if known_bug.replace(when.to_string()).is_some() {
                return Err("more than one `//@ known-bug` directive".into());
            }
            continue;
        }
        if let Some(what) = directive.strip_prefix("debug:") {
            let what = what.trim();
            if !matches!(what, "parse" | "parse-stmts" | "resolve" | "types" | "air") {
                return Err(format!(
                    "unknown debug stage `{what}`; stages are `parse`, `parse-stmts`, `resolve`, `types` and `air`"
                ));
            }
            if debug.replace(what.to_string()).is_some() {
                return Err("more than one `//@ debug` directive".into());
            }
            continue;
        }
        if let Some(d) = directive.strip_prefix("run-for:") {
            if run_for.replace(d.trim().to_string()).is_some() {
                return Err("more than one `//@ run-for` directive".into());
            }
            continue;
        }
        if let Some(f) = directive.strip_prefix("script:") {
            if script.replace(f.trim().to_string()).is_some() {
                return Err("more than one `//@ script` directive".into());
            }
            continue;
        }
        if let Some(c) = directive.strip_prefix("run-exit:") {
            let c: i32 = c
                .trim()
                .parse()
                .map_err(|_| format!("`//@ run-exit:` needs an exit code, not `{}`", c.trim()))?;
            if run_exit.replace(c).is_some() {
                return Err("more than one `//@ run-exit` directive".into());
            }
            continue;
        }
        let found = match directive {
            "check-pass" => Mode::CheckPass,
            "check-fail" => Mode::CheckFail,
            "build-fail" => Mode::BuildFail,
            "run-pass" => Mode::RunPass,
            "report: memory" => Mode::Report(ReportKind::Memory),
            "report: schedule" => Mode::Report(ReportKind::Schedule),
            "report: assumptions" => Mode::Report(ReportKind::Assumptions),
            other => return Err(format!("unknown directive `//@ {other}`")),
        };
        if mode.replace(found).is_some() {
            return Err("more than one mode directive".into());
        }
    }
    let mode = mode.ok_or(
        "missing a mode directive: `//@ check-pass`, `//@ check-fail`, `//@ build-fail`, `//@ run-pass` or `//@ report: <kind>`",
    )?;
    if debug.is_some() && !matches!(mode, Mode::CheckPass | Mode::CheckFail) {
        return Err("`//@ debug` works only with `check-pass` and `check-fail`".into());
    }
    if (run_for.is_some() || run_exit.is_some() || script.is_some()) && mode != Mode::RunPass {
        return Err("`//@ run-for`, `//@ run-exit` and `//@ script` work only with `run-pass`".into());
    }
    Ok(Directives {
        mode,
        known_bug,
        debug,
        run_for,
        run_exit: run_exit.unwrap_or(0),
        script,
    })
}

fn run_one(config: &Config, test: &Path) -> Outcome {
    let source = match std::fs::read_to_string(test) {
        Ok(s) => s,
        Err(e) => return Outcome::Failed(format!("cannot read test: {e}")),
    };
    let directives = match parse_directives(&source) {
        Ok(d) => d,
        Err(e) => return Outcome::Failed(e),
    };
    let mode = directives.mode;
    let rel = rel_path(&config.root, test);
    let output = if mode == Mode::RunPass {
        match build_and_run(config, &rel, &directives) {
            Ok(o) => o,
            Err(e) => return Outcome::Failed(e),
        }
    } else if mode == Mode::BuildFail {
        let dir = temp_dir(&rel);
        let out = Command::new(&config.aether)
            .args(["build", "--no-link", "--out-dir"])
            .arg(&dir)
            .arg(&rel)
            .current_dir(&config.root)
            .output();
        let _ = std::fs::remove_dir_all(&dir);
        match out {
            Ok(o) => o,
            Err(e) => return Outcome::Failed(format!("cannot run {}: {e}", config.aether.display())),
        }
    } else {
        let mut command = Command::new(&config.aether);
        match (mode, &directives.debug) {
            (Mode::Report(kind), _) => command.args(["report", kind.as_str()]),
            (_, Some(what)) => command.args(["debug", what.as_str()]),
            _ => command.arg("check"),
        };
        // `report schedule` runs the program to estimate tasks without
        // `@wcet`.
        if let Some(rt) = &config.runtime {
            command.env("AETHER_RT_LIB", rt);
        }
        match command.arg(&rel).current_dir(&config.root).output() {
            Ok(o) => o,
            Err(e) => return Outcome::Failed(format!("cannot run {}: {e}", config.aether.display())),
        }
    };

    let mut problems = String::new();
    let code = output.status.code();
    match (mode, code) {
        (Mode::CheckPass | Mode::Report(_), Some(0)) | (Mode::CheckFail | Mode::BuildFail, Some(1)) => {}
        (Mode::BuildFail, _) => {
            let _ = writeln!(
                problems,
                "expected `aether build` to fail with exit code 1, got {code:?}"
            );
        }
        (Mode::Report(kind), _) => {
            let _ = writeln!(
                problems,
                "expected `aether report {}` to succeed, exit status was {code:?}",
                kind.as_str()
            );
        }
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
        (Mode::RunPass, c) if c == Some(directives.run_exit) => {}
        (Mode::RunPass, _) => {
            let _ = writeln!(
                problems,
                "expected the program to exit with {}, got {code:?}",
                directives.run_exit
            );
        }
    }

    for (stream, actual) in [("stdout", &output.stdout), ("stderr", &output.stderr)] {
        let actual = normalize(&String::from_utf8_lossy(actual));
        let expected_path = test.with_extension(stream);
        if config.bless && directives.known_bug.is_none() {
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

    match (&directives.known_bug, problems.is_empty()) {
        (None, true) => Outcome::Passed,
        (None, false) => Outcome::Failed(problems),
        (Some(when), false) => Outcome::Ignored(format!("known bug, fixed in {when}")),
        (Some(_), true) => {
            Outcome::Failed("this known-bug test now passes: remove its `//@ known-bug` line".into())
        }
    }
}

/// Builds the runtime library, for tests that link programs, and returns
/// its path. It goes in its own target directory, `ui-runtime`, because
/// `cargo test` holds the lock on the one the tests run from.
pub fn build_runtime() -> Option<PathBuf> {
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target"))
        .join("ui-runtime");
    let status = Command::new(env!("CARGO"))
        .args(["build", "--quiet", "--offline", "-p", "aether_rt", "--target-dir"])
        .arg(&target)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .status();
    let lib = target.join("debug").join("libaether_rt.a");
    match status {
        Ok(s) if s.success() && lib.is_file() => Some(lib),
        _ => {
            eprintln!("warning: couldn't build the runtime; linking will look for it itself");
            None
        }
    }
}

/// Builds the browser runtime library (`cargo build-browser`), for tests
/// that build programs for a web page, in the same target directory as
/// [`build_runtime`]. `None` if it can't, such as without the
/// `wasm32-unknown-unknown` Rust target.
pub fn build_browser_runtime() -> Option<PathBuf> {
    cross_runtime("wasm32-unknown-unknown", "browser", false)
}

/// Builds the runtime for native programs on Linux (`cargo build-os`),
/// for tests that run them on the operating system. `None` if it can't.
pub fn build_os_runtime() -> Option<PathBuf> {
    cross_runtime("x86_64-unknown-linux-musl", "os", false)
}

/// The browser runtime's release build (`cargo build-browser --release`),
/// which a page someone downloads is linked with: for tests that show
/// sizes as a reader would see them.
pub fn build_browser_runtime_release() -> Option<PathBuf> {
    cross_runtime("wasm32-unknown-unknown", "browser", true)
}

/// Builds the runtime for another Rust target with one platform feature.
fn cross_runtime(rust_target: &str, feature: &str, release: bool) -> Option<PathBuf> {
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target"))
        .join("ui-runtime");
    let status = Command::new(env!("CARGO"))
        .args([
            "build",
            "--quiet",
            "--offline",
            "-p",
            "aether_rt",
            "--target",
            rust_target,
        ])
        .args(["--no-default-features", "--features", feature])
        .args(release.then_some("--release"))
        .arg("--target-dir")
        .arg(&target)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .status();
    let profile = if release { "release" } else { "debug" };
    let lib = target.join(rust_target).join(profile).join("libaether_rt.a");
    match status {
        Ok(s) if s.success() && lib.is_file() => Some(lib),
        _ => {
            eprintln!("warning: couldn't build the runtime for {rust_target}");
            None
        }
    }
}

/// Builds the RP2040 runtime library (`cargo build-rp2040`), for tests that
/// build programs for the Shrike-Lite, in the same target directory as
/// [`build_runtime`]. `None` if it can't, such as without the
/// `thumbv6m-none-eabi` Rust target.
pub fn build_rp2040_runtime() -> Option<PathBuf> {
    cross_runtime("thumbv6m-none-eabi", "rp2040", false)
}

/// A directory for one test's build output.
fn temp_dir(rel: &str) -> PathBuf {
    std::env::temp_dir()
        .join(format!("aether-ui-{}", std::process::id()))
        .join(rel.replace('/', "_"))
}

/// Runs a `run-pass` test's debug build in the JIT, then `aether build`s
/// its release build into a temporary directory and runs that, which must
/// behave the same.
fn build_and_run(config: &Config, rel: &str, d: &Directives) -> Result<std::process::Output, String> {
    let debug = run_in_jit(config, rel, d)?;
    let release = build_and_run_one(config, rel, d, true)?;
    if (&release.stdout, &release.stderr, release.status.code())
        != (&debug.stdout, &debug.stderr, debug.status.code())
    {
        return Err(format!(
            "the release build, linked, behaves differently from the debug build in the JIT (exit {:?}):\n{}",
            release.status.code(),
            diff(
                &String::from_utf8_lossy(&debug.stdout),
                &String::from_utf8_lossy(&release.stdout)
            )
        ));
    }
    Ok(debug)
}

/// `aether sim --jit` on a `run-pass` test, with its `--for` and
/// `--script`, without the summary line `sim` adds.
fn run_in_jit(config: &Config, rel: &str, d: &Directives) -> Result<std::process::Output, String> {
    let mut run = Command::new(&config.aether);
    run.args(["sim", "--jit", "--for", d.run_for.as_deref().unwrap_or("1s")]);
    if let Some(s) = &d.script {
        run.arg("--script").arg(script_path(config, rel, s));
    }
    run.arg(rel);
    if let Some(rt) = &config.runtime {
        run.env("AETHER_RT_LIB", rt);
    }
    let mut out = run
        .current_dir(&config.root)
        .output()
        .map_err(|e| format!("cannot run {}: {e}", config.aether.display()))?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let kept: String = text.split_inclusive('\n').filter(|l| !is_summary(l)).collect();
    out.stdout = kept.into_bytes();
    Ok(out)
}

/// Whether `line` is the summary line `aether sim` adds:
/// `[t] finished · …` or `[t] stopped early · …`.
fn is_summary(line: &str) -> bool {
    line.starts_with('[')
        && (line.contains("] finished · ") || line.contains("] stopped early · "))
        && (line.trim_end().ends_with("refused as busy") || line.trim_end().ends_with(" @wcet"))
}

/// A test's `//@ script:` file, next to the test.
fn script_path(config: &Config, rel: &str, script: &str) -> std::path::PathBuf {
    config
        .root
        .join(rel)
        .parent()
        .map(|p| p.join(script))
        .unwrap_or_default()
}

fn build_and_run_one(
    config: &Config,
    rel: &str,
    d: &Directives,
    release: bool,
) -> Result<std::process::Output, String> {
    let dir = temp_dir(rel).join(if release { "release" } else { "debug" });
    let mut build = Command::new(&config.aether);
    // On the simulator, so that native programs' output is the same on
    // every run.
    build.args(["build", "--sim"]);
    if release {
        build.arg("--release");
    }
    build.arg("--out-dir").arg(&dir).arg(rel);
    if let Some(rt) = &config.runtime {
        build.env("AETHER_RT_LIB", rt);
    }
    let out = build
        .current_dir(&config.root)
        .output()
        .map_err(|e| format!("cannot run {}: {e}", config.aether.display()))?;
    if !out.status.success() || !out.stderr.is_empty() {
        return Err(format!(
            "`aether build{}` failed with {:?}:\n{}",
            if release { " --release" } else { "" },
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    let stem = Path::new(rel).file_stem().unwrap_or_default();
    let exe = dir.join(stem);
    let mut run = Command::new(&exe);
    run.args(["--for", d.run_for.as_deref().unwrap_or("1s")]);
    if let Some(s) = &d.script {
        run.arg("--script").arg(script_path(config, rel, s));
    }
    let run = run
        .output()
        .map_err(|e| format!("cannot run {}: {e}", exe.display()));
    let _ = std::fs::remove_dir_all(&dir);
    run
}

fn normalize(text: &str) -> String {
    text.replace("\r\n", "\n")
}

/// A simple line diff: good enough to read, not minimal.
pub fn diff(expected: &str, actual: &str) -> String {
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
    fn only_the_summary_line_is_dropped() {
        assert!(is_summary(
            "[1 s] finished · 0 deadline misses · 0 faults · 0 packets received · 0 writes refused as busy\n"
        ));
        assert!(is_summary(
            "[250 ms] stopped early · 1 deadline miss · 1 fault · 1 packet received · 1 write refused as busy"
        ));
        assert!(is_summary(
            "[1 s] finished · 0 deadline misses · 0 faults · 0 packets received · 0 writes refused as busy · 1 task over its @wcet\n"
        ));
        assert!(!is_summary("[1 s] info main: finished · done\n"));
        assert!(!is_summary("expect line 3: met\n"));
    }

    fn mode(source: &str) -> Result<Mode, String> {
        parse_directives(source).map(|d| d.mode)
    }

    #[test]
    fn directives() {
        assert_eq!(mode("//@ check-pass\nfn main() {}"), Ok(Mode::CheckPass));
        assert_eq!(
            mode("// about this test\n\n//@ check-fail\n"),
            Ok(Mode::CheckFail)
        );
        assert_eq!(
            mode("//@ report: schedule\n"),
            Ok(Mode::Report(ReportKind::Schedule))
        );
        assert!(mode("fn main() {}\n//@ check-pass").is_err());
        assert!(mode("//@ check-pass\n//@ run-pass").is_err());
        assert!(mode("//@ check-pas").is_err());
        assert!(
            mode("//@ known-bug: sitting 18\n").is_err(),
            "known-bug alone is not a mode"
        );
    }

    #[test]
    fn known_bug() {
        let d = parse_directives("//@ check-fail\n//@ known-bug: sittings 18-25\n").unwrap();
        assert_eq!(d.known_bug.as_deref(), Some("sittings 18-25"));
        assert!(parse_directives("//@ check-fail\n//@ known-bug:\n").is_err());
    }

    #[test]
    fn diff_marks_changes() {
        assert_eq!(diff("a\nb\n", "a\nc\n"), "  a\n- b\n+ c\n");
    }
}
