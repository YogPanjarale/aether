//! Runs the commands recorded in `course/examples/**/*.out` and compares
//! what they print now with what the course shows.
//!
//! A recording is one or more blocks: a `$ command` line, then everything
//! the command printed, then `(exit code N)` if it wasn't 0.
//! `course/src/run_examples.py` makes them. This test runs each recording's
//! commands the same way, with bash, in a copy of the example's folder.
//! Commands whose output can't be the same on every run or every machine
//! are skipped (see `skip_reason`), counted and listed by reason.
//!
//! `cargo test --test course` runs them all; `cargo test --test course --
//! 08/` runs the recordings whose path contains `08/`; `BLESS=1 cargo test
//! --test course` rewrites the blocks that were run, and leaves the skipped
//! ones as they are.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Fewer checked commands than this is a failure, so the test can't pass
/// by skipping everything or by reading the recordings wrongly. Raise it as
/// the course grows.
const MIN_CHECKED: usize = 300;

/// One recorded command and what it printed.
struct Block {
    command: String,
    output: String,
}

/// What came of one recording.
#[derive(Default)]
struct Outcome {
    checked: usize,
    /// Each skipped command, after the reason.
    skipped: Vec<(&'static str, String)>,
    problem: Option<String>,
}

fn main() -> ExitCode {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let root = root.canonicalize().unwrap_or(root);
    let examples = root.join("course/examples");
    let bless = std::env::var_os("BLESS").is_some_and(|v| v != "0");
    // cargo passes its own flags (e.g. --nocapture); keep only filters.
    let filters: Vec<String> = std::env::args().skip(1).filter(|a| !a.starts_with('-')).collect();

    let mut recordings = Vec::new();
    collect(&examples, &mut recordings);
    recordings.sort();
    recordings.retain(|p| {
        let rel = p.strip_prefix(&root).unwrap_or(p).to_string_lossy();
        filters.is_empty() || filters.iter().any(|f| rel.contains(f.as_str()))
    });
    println!("\nrunning {} course recordings", recordings.len());

    let scratch = std::env::temp_dir().join(format!("aether-course-{}", std::process::id()));
    let runtime = if recordings.is_empty() {
        None
    } else {
        aether_tests::build_runtime()
    };
    // Each simulator run links a program, so more threads than this mostly
    // costs memory.
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(8));
    let next = AtomicUsize::new(0);
    let outcomes: Mutex<BTreeMap<usize, Outcome>> = Mutex::default();
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(recording) = recordings.get(i) else {
                        return;
                    };
                    let dir = scratch.join(i.to_string());
                    let outcome = replay(&examples, recording, &dir, runtime.as_deref(), bless);
                    outcomes.lock().unwrap().insert(i, outcome);
                }
            });
        }
    });
    let _ = std::fs::remove_dir_all(&scratch);

    let (mut checked, mut failed) = (0, 0);
    let mut skipped: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for (i, outcome) in outcomes.into_inner().unwrap() {
        checked += outcome.checked;
        let rel = recordings[i].strip_prefix(&examples).unwrap_or(&recordings[i]);
        for (why, command) in outcome.skipped {
            let line = format!("{}: {command}", rel.display());
            skipped.entry(why).or_default().push(line);
        }
        if let Some(problem) = outcome.problem {
            failed += 1;
            println!("\n---- {} ----\n{problem}", rel.display());
        }
    }
    for (why, commands) in &skipped {
        println!("\nskipped {}: {why}", commands.len());
        for command in commands {
            println!("  {command}");
        }
    }
    if failed > 0 {
        println!("\nTo accept new output, run: BLESS=1 cargo test --test course");
    }
    let too_few = filters.is_empty() && checked < MIN_CHECKED;
    if too_few {
        println!("\nonly {checked} commands were checked; expected at least {MIN_CHECKED}");
    }
    let ok = failed == 0 && !too_few;
    println!(
        "\ntest result: {}. {checked} commands checked; {failed} recordings failed; {} commands skipped\n",
        if ok { "ok" } else { "FAILED" },
        skipped.values().map(Vec::len).sum::<usize>()
    );
    if ok { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

/// Why a recorded command isn't run here, if it isn't.
fn skip_reason(command: &str) -> Option<&'static str> {
    let has = |s: &str| command.contains(s);
    if has("node ") {
        Some("needs Node")
    } else if has("nc -q") || has("redis-cli") || has("--link") || has("telemetry.ccsds") {
        Some("uses the network, on the real clock")
    } else if has("report size") || has("build --release") {
        Some("prints sizes, which depend on how the runtime was built")
    } else if has("aether build") && !has("&& build/") {
        Some("only builds a program, for Linux, a web page or the board")
    } else if has("build/") || has("ls build") {
        Some("runs, shows or lists what `aether build` made")
    } else {
        None
    }
}

