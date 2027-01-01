//! The lexer: source text to tokens (SPEC.md section 2).
//!
//! It never stops at an error. Each problem becomes a diagnostic, the bad
//! text is skipped or closed off, and lexing carries on, so one typo gives
//! one error.

use aether_diag::Diagnostic;

use crate::source::{SourceFile, Span};
use crate::token::{Keyword, Number, Token, TokenKind};
use crate::units;

/// Lexes a whole file. The token list always ends with `Eof`.
pub fn lex(file: &SourceFile) -> (Vec<Token>, Vec<Diagnostic>) {
    let mut lexer = Lexer {
        file,
        src: file.text.as_bytes(),
        pos: 0,
        tokens: Vec::new(),
        errors: Vec::new(),
    };
    lexer.run();
    (lexer.tokens, lexer.errors)
}

impl Lexer<'_> {
    /// Whether the last token can end an operand: `a || b` is a mistaken
    /// `or`, where `f(|| x)` is a closure.
    fn after_operand(&self) -> bool {
        use TokenKind as T;
        matches!(
            self.tokens
                .iter()
                .rev()
                .find(|t| !matches!(t.kind, T::DocComment(_))),
            Some(Token {
                kind: T::Ident(_)
                    | T::Number(_)
                    | T::Quantity(..)
                    | T::Str(_)
                    | T::Bytes(_)
                    | T::Char(_)
                    | T::RParen
                    | T::RBracket
                    | T::RBrace
                    | T::Question
                    | T::Keyword(Keyword::True | Keyword::False | Keyword::SelfValue),
                ..
            })
        )
    }
}

struct Lexer<'a> {
    file: &'a SourceFile,
    src: &'a [u8],
    pos: usize,
    tokens: Vec<Token>,
    errors: Vec<Diagnostic>,
}

const ESCAPES_HELP: &str = "the escapes are \\n \\r \\t \\\\ \\' \\\" \\0 and \\u{...}";

