//! Source files, spans, tokens and the lexer. The parser and AST join in
//! sittings 5–10.

pub mod lexer;
pub mod source;
pub mod token;
pub mod units;

pub use lexer::lex;
pub use source::{SourceFile, Span};
pub use token::{Keyword, Number, Token, TokenKind};