/// Runs one recording's commands in a copy of its folder under `scratch`,
/// and compares them with the recording, or rewrites it.
fn replay(examples: &Path, recording: &Path, scratch: &Path, runtime: Option<&Path>, bless: bool) -> Outcome {
    let mut outcome = Outcome::default();
    let text = match std::fs::read_to_string(recording) {
        Ok(t) => t.replace("\r\n", "\n"),
        Err(e) => {
            outcome.problem = Some(format!("cannot read it: {e}"));
            return outcome;
        }
    };
    let Some(blocks) = parse(&text) else {
        outcome.problem = Some("it doesn't start with a `$ command` line".into());
        return outcome;
    };
    let folder = recording.parent().unwrap().strip_prefix(examples).unwrap();
    let dir = scratch.join(folder);
    if blocks.iter().any(|b| skip_reason(&b.command).is_none())
        && let Err(e) = copy_example(examples, folder, scratch)
    {
        outcome.problem = Some(format!("cannot copy its folder: {e}"));
        return outcome;
    }
    let mut now = String::new();
    for block in &blocks {
        let output = if let Some(why) = skip_reason(&block.command) {
            outcome.skipped.push((why, block.command.clone()));
            block.output.clone()
        } else {
            outcome.checked += 1;
            run(&block.command, &dir, runtime)
        };
        now += &format!("$ {}\n{output}", block.command);
    }
    let _ = std::fs::remove_dir_all(scratch);
    if now != text {
        if bless {
            if let Err(e) = std::fs::write(recording, &now) {
                outcome.problem = Some(format!("cannot rewrite it: {e}"));
            }
        } else {
            outcome.problem = Some(aether_tests::diff(&text, &now));
        }
    }
    outcome
}

/// Splits a recording into its commands. `None` if it doesn't start with
/// one.
fn parse(text: &str) -> Option<Vec<Block>> {
    let mut blocks: Vec<Block> = Vec::new();
    for line in text.split_inclusive('\n') {
        if let Some(command) = line.strip_prefix("$ ") {
            blocks.push(Block {
                command: command.trim_end_matches('\n').to_string(),
                output: String::new(),
            });
        } else {
            blocks.last_mut()?.output += line;
        }
    }
    (!blocks.is_empty()).then_some(blocks)
}

/// What a command prints, as `run_examples.py` records it: both streams
/// together, then the exit code if it isn't 0.
fn run(command: &str, dir: &Path, runtime: Option<&Path>) -> String {
    let bin = Path::new(env!("CARGO_BIN_EXE_aether")).parent().unwrap();
    let mut path = bin.as_os_str().to_owned();
    path.push(":");
    path.push(std::env::var_os("PATH").unwrap_or_default());
    // A program that never stops shouldn't hang the tests.
    let mut cmd = Command::new("timeout");
    cmd.args(["60", "bash", "-c", &format!("exec 2>&1\n{command}")])
        .current_dir(dir)
        .env("PATH", path)
        .env_remove("NO_COLOR")
        .stdin(Stdio::null());
    if let Some(rt) = runtime {
        cmd.env("AETHER_RT_LIB", rt);
    }
    let out = match cmd.output() {
        Ok(o) => o,
        Err(e) => return format!("(cannot run `timeout` and bash: {e})\n"),
    };
    // The copy's path is never part of a recording.
    let here = dir.to_string_lossy();
    let mut text = String::from_utf8_lossy(&out.stdout)
        .replace(&format!("{here}/"), "")
        .replace(&*here, ".");
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    match out.status.code() {
        Some(0) => {}
        Some(code) => text += &format!("(exit code {code})\n"),
        None => text += "(stopped by a signal)\n",
    }
    text
}

/// Every `.out` file under `dir`, except in build output.
fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if !is_build_output(&path) {
                collect(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "out") {
            out.push(path);
        }
    }
}

fn is_build_output(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|n| n == "build" || n == "target" || n == "hello_sat")
}

/// Copies `folder` of the examples to the same place under `scratch`, and
/// links the other chapters beside it, since some projects import chapter
/// 8's (`../../08/obc`).
fn copy_example(examples: &Path, folder: &Path, scratch: &Path) -> std::io::Result<()> {
    copy_folder(&examples.join(folder), &scratch.join(folder))?;
    for entry in std::fs::read_dir(examples)? {
        let name = entry?.file_name();
        if !folder.starts_with(&name) {
            std::os::unix::fs::symlink(examples.join(&name), scratch.join(&name))?;
        }
    }
    Ok(())
}

fn copy_folder(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let path = entry?.path();
        let copy = to.join(path.file_name().unwrap());
        if path.is_dir() {
            if !is_build_output(&path) {
                copy_folder(&path, &copy)?;
            }
        } else if path.extension().is_none_or(|e| e != "out") {
            std::fs::copy(&path, &copy)?;
        }
    }
    Ok(())
}