impl Lexer<'_> {
    fn run(&mut self) {
        if self.src.starts_with("\u{feff}".as_bytes()) {
            self.pos = 3;
        }
        while let Some(c) = self.peek() {
            let start = self.pos;
            match c {
                b' ' | b'\t' | b'\r' => self.pos += 1,
                b'\n' => {
                    self.pos += 1;
                    self.newline(start);
                }
                b'/' if self.peek_at(1) == Some(b'/') => self.comment(),
                b'/' if self.peek_at(1) == Some(b'*') => {
                    self.pos += 2;
                    self.error(
                        "E0101",
                        "block comments are not supported",
                        start,
                        "",
                        Some("use `//` at the start of each line"),
                    );
                    // Skip the comment so its text isn't read as code. Keep
                    // a line break if it spanned lines.
                    let rest = &self.file.text[self.pos..];
                    let len = rest.find("*/").map_or(rest.len(), |i| i + 2);
                    let spans_lines = rest[..len].contains('\n');
                    self.pos += len;
                    if spans_lines {
                        self.newline(self.pos);
                    }
                }
                b'0'..=b'9' => self.number(),
                b'"' => self.string(),
                b'b' if self.peek_at(1) == Some(b'"') => self.byte_string(),
                b'\'' => self.char_literal(),
                c if c == b'_' || c.is_ascii_alphabetic() => self.word(),
                c if c >= 0x80 => self.non_ascii(),
                _ => self.punct(),
            }
        }
        let end = self.src.len();
        self.push(TokenKind::Eof, end, end);
    }

    // ---- helpers -------------------------------------------------------

    fn peek(&self) -> Option<u8> {
        self.src.get(self.pos).copied()
    }

    fn peek_at(&self, n: usize) -> Option<u8> {
        self.src.get(self.pos + n).copied()
    }

    fn push(&mut self, kind: TokenKind, lo: usize, hi: usize) {
        self.tokens.push(Token {
            kind,
            span: Span::new(lo, hi),
        });
    }

    fn text(&self, lo: usize, hi: usize) -> &str {
        &self.file.text[lo..hi]
    }

    /// Records an error whose primary label covers `lo..self.pos`.
    fn error(&mut self, code: &'static str, message: &str, lo: usize, label: &str, help: Option<&str>) {
        self.error_at(code, message, Span::new(lo, self.pos), label, help);
    }

    fn error_at(&mut self, code: &'static str, message: &str, span: Span, label: &str, help: Option<&str>) {
        let mut d = self
            .file
            .primary(Diagnostic::error(message).with_code(code), span, label);
        if let Some(help) = help {
            d = d.help(help);
        }
        self.errors.push(d);
    }

    /// Consecutive line breaks collapse into one `Newline` token.
    fn newline(&mut self, start: usize) {
        if let Some(last) = self.tokens.last_mut()
            && last.kind == TokenKind::Newline
        {
            last.span.hi = self.pos as u32;
            return;
        }
        self.push(TokenKind::Newline, start, self.pos);
    }

    // ---- comments ------------------------------------------------------

    fn comment(&mut self) {
        let start = self.pos;
        let end = self.src[start..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(self.src.len(), |i| start + i);
        self.pos = end;
        let text = self.text(start, end);
        // `///` is a doc comment; `////…` is an ordinary comment, as in Rust.
        if let Some(doc) = text.strip_prefix("///")
            && !doc.starts_with('/')
        {
            let doc = doc.strip_prefix(' ').unwrap_or(doc).trim_end().to_string();
            self.push(TokenKind::DocComment(doc), start, end);
        }
    }

    // ---- identifiers and keywords --------------------------------------

    fn ident_end(&self, from: usize) -> usize {
        let mut end = from;
        while self
            .src
            .get(end)
            .is_some_and(|&b| b == b'_' || b.is_ascii_alphanumeric())
        {
            end += 1;
        }
        end
    }

    fn word(&mut self) {
        let start = self.pos;
        self.pos = self.ident_end(start);
        // A non-ASCII letter glued to the word: report it as one identifier.
        let glued_letter = self.file.text[self.pos..]
            .chars()
            .next()
            .is_some_and(|c| !c.is_ascii() && c.is_alphanumeric());
        if glued_letter {
            self.non_ascii_from(start);
            return;
        }
        let text = self.text(start, self.pos).to_string();
        if self.peek() == Some(b'"') {
            // `hex"…"`: a tagged literal. Skip the string so its contents
            // don't produce errors of their own.
            let label = format!("`{text}\"...\"` is a tagged literal");
            self.string();
            self.tokens.pop();
            self.push(TokenKind::Error, start, self.pos);
            self.error(
                "E0190",
                "tagged literals are not supported yet",
                start,
                &label,
                Some("tagged literals are planned for Aether 0.2; use an ordinary value for now"),
            );
            return;
        }
        let kind = match Keyword::lookup(&text) {
            Some(k) => TokenKind::Keyword(k),
            None => TokenKind::Ident(text),
        };
        self.push(kind, start, self.pos);
    }

    fn non_ascii(&mut self) {
        let start = self.pos;
        self.non_ascii_from(start);
    }

    /// Reports a word containing non-ASCII characters, or a stray non-ASCII
    /// character, and skips it.
    fn non_ascii_from(&mut self, start: usize) {
        let rest = &self.file.text[self.pos..];
        let mut end = self.pos;
        for (i, ch) in rest.char_indices() {
            if ch.is_alphanumeric() || ch == '_' {
                end = self.pos + i + ch.len_utf8();
            } else {
                break;
            }
        }
        if end == self.pos {
            // Not a letter: one stray character.
            let ch = rest.chars().next().expect("not at end");
            self.pos += ch.len_utf8();
            let message = format!("unexpected character `{ch}`");
            let help = (ch == '°').then_some("write degrees Celsius as `degC`, for example `21.5 degC`");
            self.error("E0101", &message, start, "not part of Aether's syntax", help);
            return;
        }
        self.pos = end;
        let word = self.text(start, end).to_string();
        self.error(
            "E0101",
            &format!("identifier `{word}` contains non-ASCII characters"),
            start,
            "",
            Some("identifiers use ASCII letters, digits and `_`"),
        );
    }

    // ---- numbers and quantities ----------------------------------------

    fn digits_end(&self, from: usize, digit: fn(u8) -> bool) -> usize {
        let mut end = from;
        while self.src.get(end).is_some_and(|&b| digit(b) || b == b'_') {
            end += 1;
        }
        end
    }

    fn number(&mut self) {
        let start = self.pos;
        let radix = match (self.peek(), self.peek_at(1)) {
            (Some(b'0'), Some(b'x' | b'X')) => 16,
            (Some(b'0'), Some(b'b' | b'B')) => 2,
            _ => 10,
        };

        let value = if radix != 10 {
            self.pos += 2;
            let digit: fn(u8) -> bool = if radix == 16 {
                |b| b.is_ascii_hexdigit()
            } else {
                |b| b == b'0' || b == b'1'
            };
            let end = self.digits_end(self.pos, digit);
            let body = self.text(self.pos, end).to_string();
            self.pos = end;
            // Letters or digits glued on (`0b102`, `0xFG`) are part of the error.
            let tail = self.ident_end(self.pos);
            if tail > self.pos {
                self.pos = tail;
                let prefix = if radix == 16 { "0x" } else { "0b" };
                let what = if radix == 16 { "hex" } else { "binary" };
                self.error(
                    "E0102",
                    &format!("invalid {what} literal"),
                    start,
                    &format!("`{prefix}` takes only {what} digits and `_`"),
                    None,
                );
                self.push(TokenKind::Error, start, self.pos);
                return;
            }
            self.parse_int(&body, radix, start)
        } else {
            let int_end = self.digits_end(start, |b| b.is_ascii_digit());
            self.pos = int_end;
            let is_float = self.peek() == Some(b'.') && self.peek_at(1).is_some_and(|b| b.is_ascii_digit());
            if is_float {
                self.pos = self.digits_end(self.pos + 1, |b| b.is_ascii_digit());
                if matches!(self.peek(), Some(b'e' | b'E')) {
                    let sign = usize::from(matches!(self.peek_at(1), Some(b'+' | b'-')));
                    if self.peek_at(1 + sign).is_some_and(|b| b.is_ascii_digit()) {
                        self.pos = self.digits_end(self.pos + 1 + sign, |b| b.is_ascii_digit());
                    }
                }
                let text = self.text(start, self.pos).to_string();
                if !underscores_ok(&text) {
                    self.bad_underscore(start);
                    self.push(TokenKind::Error, start, self.pos);
                    return;
                }
                text.replace('_', "").parse::<f64>().ok().map(Number::Float)
            } else {
                let body = self.text(start, int_end).to_string();
                self.parse_int(&body, 10, start)
            }
        };
        let Some(value) = value else {
            self.push(TokenKind::Error, start, self.pos);
            return;
        };
        self.quantity_or_number(value, start);
    }

    fn parse_int(&mut self, body: &str, radix: u32, start: usize) -> Option<Number> {
        if body.is_empty() {
            let prefix = if radix == 16 { "0x" } else { "0b" };
            self.error(
                "E0102",
                &format!("`{prefix}` needs at least one digit"),
                start,
                "",
                None,
            );
            return None;
        }
        if !underscores_ok(body) {
            self.bad_underscore(start);
            return None;
        }
        match u64::from_str_radix(&body.replace('_', ""), radix) {
            Ok(v) => Some(Number::Int(v)),
            Err(_) => {
                self.error(
                    "E0102",
                    "integer literal is too large",
                    start,
                    "larger than `UInt64` can hold",
                    None,
                );
                None
            }
        }
    }

    fn bad_underscore(&mut self, start: usize) {
        self.error(
            "E0102",
            "invalid number",
            start,
            "`_` can only sit between digits",
            None,
        );
    }

    /// After a number: spaces or tabs, then a unit symbol, make a quantity
    /// literal (SPEC.md 2.4). Anything else leaves a plain number.
    fn quantity_or_number(&mut self, value: Number, start: usize) {
        let number_end = self.pos;
        let mut p = number_end;
        while matches!(self.src.get(p), Some(b' ' | b'\t')) {
            p += 1;
        }
        let word_end = self.ident_end(p);
        let starts_word = self.src.get(p).is_some_and(|b| b.is_ascii_alphabetic());
        if starts_word {
            let word = self.text(p, word_end);
            // Compound symbols such as `m/s`, `m/s^2` and `N*s`, written
            // without spaces; the longest one that fits wins.
            let mut end = word_end;
            let mut symbol = word.to_string();
            for (w, rest) in units::COMPOUND {
                let after = word_end + rest.len();
                if *w == word
                    && self.src.get(word_end..after) == Some(rest.as_bytes())
                    && !self
                        .src
                        .get(after)
                        .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
                    && after > end
                {
                    symbol = format!("{w}{rest}");
                    end = after;
                }
            }
            if let Some(unit) = units::lookup(&symbol) {
                self.pos = end;
                self.push(TokenKind::Quantity(value, unit), start, end);
                return;
            }
        }
        self.push(TokenKind::Number(value), start, number_end);
    }

    // ---- strings and characters ----------------------------------------

    /// Reads one escape after a `\`; `self.pos` is at the `\`.
    fn escape(&mut self) -> Option<char> {
        let start = self.pos;
        self.pos += 1;
        let c = self.peek()?;
        self.pos += 1;
        let ch = match c {
            b'n' => '\n',
            b'r' => '\r',
            b't' => '\t',
            b'\\' => '\\',
            b'\'' => '\'',
            b'"' => '"',
            b'0' => '\0',
            b'u' => return self.unicode_escape(start),
            b'\n' => {
                // Let the caller see the line end and report the unterminated literal.
                self.pos -= 1;
                return None;
            }
            _ => {
                // Step over a whole multi-byte character.
                let ch = self.file.text[self.pos - 1..].chars().next().expect("not at end");
                self.pos += ch.len_utf8() - 1;
                let message = format!("unknown escape `\\{ch}`");
                self.error("E0102", &message, start, "", Some(ESCAPES_HELP));
                return None;
            }
        };
        Some(ch)
    }

    fn unicode_escape(&mut self, start: usize) -> Option<char> {
        if self.peek() != Some(b'{') {
            self.error(
                "E0102",
                "invalid unicode escape",
                start,
                "",
                Some("write it as `\\u{1F600}`, with 1 to 6 hex digits"),
            );
            return None;
        }
        self.pos += 1;
        let digits_start = self.pos;
        while self.peek().is_some_and(|b| b.is_ascii_hexdigit()) {
            self.pos += 1;
        }
        let digits = self.text(digits_start, self.pos).to_string();
        if self.peek() != Some(b'}') || digits.is_empty() || digits.len() > 6 {
            if self.peek() == Some(b'}') {
                self.pos += 1;
            }
            self.error(
                "E0102",
                "invalid unicode escape",
                start,
                "",
                Some("write it as `\\u{1F600}`, with 1 to 6 hex digits"),
            );
            return None;
        }
        self.pos += 1;
        let value = u32::from_str_radix(&digits, 16).expect("hex digits");
        match char::from_u32(value) {
            Some(ch) => Some(ch),
            None => {
                self.error(
                    "E0102",
                    "invalid unicode escape",
                    start,
                    "not a Unicode scalar value",
                    None,
                );
                None
            }
        }
    }

    fn string(&mut self) {
        let start = self.pos;
        self.pos += 1;
        let mut value = String::new();
        loop {
            match self.peek() {
                None | Some(b'\n') => {
                    self.error_at(
                        "E0103",
                        "unterminated string",
                        Span::new(start, start + 1),
                        "this string has no closing `\"`",
                        Some("strings end on the line they start"),
                    );
                    self.push(TokenKind::Str(value), start, self.pos);
                    return;
                }
                Some(b'"') => {
                    self.pos += 1;
                    self.push(TokenKind::Str(value), start, self.pos);
                    return;
                }
                Some(b'\\') => {
                    if let Some(ch) = self.escape() {
                        value.push(ch);
                    }
                }
                Some(_) => {
                    let ch = self.file.text[self.pos..].chars().next().expect("not at end");
                    self.pos += ch.len_utf8();
                    if ch != '\r' {
                        value.push(ch);
                    }
                }
            }
        }
    }

    /// `b"..."`: ASCII characters, the usual escapes, and `\xNN` for any
    /// byte (SPEC 2.5).
    fn byte_string(&mut self) {
        let start = self.pos;
        self.pos += 2;
        let mut value = Vec::new();
        loop {
            match self.peek() {
                None | Some(b'\n') => {
                    self.error_at(
                        "E0103",
                        "unterminated byte string",
                        Span::new(start, start + 2),
                        "this byte string has no closing `\"`",
                        Some("strings end on the line they start"),
                    );
                    break;
                }
                Some(b'"') => {
                    self.pos += 1;
                    break;
                }
                Some(b'\\') if self.peek_at(1) == Some(b'x') => {
                    let at = self.pos;
                    let hex = self.file.text.get(self.pos + 2..self.pos + 4).unwrap_or("");
                    match u8::from_str_radix(hex, 16) {
                        Ok(b) if hex.len() == 2 && hex.bytes().all(|c| c.is_ascii_hexdigit()) => {
                            value.push(b);
                            self.pos += 4;
                        }
                        _ => {
                            self.error_at(
                                "E0103",
                                "invalid byte escape",
                                Span::new(at, (at + 2).min(self.src.len())),
                                "expected two hex digits after `\\x`",
                                Some("write a byte as `\\x0a`"),
                            );
                            self.pos += 2;
                        }
                    }
                }
                Some(b'\\') => {
                    let at = self.pos;
                    match self.escape() {
                        Some(ch) if ch.is_ascii() => value.push(ch as u8),
                        Some(_) => self.error_at(
                            "E0103",
                            "a byte string holds ASCII and `\\x` escapes",
                            Span::new(at, self.pos),
                            "not ASCII",
                            Some("write its bytes as escapes, such as `\\xc3\\xa9` for `é` in UTF-8"),
                        ),
                        None => {}
                    }
                }
                Some(c) if c.is_ascii() => {
                    self.pos += 1;
                    if c != b'\r' {
                        value.push(c);
                    }
                }
                Some(_) => {
                    let ch = self.file.text[self.pos..].chars().next().expect("not at end");
                    let at = self.pos;
                    self.pos += ch.len_utf8();
                    self.error_at(
                        "E0103",
                        "a byte string holds ASCII and `\\x` escapes",
                        Span::new(at, self.pos),
                        "not ASCII",
                        Some("write its bytes as escapes, such as `\\xc3\\xa9` for `é` in UTF-8"),
                    );
                }
            }
        }
        self.push(TokenKind::Bytes(value), start, self.pos);
    }

    fn char_literal(&mut self) {
        let start = self.pos;
        self.pos += 1;
        let mut chars = Vec::new();
        let mut escape_failed = false;
        loop {
            match self.peek() {
                None | Some(b'\n') => {
                    self.error_at(
                        "E0103",
                        "unterminated character literal",
                        Span::new(start, start + 1),
                        "this character has no closing `'`",
                        Some("for text, use a string: \"...\""),
                    );
                    self.push(TokenKind::Error, start, self.pos);
                    return;
                }
                Some(b'\'') => {
                    self.pos += 1;
                    break;
                }
                Some(b'\\') => match self.escape() {
                    Some(ch) => chars.push(ch),
                    None => escape_failed = true,
                },
                Some(_) => {
                    let ch = self.file.text[self.pos..].chars().next().expect("not at end");
                    self.pos += ch.len_utf8();
                    chars.push(ch);
                }
            }
        }
        match (chars.as_slice(), escape_failed) {
            ([ch], false) => self.push(TokenKind::Char(*ch), start, self.pos),
            (_, true) => self.push(TokenKind::Error, start, self.pos),
            ([], false) => self.error(
                "E0102",
                "empty character literal",
                start,
                "",
                Some("a character literal holds exactly one character, like 'A'"),
            ),
            (_, false) => self.error(
                "E0102",
                "character literal holds more than one character",
                start,
                "",
                Some("for text, use a string: \"...\""),
            ),
        }
        if !matches!(self.tokens.last(), Some(t) if t.span.lo as usize == start) {
            self.push(TokenKind::Error, start, self.pos);
        }
    }

    // ---- punctuation ---------------------------------------------------

    fn punct(&mut self) {
        use TokenKind as T;
        let start = self.pos;
        let c = self.src[start];
        let next = self.peek_at(1);
        let third = self.peek_at(2);
        let (kind, len) = match (c, next) {
            (b'.', Some(b'.')) if third == Some(b'=') => (T::DotDotEq, 3),
            (b'.', Some(b'.')) => (T::DotDot, 2),
            (b'=', Some(b'=')) => (T::EqEq, 2),
            (b'=', Some(b'>')) => (T::FatArrow, 2),
            (b'!', Some(b'=')) => (T::NotEq, 2),
            (b'<', Some(b'=')) => (T::Le, 2),
            (b'<', Some(b'<')) => (T::Shl, 2),
            (b'>', Some(b'=')) => (T::Ge, 2),
            (b'>', Some(b'>')) => (T::Shr, 2),
            (b'+', Some(b'=')) => (T::PlusEq, 2),
            (b'-', Some(b'=')) => (T::MinusEq, 2),
            (b'*', Some(b'=')) => (T::StarEq, 2),
            (b'/', Some(b'=')) => (T::SlashEq, 2),
            (b'-', Some(b'>')) => (T::Arrow, 2),
            // After an operand, a mistaken `or`; otherwise an empty
            // closure's `||` (SPEC F.9).
            (b'|', Some(b'|')) if !self.after_operand() => (T::OrOr, 2),
            (b'&', Some(b'&')) | (b'|', Some(b'|')) => {
                self.pos += 2;
                let (op, word) = if c == b'&' { ("&&", "and") } else { ("||", "or") };
                let help = format!("Aether's boolean operators are words: use `{word}`");
                self.error(
                    "E0101",
                    &format!("`{op}` is not an operator"),
                    start,
                    "",
                    Some(&help),
                );
                return;
            }
            (b'(', _) => (T::LParen, 1),
            (b')', _) => (T::RParen, 1),
            (b'[', _) => (T::LBracket, 1),
            (b']', _) => (T::RBracket, 1),
            (b'{', _) => (T::LBrace, 1),
            (b'}', _) => (T::RBrace, 1),
            (b',', _) => (T::Comma, 1),
            (b';', _) => (T::Semi, 1),
            (b':', _) => (T::Colon, 1),
            (b'.', _) => (T::Dot, 1),
            (b'=', _) => (T::Eq, 1),
            (b'<', _) => (T::Lt, 1),
            (b'>', _) => (T::Gt, 1),
            (b'+', _) => (T::Plus, 1),
            (b'-', _) => (T::Minus, 1),
            (b'*', _) => (T::Star, 1),
            (b'/', _) => (T::Slash, 1),
            (b'%', _) => (T::Percent, 1),
            (b'&', _) => (T::Amp, 1),
            (b'|', _) => (T::Pipe, 1),
            (b'^', _) => (T::Caret, 1),
            (b'~', _) => (T::Tilde, 1),
            (b'?', _) => (T::Question, 1),
            (b'@', _) => (T::At, 1),
            (b'#', _) => (T::Hash, 1),
            (b'!', _) => {
                self.pos += 1;
                self.error(
                    "E0101",
                    "unexpected character `!`",
                    start,
                    "",
                    Some("use `not` for boolean negation; `!=` is not-equal"),
                );
                return;
            }
            _ => {
                self.pos += 1;
                let ch = c as char;
                let message = if ch.is_ascii_graphic() {
                    format!("unexpected character `{ch}`")
                } else {
                    format!("unexpected character U+{:04X}", c)
                };
                self.error("E0101", &message, start, "not part of Aether's syntax", None);
                return;
            }
        };
        self.pos += len;
        self.push(kind, start, self.pos);
    }
}

/// `_` may only sit between two digits.
fn underscores_ok(text: &str) -> bool {
    let b = text.as_bytes();
    b.iter().enumerate().all(|(i, &c)| {
        c != b'_'
            || (i > 0
                && i + 1 < b.len()
                && b[i - 1].is_ascii_alphanumeric()
                && b[i + 1].is_ascii_alphanumeric())
    })
}
