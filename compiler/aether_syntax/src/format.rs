//! `aether fmt`: lays a file out in one style (SPEC 12.6).
//!
//! The formatter works on the file's lines and tokens, not on its syntax
//! tree. The parser sees only tokens and line breaks, so a layout that
//! keeps every token and every line break can't change what a program
//! means. That's what this does:
//!
//! - **Line breaks** stay where they are: lines are neither joined nor
//!   split. Runs of blank lines become one, and blank lines just inside a
//!   `{ }` go.
//! - **Indentation** is four spaces a level: one more inside each bracket
//!   (however many open on one line), and one more for a line that carries
//!   on the line before (SPEC 2.6): after a line ending in an operator,
//!   `=`, `=>` and the like, and on the lines of a task's or function's
//!   header before its `{`.
//! - **Spaces** between tokens: none inside `( )` and `[ ]`, before `,`,
//!   `;`, `:` and `?`, before `.` after a value, or after `.`; one after `,`, `;` and
//!   `:`, around `=`, comparisons, `=>`, `->`, `+`, `/`, `%` and the
//!   assignment operators, and inside `{ }`. Elsewhere, as in `a - b` and
//!   `-b`, or `Channel<T>` and `a < b`, where the same token is used in two
//!   ways, a space stays if there was one.
//! - **Comments** stay on their lines. A comment line takes the indentation
//!   of the code after it. A comment after code keeps its column, so
//!   comments lined up stay lined up, unless the code now reaches it: then
//!   it (and the comments lined up with it on the lines next to it) moves
//!   to one space after the longest.
//!
//! As a check, the result is lexed again: unless it has the same tokens,
//! line breaks and comments as the original, the formatter gives up rather
//! than change the program.

use crate::{Keyword, SourceFile, Span, Token, TokenKind as T, lex, parse_file};

/// Why a file wasn't formatted.
#[derive(Debug)]
pub enum Refused {
    /// It has syntax errors: fix them first.
    Errors,
    /// The layout would have changed the tokens. A bug in the formatter.
    Changed(String),
}

/// One source line, as the formatter sees it.
struct Line<'a> {
    /// The tokens that start on it; strings and the like never span lines.
    tokens: Vec<&'a Token>,
    /// A `//` comment at its end (or all of it), as written.
    comment: Option<&'a str>,
    /// Where its comment started on the original line, for lining up.
    comment_col: usize,
}

/// `text` laid out in the standard style, or why not.
pub fn format(name: &str, text: &str) -> Result<String, Refused> {
    let text = text
        .strip_prefix('\u{feff}')
        .unwrap_or(text)
        .replace("\r\n", "\n");
    let file = SourceFile::new(name, text.clone());
    let (tokens, lex_errors) = lex(&file);
    let (_, parse_errors) = parse_file(&file, &tokens);
    if !lex_errors.is_empty() || !parse_errors.is_empty() {
        return Err(Refused::Errors);
    }
    let lines = split(&text, &tokens);
    let out = layout(&text, &lines);
    check(name, &text, &tokens, &out)?;
    Ok(out)
}

/// The file's lines, with their tokens and comments.
fn split<'a>(text: &'a str, tokens: &'a [Token]) -> Vec<Line<'a>> {
    let mut starts = vec![0usize];
    starts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
    let mut lines: Vec<Line> = Vec::new();
    let mut t = tokens
        .iter()
        .filter(|t| !matches!(t.kind, T::Newline | T::Eof))
        .peekable();
    for (i, &lo) in starts.iter().enumerate() {
        let hi = starts.get(i + 1).map_or(text.len(), |&n| n - 1);
        if lo > text.len() {
            break;
        }
        let mut on: Vec<&Token> = Vec::new();
        while let Some(tok) = t.peek()
            && (tok.span.lo as usize) < hi.max(lo + 1)
            && (tok.span.lo as usize) >= lo
        {
            on.push(t.next().unwrap());
        }
        // A `//` comment is what's left after the last token.
        let after = on.last().map_or(lo, |tok| tok.span.hi as usize);
        let rest = text[after.min(hi)..hi].trim_start();
        let comment = Some(rest.trim_end()).filter(|r| r.starts_with("//"));
        // Its column on the original line, in characters.
        let comment_col = text[lo..hi.max(lo)].chars().count() - rest.chars().count();
        lines.push(Line {
            tokens: on,
            comment,
            comment_col,
        });
    }
    // A file ending in a line break has an empty last "line".
    if text.ends_with('\n') {
        lines.pop();
    }
    lines
}

