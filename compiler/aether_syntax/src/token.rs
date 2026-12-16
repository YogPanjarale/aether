//! Tokens.

use crate::source::Span;
use crate::units::Unit;

macro_rules! keywords {
    ($($variant:ident = $text:literal,)*) => {
        /// The reserved keywords (SPEC.md 2.2). All of the guide's keywords
        /// are reserved, including those for features M1 lacks.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Keyword { $($variant,)* }

        impl Keyword {
            pub const ALL: &[Keyword] = &[$(Keyword::$variant,)*];

            pub fn as_str(self) -> &'static str {
                match self { $(Keyword::$variant => $text,)* }
            }

            pub fn lookup(text: &str) -> Option<Keyword> {
                match text { $($text => Some(Keyword::$variant),)* _ => None }
            }
        }
    };
}

keywords! {
    And = "and", As = "as", Assert = "assert", Assume = "assume", Async = "async",
    Await = "await", Board = "board", Bound = "bound", Break = "break", Bus = "bus",
    Channel = "channel", Comptime = "comptime", Const = "const", Continue = "continue", Device = "device",
    Dyn = "dyn", Else = "else", Ensures = "ensures", Enter = "enter", Enum = "enum",
    Extend = "extend", Extern = "extern", False = "false", Field = "field", Fn = "fn",
    For = "for", From = "from", If = "if", Impl = "impl", Import = "import",
    In = "in", Initial = "initial", Interrupt = "interrupt", Invariant = "invariant", Let = "let",
    Link = "link", Loop = "loop", Match = "match", Message = "message", Mode = "mode",
    Not = "not", Or = "or", Otherwise = "otherwise", Owns = "owns", Packet = "packet", Par = "par",
    Pool = "pool", Protocol = "protocol", Pub = "pub", Quantity = "quantity", Raise = "raise",
    Reg = "reg", Requires = "requires", Return = "return", Schema = "schema", Select = "select",
    SelfType = "Self", SelfValue = "self", Service = "service", Shared = "shared", State = "state",
    Static = "static", Struct = "struct", Supervise = "supervise", System = "system", Task = "task",
    Test = "test", Trait = "trait", True = "true", Type = "type", Unit = "unit",
    Unsafe = "unsafe", Uses = "uses", Var = "var", Where = "where", While = "while",
}

/// A number as written: an integer or a float.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Number {
    Int(u64),
    Float(f64),
}

#[derive(Clone, Debug, PartialEq)]
pub enum TokenKind {
    Ident(String),
    Keyword(Keyword),
    Number(Number),
    /// A number with a unit symbol, such as `100 ms` (SPEC.md 2.4).
    Quantity(Number, &'static Unit),
    Str(String),
    /// `b"GET\r\n"`: ASCII and `\xNN` bytes (SPEC 2.5).
    Bytes(Vec<u8>),
    Char(char),
    /// The text of a `///` comment, without the slashes and one leading space.
    DocComment(String),
    /// One or more line breaks, with any blank or comment-only lines between.
    Newline,
    /// A literal the lexer rejected and reported. The parser accepts it
    /// silently where a value can go, so one mistake gives one error.
    Error,

    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    Comma,
    Semi,
    Colon,
    Dot,
    DotDot,
    DotDotEq,
    Eq,
    EqEq,
    NotEq,
    Lt,
    Le,
    Gt,
    Ge,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Amp,
    Pipe,
    /// `||`: an empty closure's parameters, or a mistaken `or`.
    OrOr,
    Caret,
    Tilde,
    Shl,
    Shr,
    PlusEq,
    MinusEq,
    StarEq,
    SlashEq,
    Arrow,
    FatArrow,
    Question,
    At,
    Hash,

    Eof,
}

impl TokenKind {
    /// How the token is described in "expected …, found …" messages.
    pub fn describe(&self) -> String {
        match self {
            TokenKind::Ident(name) => format!("identifier `{name}`"),
            TokenKind::Keyword(k) => format!("keyword `{}`", k.as_str()),
            TokenKind::Number(_) => "a number".into(),
            TokenKind::Quantity(_, u) => format!("a quantity in `{}`", u.symbol),
            TokenKind::Str(_) => "a string".into(),
            TokenKind::Bytes(_) => "a byte string".into(),
            TokenKind::Char(_) => "a character".into(),
            TokenKind::DocComment(_) => "a doc comment".into(),
            TokenKind::Newline => "end of line".into(),
            TokenKind::Error => "an invalid literal".into(),
            TokenKind::Eof => "end of file".into(),
            other => format!("`{}`", other.punct_text().unwrap_or("?")),
        }
    }

    /// The source text of punctuation tokens.
    pub fn punct_text(&self) -> Option<&'static str> {
        Some(match self {
            TokenKind::LParen => "(",
            TokenKind::RParen => ")",
            TokenKind::LBracket => "[",
            TokenKind::RBracket => "]",
            TokenKind::LBrace => "{",
            TokenKind::RBrace => "}",
            TokenKind::Comma => ",",
            TokenKind::Semi => ";",
            TokenKind::Colon => ":",
            TokenKind::Dot => ".",
            TokenKind::DotDot => "..",
            TokenKind::DotDotEq => "..=",
            TokenKind::Eq => "=",
            TokenKind::EqEq => "==",
            TokenKind::NotEq => "!=",
            TokenKind::Lt => "<",
            TokenKind::Le => "<=",
            TokenKind::Gt => ">",
            TokenKind::Ge => ">=",
            TokenKind::Plus => "+",
            TokenKind::Minus => "-",
            TokenKind::Star => "*",
            TokenKind::Slash => "/",
            TokenKind::Percent => "%",
            TokenKind::Amp => "&",
            TokenKind::Pipe => "|",
            TokenKind::OrOr => "||",
            TokenKind::Caret => "^",
            TokenKind::Tilde => "~",
            TokenKind::Shl => "<<",
            TokenKind::Shr => ">>",
            TokenKind::PlusEq => "+=",
            TokenKind::MinusEq => "-=",
            TokenKind::StarEq => "*=",
            TokenKind::SlashEq => "/=",
            TokenKind::Arrow => "->",
            TokenKind::FatArrow => "=>",
            TokenKind::Question => "?",
            TokenKind::At => "@",
            TokenKind::Hash => "#",
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keywords_round_trip() {
        assert_eq!(Keyword::ALL.len(), 76);
        for &k in Keyword::ALL {
            assert_eq!(Keyword::lookup(k.as_str()), Some(k));
        }
        assert_eq!(
            Keyword::lookup("every"),
            None,
            "contextual keywords are identifiers"
        );
    }
}
