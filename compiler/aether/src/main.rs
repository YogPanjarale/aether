//! The `aether` command.
//!
//! `check` and `report` load the program (the file and everything it
//! imports), parse it and resolve its names, and report the errors. A
//! program without errors is refused with a "not implemented" diagnostic
//! until type checking exists (sitting 12). The commands are specified in
//! SPEC.md section 11.
//!
//! The `debug` commands are for compiler tests. `aether debug parse <file>`
//! and `aether debug parse-stmts <file>` parse one file (as items, or as a
//! list of statements) and print the AST. `aether debug resolve <file>`
//! loads and resolves a program and lists what every name refers to.

use std::process::ExitCode;

use aether_diag::Diagnostic;
use aether_resolve::{Program, RealFs};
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
        ["debug", "resolve", file] => debug_resolve(file),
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

/// The most errors printed before stopping (SPEC 12.1 rule 7).
const MAX_ERRORS: usize = 20;

/// Prints diagnostics, each with its own file's source.
fn print_diagnostics(program: &Program, diags: &[Diagnostic]) {
    let shown = &diags[..diags.len().min(MAX_ERRORS)];
    let rendered: Vec<String> = shown
        .iter()
        .map(|d| {
            let source = d
                .file
                .as_deref()
                .and_then(|name| program.files.iter().find(|f| f.source.name == name))
                .map(|f| f.source.text.as_str());
            d.render(source)
        })
        .collect();
    eprint!("{}", rendered.join("\n"));
    if diags.len() > MAX_ERRORS {
        eprint!(
            "\n{}",
            Diagnostic::error(format!("too many errors; stopping after {MAX_ERRORS}")).render(None)
        );
    }
}

fn check(file: &str) -> ExitCode {
    let file = match read(file) {
        Ok(f) => f,
        Err(code) => return code,
    };

    let (program, _, errors) = aether_resolve::check(file, &RealFs);
    if !errors.is_empty() {
        print_diagnostics(&program, &errors);
        return ExitCode::from(EXIT_ERRORS);
    }

    // Nothing after name resolution exists yet. An empty file is fine;
    // anything else is refused rather than accepted unchecked.
    let entry = &program.files[0];
    if entry.ast.imports.is_empty() && entry.ast.items.is_empty() {
        return ExitCode::SUCCESS;
    }
    let diag = Diagnostic::error("type checking is not implemented yet")
        .with_code("E0001")
        .in_file(entry.source.name.clone())
        .note("the program parsed and resolved without errors; type checking starts in sitting 12");
    eprint!("{}", diag.render(None));
    ExitCode::from(EXIT_ERRORS)
}

fn debug_resolve(file: &str) -> ExitCode {
    let file = match read(file) {
        Ok(f) => f,
        Err(code) => return code,
    };
    let (program, res, errors) = aether_resolve::check(file, &RealFs);
    if !errors.is_empty() {
        print_diagnostics(&program, &errors);
        return ExitCode::from(EXIT_ERRORS);
    }
    if let Some(res) = res {
        print!("{}", aether_resolve::dump::dump(&program, &res));
    }
    ExitCode::SUCCESS
}
