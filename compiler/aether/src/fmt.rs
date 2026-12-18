//! `aether fmt` (SPEC 12.6): the command around `aether_syntax::format`.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use aether_syntax::format::{Refused, format};

/// `aether fmt [--check] <file.ae|dir>...`, or `aether fmt --stdin`.
pub fn run(args: &[&str]) -> ExitCode {
    if args == ["--stdin"] {
        let mut text = String::new();
        if std::io::Read::read_to_string(&mut std::io::stdin(), &mut text).is_err() {
            return super::usage("`--stdin` needs the file's text on standard input");
        }
        return match format("<stdin>", &text) {
            Ok(out) => {
                print!("{out}");
                ExitCode::SUCCESS
            }
            Err(why) => {
                eprintln!("error: {}", refusal("<stdin>", &why));
                ExitCode::FAILURE
            }
        };
    }
    let check = args.contains(&"--check");
    let paths: Vec<&str> = args.iter().copied().filter(|a| *a != "--check").collect();
    if paths.is_empty() || paths.iter().any(|p| p.starts_with("--")) {
        return super::usage("`fmt` takes `--check` and files or folders, or `--stdin` alone");
    }
    let mut files = Vec::new();
    for p in &paths {
        let p = Path::new(p);
        if p.is_dir() {
            collect(p, &mut files);
        } else {
            files.push(p.to_path_buf());
        }
    }
    files.sort();
    let (mut failed, mut unformatted) = (false, Vec::new());
    for f in &files {
        let shown = f.display().to_string().replace('\\', "/");
        let text = match std::fs::read_to_string(f) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("error: cannot read `{shown}`: {e}");
                failed = true;
                continue;
            }
        };
        match format(&shown, &text) {
            Ok(out) if out == text => {}
            Ok(out) => {
                if check {
                    unformatted.push(shown);
                } else if let Err(e) = std::fs::write(f, out) {
                    eprintln!("error: cannot write `{shown}`: {e}");
                    failed = true;
                } else {
                    println!("formatted {shown}");
                }
            }
            Err(why) => {
                eprintln!("error: {}", refusal(&shown, &why));
                failed = true;
            }
        }
    }
    for f in &unformatted {
        println!("would format {f}");
    }
    if failed || !unformatted.is_empty() {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn refusal(file: &str, why: &Refused) -> String {
    match why {
        Refused::Errors => {
            format!("`{file}` has syntax errors, so it was left alone: `aether check` shows them")
        }
        Refused::Changed(how) => {
            format!(
                "`{file}` was left alone: formatting it would change the program ({how}); this is a bug in `aether fmt`"
            )
        }
    }
}

/// The `.ae` files under `dir`, skipping hidden folders and build output.
fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if p.is_dir() {
            if !name.starts_with('.') && !matches!(name.as_str(), "build" | "target" | "node_modules") {
                collect(&p, out);
            }
        } else if name.ends_with(".ae") {
            out.push(p);
        }
    }
}
