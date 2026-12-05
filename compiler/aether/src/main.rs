//! The `aether` command.
//!
//! `check` and `report` lex and parse the file and report its errors. A file
//! that parses cleanly is refused with a "not implemented" diagnostic until
//! name resolution exists (sitting 11). The commands are specified in
//! SPEC.md section 11.
//!
//! `aether debug parse <file>` and `aether debug parse-stmts <file>` are for
//! compiler tests: they parse the file (as items, or as a list of
//! statements) and print the AST, or the errors.

use std::process::ExitCode;

use aether_diag::Diagnostic;
use aether_syntax::SourceFile;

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
        ["debug", "parse-stmts", file] => debug_parse(file, true),
        ["debug", "parse", file] => debug_parse(file, false),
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

fn read(file: &str) -> Result<SourceFile, ExitCode> {
    match std::fs::read_to_string(file) {
        Ok(source) => Ok(SourceFile::new(file.replace('\\', "/"), source)),
        Err(e) => {
            eprint!(
                "{}",
                Diagnostic::error(format!("cannot read `{file}`: {e}")).render(None)
            );
            Err(ExitCode::from(EXIT_ERRORS))
        }
    }
}

fn debug_parse(file: &str, stmts: bool) -> ExitCode {
    let file = match read(file) {
        Ok(f) => f,
        Err(code) => return code,
    };
    let (tokens, lex_errors) = aether_syntax::lex(&file);
    let (printed, parse_errors) = if stmts {
        let (stmts, errors) = aether_syntax::parse_stmts(&file, &tokens);
        (aether_syntax::print::stmts(&stmts), errors)
    } else {
        let (ast, errors) = aether_syntax::parse_file(&file, &tokens);
        (aether_syntax::print::file(&ast), errors)
    };
    let errors = aether_syntax::merge_errors(lex_errors, parse_errors);
    if !errors.is_empty() {
        eprint!("{}", aether_diag::render_all(&errors, Some(&file.text)));
        return ExitCode::from(EXIT_ERRORS);
    }
    if !printed.is_empty() {
        println!("{printed}");
    }
    ExitCode::SUCCESS
}

fn check(file: &str) -> ExitCode {
    let file = match read(file) {
        Ok(f) => f,
        Err(code) => return code,
    };

    let (ast, errors) = aether_syntax::parse_source(&file);
    if !errors.is_empty() {
        eprint!("{}", aether_diag::render_all(&errors, Some(&file.text)));
        return ExitCode::from(EXIT_ERRORS);
    }

    // Nothing after parsing exists yet. An empty file is fine; anything else
    // is refused rather than accepted unchecked.
    if ast.imports.is_empty() && ast.items.is_empty() {
        return ExitCode::SUCCESS;
    }
    let diag = Diagnostic::error("name resolution is not implemented yet")
        .with_code("E0001")
        .in_file(file.name.clone())
        .note("the file parsed without errors; name resolution arrives in sitting 11");
    eprint!("{}", diag.render(Some(&file.text)));
    ExitCode::from(EXIT_ERRORS)
}