fn is_word(k: &T) -> bool {
    matches!(
        k,
        T::Ident(_) | T::Keyword(_) | T::Number(_) | T::Quantity(..) | T::Str(_) | T::Bytes(_) | T::Char(_)
    )
}

fn opens(k: &T) -> bool {
    matches!(k, T::LParen | T::LBracket | T::LBrace)
}

fn closes(k: &T) -> bool {
    matches!(k, T::RParen | T::RBracket | T::RBrace)
}

/// A line ending in one of these carries on to the next (SPEC 2.6), in a
/// block. `,` and `;` end a list's element instead, and brackets indent
/// by themselves. Not `>` or `>>`: a line ending in one almost always
/// ends a type, as in `Channel<Reading, capacity = 4>`.
fn continues(k: &T) -> bool {
    matches!(
        k,
        T::Eq
            | T::EqEq
            | T::NotEq
            | T::Lt
            | T::Le
            | T::Ge
            | T::Plus
            | T::Minus
            | T::Star
            | T::Slash
            | T::Percent
            | T::Amp
            | T::Pipe
            | T::OrOr
            | T::Caret
            | T::Shl
            | T::PlusEq
            | T::MinusEq
            | T::StarEq
            | T::SlashEq
            | T::Arrow
            | T::FatArrow
            | T::Colon
            | T::Dot
            | T::DotDot
            | T::DotDotEq
    ) || matches!(
        k,
        T::Keyword(Keyword::And | Keyword::Or | Keyword::Not | Keyword::Uses | Keyword::Requires)
    )
}

/// Whether a line starting with `first` (after `pub` or `async`) starts an
/// item whose header can run over several lines before its `{`.
fn header_word(k: &T) -> bool {
    matches!(
        k,
        T::Keyword(
            Keyword::Fn
                | Keyword::Task
                | Keyword::System
                | Keyword::Struct
                | Keyword::Enum
                | Keyword::Extend
                | Keyword::Impl
                | Keyword::Trait
                | Keyword::Device
                | Keyword::Board
                | Keyword::Packet
        )
    )
}

fn starts_item(tokens: &[&Token]) -> bool {
    let mut i = 0;
    while let Some(t) = tokens.get(i)
        && matches!(t.kind, T::Keyword(Keyword::Pub | Keyword::Async))
    {
        i += 1;
    }
    // A name or generics follow: `board = SimSat.take()` in a system
    // is a member, not a board.
    tokens.get(i).is_some_and(|t| header_word(&t.kind))
        && tokens
            .get(i + 1)
            .is_none_or(|t| matches!(t.kind, T::Ident(_) | T::Lt | T::Keyword(_)))
}

/// How the line between `a` and `b` is spaced: `orig` says whether the
/// source had a space there.
fn space(a: &T, b: &T, orig: bool) -> bool {
    // Never a space. A `.` after a value is a field or method; after
    // anything else, as in `= .Just(4)`, it starts a variant.
    let value = is_word(a) || matches!(a, T::RParen | T::RBracket | T::RBrace | T::Question);
    if matches!(
        b,
        T::Comma | T::Semi | T::RParen | T::RBracket | T::Question | T::Colon
    ) || (b == &T::Dot && value)
        || matches!(a, T::LParen | T::LBracket | T::Dot | T::Tilde)
    {
        return false;
    }
    // `@derive` is an attribute, `reg SR @ 0x00` an address: as written.
    if matches!(a, T::At) || matches!(b, T::At) {
        return orig;
    }
    // Always one.
    if (is_word(a) && is_word(b))
        || matches!(a, T::Comma | T::Semi | T::Colon)
        || matches!(
            (a, b),
            (
                T::Eq
                    | T::EqEq
                    | T::NotEq
                    | T::Le
                    | T::Ge
                    | T::FatArrow
                    | T::Arrow
                    | T::PlusEq
                    | T::MinusEq
                    | T::StarEq
                    | T::SlashEq
                    | T::Plus
                    | T::Slash
                    | T::Percent
                    | T::OrOr,
                _
            ) | (
                _,
                T::Eq
                    | T::EqEq
                    | T::NotEq
                    | T::Le
                    | T::Ge
                    | T::FatArrow
                    | T::Arrow
                    | T::PlusEq
                    | T::MinusEq
                    | T::StarEq
                    | T::SlashEq
                    | T::Plus
                    | T::Slash
                    | T::Percent
                    | T::OrOr
            )
        )
    {
        return true;
    }
    // Braces: `S { a: 1 }`, but `{}` stays as written.
    match (a, b) {
        (T::LBrace, T::RBrace) => orig,
        (T::LBrace, _) | (_, T::RBrace) | (_, T::LBrace) => true,
        _ => orig,
    }
}

