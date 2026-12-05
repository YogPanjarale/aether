//! The `aether` command.
//!
//! So far only the shell exists: `--version`, `--help`, and `check` and
//! `report` commands that accept files without code and reject everything
//! else with a "not implemented" diagnostic. The front end replaces that in
//! sittings 4+. The commands are specified in SPEC.md section 11.

use std::process::ExitCode;

use aether_diag::Diagnostic;

const VERSION: &str = env!("CARGO_PKG_VERSION");

const HELP: &str = "\
Usage: aether <command> [options]

Commands:
  check <file.ae>              Check a program without building it
  report memory <file.ae>      Check, then print the memory report
  report schedule <file.ae>    Check, then print the schedule report

Options:
  -V, --version      Print the version
  -h, --help         Print this help
";

/// Exit codes: 0 success, 1 the program has errors, 2 the command was used wrongly.
const EXIT_ERRORS: u8 = 1;
const EXIT_USAGE: u8 = 2;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["-V" | "--version"] => {
            println!("aether {VERSION}");
            ExitCode::SUCCESS
        }
        [] | ["-h" | "--help"] => {
            print!("{HELP}");
            ExitCode::SUCCESS
        }
        ["check", file] => check(file),
        ["check"] => usage("`check` needs a file, e.g. `aether check main.ae`"),
        ["report", "memory" | "schedule", file] => check(file),
        ["report", kind, _] => usage(&format!(
            "unknown report `{kind}`; reports are `memory` and `schedule`"
        )),
        ["report", ..] => usage("`report` needs a kind and a file, e.g. `aether report schedule main.ae`"),
        [other, ..] => usage(&format!("unknown command `{other}`")),
    }
}

fn usage(message: &str) -> ExitCode {
    eprint!(
        "{}",
        Diagnostic::error(message)
            .note("run `aether --help` for usage")
            .render(None)
    );
    ExitCode::from(EXIT_USAGE)
}

fn check(file: &str) -> ExitCode {
    let source = match std::fs::read_to_string(file) {
        Ok(s) => s,
        Err(e) => {
            eprint!(
                "{}",
                Diagnostic::error(format!("cannot read `{file}`: {e}")).render(None)
            );
            return ExitCode::from(EXIT_ERRORS);
        }
    };

    // Until there is a lexer: a file holding only blank lines and `//`
    // comments is accepted; anything else stops at its first code token.
    let Some((line_no, column, width)) = first_code(&source) else {
        return ExitCode::SUCCESS;
    };
    let diag = Diagnostic::error("checking is not implemented yet")
        .with_code("E0001")
        .in_file(file)
        .primary(line_no, column, width, "the checker stops here")
        .note("only files without code are accepted until the front end exists");
    eprint!("{}", diag.render(Some(&source)));
    ExitCode::from(EXIT_ERRORS)
}

/// Line, column and width (in characters) of the first non-comment word.
fn first_code(source: &str) -> Option<(u32, u32, u32)> {
    for (i, line) in source.lines().enumerate() {
        let trimmed = line.trim_start();
        if trimmed.is_empty() || trimmed.starts_with("//") {
            continue;
        }
        let column = line.chars().count() - trimmed.chars().count() + 1;
        let width = trimmed.chars().take_while(|c| !c.is_whitespace()).count().max(1);
        return Some((i as u32 + 1, column as u32, width as u32));
    }
    None
}
