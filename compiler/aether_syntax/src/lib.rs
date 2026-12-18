//! Source files, spans, tokens, the lexer, the AST and the parser.

pub mod ast;
pub mod format;
pub mod lexer;
pub mod parser;
pub mod print;
pub mod source;
pub mod token;
pub mod units;
pub mod visit;

pub use lexer::lex;
pub use parser::{Parser, parse_file, parse_stmts};
pub use source::{SourceFile, Span};
pub use token::{Keyword, Number, Token, TokenKind};

use aether_diag::Diagnostic;

/// Joins lexer and parser errors in source order, dropping parser errors on
/// lines where the lexer already reported something: those are usually
/// knock-on effects of the same mistake.
pub fn merge_errors(lex_errors: Vec<Diagnostic>, parse_errors: Vec<Diagnostic>) -> Vec<Diagnostic> {
    let line = |d: &Diagnostic| d.main_label().map(|l| l.line);
    let bad_lines: Vec<_> = lex_errors.iter().filter_map(line).collect();
    let mut all = lex_errors;
    all.extend(
        parse_errors
            .into_iter()
            .filter(|d| !line(d).is_some_and(|l| bad_lines.contains(&l))),
    );
    // Report in source order. The sort is stable, so errors at the same
    // place keep the order they were found in.
    all.sort_by_key(|d| d.main_label().map(|l| (l.line, l.column)));
    all
}

/// Lexes and parses a file.
pub fn parse_source(file: &SourceFile) -> (ast::File, Vec<Diagnostic>) {
    let (tokens, lex_errors) = lex(file);
    let (ast, parse_errors) = parse_file(file, &tokens);
    (ast, merge_errors(lex_errors, parse_errors))
}