/// The code of one line, its tokens spaced.
fn code(text: &str, tokens: &[&Token]) -> String {
    let mut s = String::new();
    // For each `{` open on the line: whether it's an import's
    // `a.{B, C}`, which is written tight.
    let mut braces: Vec<bool> = Vec::new();
    for (i, t) in tokens.iter().enumerate() {
        if i > 0 {
            let prev = tokens[i - 1];
            let orig = prev.span.hi < t.span.lo;
            let tight = match (&prev.kind, &t.kind) {
                (T::LBrace, _) => braces.last() == Some(&true),
                (_, T::RBrace) => braces.last() == Some(&true),
                _ => false,
            };
            if !tight && space(&prev.kind, &t.kind, orig) {
                s.push(' ');
            }
        }
        match t.kind {
            T::LBrace => braces.push(i > 0 && tokens[i - 1].kind == T::Dot),
            T::RBrace => {
                braces.pop();
            }
            _ => {}
        }
        s.push_str(&text[t.span.lo as usize..t.span.hi as usize]);
    }
    s
}

/// An open bracket: the indentation of the line it's on.
struct Open {
    indent: usize,
}

fn layout(text: &str, lines: &[Line]) -> String {
    // Each code line's indentation, in levels.
    let mut indents: Vec<Option<usize>> = vec![None; lines.len()];
    let mut stack: Vec<Open> = Vec::new();
    // Whether the last code line carries on to the next.
    let mut carry = false;
    // In an item's header: the depth its `{` opens at.
    let mut header: Option<usize> = None;
    for (n, line) in lines.iter().enumerate() {
        let Some(first) = line.tokens.first() else {
            continue;
        };
        let inner = stack.last().map_or(0, |o| o.indent + 1);
        let starts_item_here = starts_item(&line.tokens);
        if header.is_some()
            && (matches!(first.kind, T::LBrace | T::RBrace | T::At | T::DocComment(_)) || starts_item_here)
            && header == Some(stack.len())
        {
            header = None;
        }
        let indent = if closes(&first.kind) {
            stack.last().map_or(0, |o| o.indent)
        } else if matches!(first.kind, T::Keyword(Keyword::Else)) {
            inner
        } else if carry || (header == Some(stack.len()) && !matches!(first.kind, T::LBrace)) {
            // A line carrying on, or a header's line before its `{`.
            inner + 1
        } else {
            inner
        };
        indents[n] = Some(indent);
        if starts_item_here && header.is_none() {
            header = Some(stack.len());
        }
        // Brackets: each line indents what it opens by one level, however
        // many it opens.
        for t in &line.tokens {
            if opens(&t.kind) {
                if t.kind == T::LBrace && header == Some(stack.len()) {
                    header = None;
                }
                stack.push(Open { indent });
            } else if closes(&t.kind) {
                stack.pop();
            }
        }
        let last = &line.tokens.last().unwrap().kind;
        carry = continues(last);
    }
    // Comment and blank lines: a comment takes the next code line's
    // indentation, or one more if that line closes a block.
    let mut out_lines: Vec<String> = Vec::new();
    let next_code = |from: usize| (from..lines.len()).find(|&k| indents[k].is_some());
    let mut codes: Vec<Option<(usize, String)>> = vec![None; lines.len()];
    for (n, line) in lines.iter().enumerate() {
        if let Some(ind) = indents[n] {
            codes[n] = Some((ind, code(text, &line.tokens)));
        }
    }
    // Trailing comments: a run of lines whose comments were lined up stays
    // lined up.
    let mut comment_at: Vec<usize> = vec![0; lines.len()];
    let mut n = 0;
    while n < lines.len() {
        let has = |k: usize| codes[k].is_some() && lines[k].comment.is_some();
        if !has(n) {
            n += 1;
            continue;
        }
        let mut end = n + 1;
        while end < lines.len() && has(end) && lines[end].comment_col == lines[n].comment_col {
            end += 1;
        }
        let width = |k: usize| {
            let (ind, c) = codes[k].as_ref().unwrap();
            ind * 4 + c.chars().count()
        };
        // Where it was, unless the code now reaches it.
        let col = (n..end).map(width).max().unwrap() + 1;
        let col = col.max(lines[n].comment_col);
        for c in comment_at.iter_mut().take(end).skip(n) {
            *c = col;
        }
        n = end;
    }
    for (n, line) in lines.iter().enumerate() {
        match &codes[n] {
            Some((ind, c)) => {
                let mut s = format!("{}{c}", "    ".repeat(*ind));
                if let Some(comment) = line.comment {
                    let pad = comment_at[n].saturating_sub(s.chars().count()).max(1);
                    s.push_str(&" ".repeat(pad));
                    s.push_str(comment);
                }
                out_lines.push(s);
            }
            None => match line.comment {
                Some(comment) => {
                    let ind = match next_code(n) {
                        Some(k) => {
                            let first = &lines[k].tokens[0].kind;
                            indents[k].unwrap() + usize::from(closes(first))
                        }
                        None => 0,
                    };
                    out_lines.push(format!("{}{comment}", "    ".repeat(ind)));
                }
                None => out_lines.push(String::new()),
            },
        }
    }
    // Blank lines: none at the start, none just inside braces, and at most
    // one in a row.
    let mut kept: Vec<String> = Vec::new();
    for (n, l) in out_lines.iter().enumerate() {
        if l.is_empty() {
            let after_open = kept
                .last()
                .is_none_or(|p: &String| p.ends_with('{') || p.is_empty());
            let before_close = out_lines[n + 1..]
                .iter()
                .find(|x| !x.is_empty())
                .is_none_or(|x| x.trim_start().starts_with('}'));
            if after_open || before_close {
                continue;
            }
        }
        kept.push(l.clone());
    }
    let mut out = kept.join("\n");
    out.push('\n');
    out
}

