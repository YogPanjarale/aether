//! The `aether` command.
//!
//! `check` and `report` lex the file and report lexical errors. A file that
//! lexes cleanly is rejected with a "not implemented" diagnostic at its first
//! token until the parser exists (sittings 5-11). The commands are specified
//! in SPEC.md section 11.
//!
//! `aether debug parse-stmts <file>` is for compiler tests: it parses the
//! file as a list of statements and prints the AST, or the errors.

use std::process::ExitCode;

use aether_diag::Diagnostic;
use aether_syntax::{SourceFile, TokenKind};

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
        ["debug", "parse-stmts", file] => debug_parse_stmts(file),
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

fn debug_parse_stmts(file: &str) -> ExitCode {
    let file = match read(file) {
        Ok(f) => f,
        Err(code) => return code,
    };
    let (tokens, mut errors) = aether_syntax::lex(&file);
    let (stmts, parse_errors) = aether_syntax::parse_stmts(&file, &tokens);
    errors.extend(parse_errors);
    if !errors.is_empty() {
        eprint!("{}", aether_diag::render_all(&errors, Some(&file.text)));
        return ExitCode::from(EXIT_ERRORS);
    }
    let printed = aether_syntax::print::stmts(&stmts);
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

    let (tokens, errors) = aether_syntax::lex(&file);
    if !errors.is_empty() {
        eprint!("{}", aether_diag::render_all(&errors, Some(&file.text)));
        return ExitCode::from(EXIT_ERRORS);
    }

    // Until there is a parser: a file without tokens is accepted; anything
    // else stops at its first token.
    let first = tokens.iter().find(|t| {
        !matches!(
            t.kind,
            TokenKind::Newline | TokenKind::DocComment(_) | TokenKind::Eof
        )
    });
    let Some(first) = first else {
        return ExitCode::SUCCESS;
    };
    let diag = file
        .primary(
            Diagnostic::error("parsing is not implemented yet").with_code("E0001"),
            first.span,
            "the checker stops here",
        )
        .note("the lexer accepted this file; the parser arrives in sittings 5-11");
    eprint!("{}", diag.render(Some(&file.text)));
    ExitCode::from(EXIT_ERRORS)
}