/// The comments of `text`, in order, as written.
fn comments(text: &str, tokens: &[Token]) -> Vec<String> {
    split(text, tokens)
        .iter()
        .filter_map(|l| l.comment.map(str::to_string))
        .collect()
}

/// Gives up unless `out` has the same tokens, line breaks and comments as
/// `text`.
fn check(name: &str, text: &str, tokens: &[Token], out: &str) -> Result<(), Refused> {
    let file = SourceFile::new(name, out.to_string());
    let (again, errors) = lex(&file);
    let kinds = |ts: &[Token]| ts.iter().map(|t| t.kind.clone()).collect::<Vec<_>>();
    if !errors.is_empty() {
        return Err(Refused::Changed("the result doesn't lex".into()));
    }
    let (a, b) = (kinds(tokens), kinds(&again));
    if a != b {
        let at = a
            .iter()
            .zip(&b)
            .position(|(x, y)| x != y)
            .unwrap_or(a.len().min(b.len()));
        let span: Span = again.get(at).map_or(Span::new(0, 0), |t| t.span);
        let (line, _) = file.line_col(span.lo);
        return Err(Refused::Changed(format!(
            "the tokens would change, at line {line}"
        )));
    }
    if comments(text, tokens) != comments(out, &again) {
        return Err(Refused::Changed("a comment would change".into()));
    }
    Ok(())
}
