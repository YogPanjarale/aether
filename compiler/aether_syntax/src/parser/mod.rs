//! The parser: tokens to AST (SPEC.md sections 2.6 and 3–6).
//!
//! Recursive descent with precedence climbing for binary operators.
//!
//! **Newlines** (SPEC 2.6) are handled in the token cursor. A stack records
//! whether newlines matter in the current bracket: they do inside `{ }`
//! blocks and match bodies, and don't inside `( )`, `[ ]`, generic argument
//! lists and struct literals. Newlines are also skipped after a token that
//! cannot end a statement (`+`, `,`, `=`, …) and before `else`.
//!
//! **Errors** are `E0101` "expected X, found Y". After an error the
//! statement is skipped up to the next newline, `;` or closing `}` at the
//! same depth, and parsing continues. Every list loop has a progress guard,
//! so no input can make the parser loop forever.

use aether_diag::Diagnostic;

mod hardware;
mod items;
mod system;
pub use items::parse_file;

use crate::ast::*;
use crate::source::{SourceFile, Span};
use crate::token::{Keyword as K, Token, TokenKind as T};
use crate::units;

/// Parses a whole file as a sequence of statements. Items (sitting 6) will
/// replace this as the file-level entry point; it stays for tests.
pub fn parse_stmts(file: &SourceFile, tokens: &[Token]) -> (Vec<Stmt>, Vec<Diagnostic>) {
    let mut p = Parser::new(file, tokens);
    let mut stmts = Vec::new();
    loop {
        p.skip_separators();
        if *p.peek() == T::Eof {
            break;
        }
        let before = p.pos;
        stmts.push(p.parse_stmt());
        p.expect_stmt_end();
        p.ensure_progress(before);
    }
    (stmts, p.errors)
}

/// The help where the guide has a contract or an `assert`, which aren't
/// supported yet: what does the same today.
const CHECK_BY_HAND: &str = "check the condition in the body and raise a fault, `if x < 0 { raise BadInput.Negative }`, where `BadInput` is your own `@fault` enum; or give the value a range type, such as `Int32 range 0..=100`";

pub struct Parser<'a> {
    file: &'a SourceFile,
    tokens: &'a [Token],
    /// Index of the next raw token.
    pos: usize,
    /// Whether newlines are significant, per open bracket.
    newline_stack: Vec<bool>,
    /// The opening token of each bracket on `newline_stack` after the first.
    open_spans: Vec<Span>,
    /// The last consumed token can't end a statement.
    after_continuation: bool,
    prev_span: Span,
    prev_kind: Option<&'a T>,
    /// Struct literals are not allowed (in `if`, `while`, `match` and `for` heads).
    no_struct: bool,
    /// A `>>` was split and its second `>` is still owed.
    pending_gt: bool,
    errors: Vec<Diagnostic>,
    /// Raw token index of the last error, to avoid piling errors on one token.
    last_error_at: Option<usize>,
    /// Items parsed along with the last one: the rest of an `extern "js"`
    /// block's functions, which become top-level items.
    extra_items: Vec<Item>,
}

/// Tokens after which a newline does not end a statement.
fn continues(kind: &T) -> bool {
    matches!(
        kind,
        T::Plus
            | T::Minus
            | T::Star
            | T::Slash
            | T::Percent
            | T::Amp
            | T::Pipe
            | T::Caret
            | T::Tilde
            | T::Shl
            | T::EqEq
            | T::NotEq
            | T::Lt
            | T::Le
            | T::Ge
            | T::Eq
            | T::PlusEq
            | T::MinusEq
            | T::StarEq
            | T::SlashEq
            | T::Comma
            | T::Dot
            | T::DotDot
            | T::DotDotEq
            | T::Colon
            | T::Arrow
            | T::FatArrow
            | T::LParen
            | T::LBracket
            | T::LBrace
            | T::At
            | T::Keyword(K::And | K::Or | K::Not | K::As | K::Uses | K::Requires | K::In | K::Else)
    )
    // `>` and `>>` are left out: they close generic argument lists, which
    // can end a line, as in a field `window: Ring<Reading, 10>`.
}

fn can_start_expr(kind: &T) -> bool {
    matches!(
        kind,
        T::Error
            | T::Number(_)
            | T::Quantity(..)
            | T::Str(_)
            | T::Bytes(_)
            | T::Char(_)
            | T::Ident(_)
            | T::LParen
            | T::LBracket
            | T::LBrace
            | T::Minus
            | T::Amp
            | T::Star
            | T::Tilde
            | T::Dot
            | T::Keyword(
                K::True
                    | K::False
                    | K::SelfValue
                    | K::SelfType
                    | K::Board
                    | K::Not
                    | K::If
                    | K::Match
                    | K::Loop
                    | K::While
                    | K::For
                    | K::Par
                    | K::Return
                    | K::Break
                    | K::Continue
                    | K::Raise
            )
    )
}

impl Parser<'_> {
    /// `for pat in iter { ... }`, after `par` if `par`.
    fn parse_for(&mut self, start: Span, par: bool) -> Expr {
        self.bump();
        let pat = self.parse_pattern();
        self.expect_kw(K::In);
        let iter = self.with_no_struct(true, |p| p.parse_range_or_expr());
        let body = self.parse_block();
        let span = start.to(body.span);
        Expr {
            kind: ExprKind::For {
                pat: Box::new(pat),
                iter: Box::new(iter),
                body,
                par,
            },
            span,
        }
    }
}

impl<'a> Parser<'a> {
    pub fn new(file: &'a SourceFile, tokens: &'a [Token]) -> Self {
        assert!(
            matches!(tokens.last(), Some(t) if t.kind == T::Eof),
            "token list must end with Eof"
        );
        Parser {
            file,
            tokens,
            pos: 0,
            newline_stack: vec![true],
            open_spans: Vec::new(),
            after_continuation: false,
            prev_span: Span::default(),
            prev_kind: None,
            no_struct: false,
            pending_gt: false,
            errors: Vec::new(),
            last_error_at: None,
            extra_items: Vec::new(),
        }
    }

    // ---- the token cursor ------------------------------------------------

    fn newlines_significant(&self) -> bool {
        // With the second `>` of a `>>` pending, the innermost generic list
        // is closed already: the bracket outside it decides.
        let stack = &self.newline_stack;
        let open = if self.pending_gt && stack.len() > 1 {
            stack[stack.len() - 2]
        } else {
            *stack.last().expect("never empty")
        };
        !self.after_continuation && open
    }

    fn skip_trivia(&mut self) {
        loop {
            match self.tokens[self.pos].kind {
                T::DocComment(_) => self.pos += 1,
                T::Newline if !self.newlines_significant() => self.pos += 1,
                _ => break,
            }
        }
    }

    fn peek(&mut self) -> &'a T {
        self.skip_trivia();
        let tokens: &'a [Token] = self.tokens;
        &tokens[self.pos].kind
    }

    fn peek_span(&mut self) -> Span {
        self.skip_trivia();
        self.tokens[self.pos].span
    }

    /// The kind `n` tokens after the next one, skipping trivia the way
    /// `peek` would in the current bracket (ignoring continuation).
    fn nth(&mut self, n: usize) -> &'a T {
        self.skip_trivia();
        let skip_newlines = !*self.newline_stack.last().expect("never empty");
        let tokens: &'a [Token] = self.tokens;
        let mut i = self.pos;
        let mut left = n;
        loop {
            if tokens[i].kind == T::Eof {
                return &tokens[i].kind;
            }
            i += 1;
            while matches!(tokens[i].kind, T::DocComment(_))
                || (skip_newlines && tokens[i].kind == T::Newline)
            {
                i += 1;
            }
            left -= 1;
            if left == 0 {
                return &tokens[i].kind;
            }
        }
    }

    fn bump(&mut self) -> Token {
        self.skip_trivia();
        let tokens: &'a [Token] = self.tokens;
        let tok = &tokens[self.pos];
        if tok.kind != T::Eof {
            self.pos += 1;
        }
        self.after_continuation = continues(&tok.kind);
        self.prev_span = tok.span;
        self.prev_kind = Some(&tok.kind);
        tok.clone()
    }

    fn at(&mut self, kind: &T) -> bool {
        self.peek() == kind
    }

    fn at_kw(&mut self, kw: K) -> bool {
        *self.peek() == T::Keyword(kw)
    }

    fn eat(&mut self, kind: &T) -> bool {
        if self.at(kind) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn eat_kw(&mut self, kw: K) -> bool {
        self.eat(&T::Keyword(kw))
    }

    fn expect(&mut self, kind: &T) -> bool {
        if self.eat(kind) {
            return true;
        }
        let what = format!("`{}`", kind.punct_text().unwrap_or("?"));
        self.error_expected(&what);
        false
    }

    fn expect_kw(&mut self, kw: K) -> bool {
        if self.eat_kw(kw) {
            return true;
        }
        self.error_expected(&format!("`{}`", kw.as_str()));
        false
    }

    fn open(&mut self, kind: &T, significant: bool) -> bool {
        let span = self.peek_span();
        let ok = self.expect(kind);
        self.newline_stack.push(significant);
        self.open_spans.push(span);
        ok
    }

    /// Forgets the innermost bracket and returns where it was opened.
    fn pop_bracket(&mut self) -> Span {
        self.newline_stack.pop();
        self.open_spans.pop().unwrap_or_default()
    }

    /// Pops the bracket's newline mode, then expects its closing token. If
    /// it's missing, the error also points at the opening bracket.
    fn close(&mut self, kind: &T) -> bool {
        let open_span = self.pop_bracket();
        if self.eat(kind) {
            return true;
        }
        let what = format!("`{}`", kind.punct_text().unwrap_or("?"));
        self.error_expected(&what);
        let opener = self.file.slice(open_span).to_string();
        if let Some(last) = self.errors.pop() {
            let label = format!("unclosed `{opener}`");
            let same_line = self.file.line_col(open_span.lo).0 == self.file.line_col(self.peek_span().lo).0;
            let last = if same_line {
                last
            } else {
                self.file.secondary(last, open_span, label)
            };
            self.errors.push(last);
        }
        false
    }

    /// Consumes newlines and `;` between statements or members.
    fn skip_separators(&mut self) {
        while matches!(
            self.tokens[self.pos].kind,
            T::Newline | T::Semi | T::DocComment(_)
        ) {
            self.pos += 1;
            self.after_continuation = false;
        }
    }

    /// Runs `f` with struct literals allowed or not, restoring the old setting.
    fn with_no_struct<R>(&mut self, no_struct: bool, f: impl FnOnce(&mut Self) -> R) -> R {
        let old = std::mem::replace(&mut self.no_struct, no_struct);
        let r = f(self);
        self.no_struct = old;
        r
    }

    /// If a list loop made no progress (after an error), skip one token.
    fn ensure_progress(&mut self, before: usize) {
        if self.pos == before && self.tokens[self.pos].kind != T::Eof {
            self.pos += 1;
            self.after_continuation = false;
        }
    }

    // ---- errors ---------------------------------------------------------------

    fn error_expected(&mut self, what: &str) {
        self.skip_trivia();
        if self.last_error_at == Some(self.pos) {
            return;
        }
        self.last_error_at = Some(self.pos);
        let found = &self.tokens[self.pos];
        // `5 kg`: a number followed by a word that isn't a unit, where the
        // statement should have ended. Elsewhere (`@ 1 rw`) the word is more
        // likely something else, so the usual message stays.
        let after_number = matches!(self.prev_kind, Some(T::Number(_)))
            && self.file.line_col(self.prev_span.hi).0 == self.file.line_col(found.span.lo).0;
        if let T::Ident(word) = &found.kind
            && after_number
            && what == "end of line"
        {
            let message = format!("`{word}` is not a unit");
            let d = self
                .file
                .primary(
                    Diagnostic::error(message).with_code("E0101"),
                    found.span,
                    "not a unit",
                )
                .help(format!("the units are {}", units::symbol_list()));
            self.errors.push(d);
            return;
        }
        let message = format!("expected {what}, found {}", found.kind.describe());
        let mut d = self.file.primary(
            Diagnostic::error(message).with_code("E0101"),
            found.span,
            format!("expected {what}"),
        );
        // `if x = 1 {`: assignment where a comparison was meant.
        if what == "`{`" && found.kind == T::Eq {
            d = d.help("to compare, use `==`");
        }
        // `mode: Mode`: a reserved keyword where a name belongs.
        if let T::Keyword(k) = &found.kind
            && what.ends_with("name")
        {
            d = d.help(format!(
                "`{}` is a reserved keyword and can't be used as a name",
                k.as_str()
            ));
        }
        self.errors.push(d);
    }

    fn error(
        &mut self,
        code: &'static str,
        message: impl Into<String>,
        span: Span,
        label: &str,
        help: Option<&str>,
    ) {
        self.skip_trivia();
        self.last_error_at = Some(self.pos);
        let mut d = self
            .file
            .primary(Diagnostic::error(message).with_code(code), span, label);
        if let Some(help) = help {
            d = d.help(help);
        }
        self.errors.push(d);
    }

    /// After a statement: a newline, `;`, or the end of the block.
    fn expect_stmt_end(&mut self) {
        let mut i = self.pos;
        while matches!(self.tokens[i].kind, T::DocComment(_)) {
            i += 1;
        }
        match self.tokens[i].kind {
            T::Newline | T::Semi => {
                self.pos = i + 1;
                self.after_continuation = false;
            }
            T::RBrace | T::Eof => self.pos = i,
            _ => {
                self.pos = i;
                self.error_expected("end of line");
                self.recover_to_stmt_end();
            }
        }
    }

    /// Skips to the end of the current statement: the next newline or `;`
    /// outside brackets, or a `}` that closes the enclosing block.
    fn recover_to_stmt_end(&mut self) {
        let mut depth: i32 = 0;
        loop {
            match self.tokens[self.pos].kind {
                T::Eof => return,
                T::Newline | T::Semi if depth == 0 => {
                    self.pos += 1;
                    self.after_continuation = false;
                    return;
                }
                T::RBrace if depth == 0 => return,
                T::LParen | T::LBracket | T::LBrace => depth += 1,
                T::RParen | T::RBracket | T::RBrace => depth = (depth - 1).max(0),
                _ => {}
            }
            self.pos += 1;
        }
    }

    fn ident(&mut self, what: &str) -> Option<Ident> {
        match self.peek() {
            T::Ident(name) => {
                let name = name.clone();
                let span = self.bump().span;
                Some(Ident { name, span })
            }
            _ => {
                self.error_expected(what);
                None
            }
        }
    }

    // ---- statements and blocks ---------------------------------------------

    pub fn parse_block(&mut self) -> Block {
        let start = self.peek_span();
        if !self.at(&T::LBrace) {
            self.error_expected("`{`");
            // `if x = 1 {`: if a `{` follows later on the same line, the
            // block starts there; the tokens before it were the mistake.
            let mut i = self.pos;
            while !matches!(self.tokens[i].kind, T::LBrace | T::Newline | T::Eof | T::RBrace) {
                i += 1;
            }
            if self.tokens[i].kind != T::LBrace {
                return Block {
                    stmts: Vec::new(),
                    span: start,
                };
            }
            self.pos = i;
        }
        let start = self.peek_span();
        self.open(&T::LBrace, true);
        let stmts = self.with_no_struct(false, |p| {
            let mut stmts = Vec::new();
            loop {
                p.skip_separators();
                if matches!(p.peek(), T::RBrace | T::Eof) {
                    break;
                }
                let before = p.pos;
                stmts.push(p.parse_stmt());
                p.expect_stmt_end();
                p.ensure_progress(before);
            }
            stmts
        });
        self.close(&T::RBrace);
        Block {
            stmts,
            span: start.to(self.prev_span),
        }
    }

    pub fn parse_stmt(&mut self) -> Stmt {
        let start = self.peek_span();
        if self.at_kw(K::Let) || self.at_kw(K::Var) {
            let mutable = self.bump().kind == T::Keyword(K::Var);
            let pat = self.parse_pattern();
            let ty = if self.eat(&T::Colon) {
                Some(self.parse_type())
            } else {
                None
            };
            if !self.expect(&T::Eq) {
                return Stmt {
                    kind: StmtKind::Error,
                    span: start.to(self.prev_span),
                };
            }
            let value = self.parse_expr();
            let else_ = if self.eat_kw(K::Else) {
                Some(self.parse_block())
            } else {
                None
            };
            let kind = StmtKind::Let {
                mutable,
                pat,
                ty,
                value,
                else_,
            };
            return Stmt {
                kind,
                span: start.to(self.prev_span),
            };
        }

        if self.at_kw(K::Assert) {
            self.bump();
            self.error(
                "E0190",
                "`assert` is not supported yet",
                start,
                "checks at run time",
                Some(CHECK_BY_HAND),
            );
            // The condition, and the guide's message after a comma.
            self.parse_expr();
            if self.eat(&T::Comma) {
                self.parse_expr();
            }
            return Stmt {
                kind: StmtKind::Error,
                span: start.to(self.prev_span),
            };
        }

        let expr = self.parse_expr();
        let op = match self.peek() {
            T::Eq => Some(AssignOp::Set),
            T::PlusEq => Some(AssignOp::Add),
            T::MinusEq => Some(AssignOp::Sub),
            T::StarEq => Some(AssignOp::Mul),
            T::SlashEq => Some(AssignOp::Div),
            _ => None,
        };
        let kind = match op {
            Some(op) => {
                self.bump();
                let value = self.parse_expr();
                StmtKind::Assign {
                    target: expr,
                    op,
                    value,
                }
            }
            None => StmtKind::Expr(expr),
        };
        Stmt {
            kind,
            span: start.to(self.prev_span),
        }
    }

    // ---- expressions ---------------------------------------------------------

    pub fn parse_expr(&mut self) -> Expr {
        self.parse_binary(1)
    }

    fn parse_expr_no_struct(&mut self) -> Expr {
        self.with_no_struct(true, |p| p.parse_expr())
    }

    fn binop(&mut self) -> Option<(BinOp, u8)> {
        Some(match self.peek() {
            T::Keyword(K::Or) => (BinOp::Or, 1),
            T::Keyword(K::And) => (BinOp::And, 2),
            T::EqEq => (BinOp::Eq, 3),
            T::NotEq => (BinOp::Ne, 3),
            T::Lt => (BinOp::Lt, 3),
            T::Le => (BinOp::Le, 3),
            T::Gt => (BinOp::Gt, 3),
            T::Ge => (BinOp::Ge, 3),
            T::Pipe => (BinOp::BitOr, 4),
            // Reported in `parse_binary`.
            T::OrOr => (BinOp::Or, 1),
            T::Caret => (BinOp::BitXor, 5),
            T::Amp => (BinOp::BitAnd, 6),
            T::Shl => (BinOp::Shl, 7),
            T::Shr => (BinOp::Shr, 7),
            T::Plus => (BinOp::Add, 8),
            T::Minus => (BinOp::Sub, 8),
            T::Star => (BinOp::Mul, 9),
            T::Slash => (BinOp::Div, 9),
            T::Percent => (BinOp::Rem, 9),
            _ => return None,
        })
    }

    fn parse_binary(&mut self, min: u8) -> Expr {
        let mut lhs = self.parse_cast();
        while let Some((op, prec)) = self.binop() {
            if prec < min {
                break;
            }
            let op_tok = self.bump();
            let op_span = op_tok.span;
            if op_tok.kind == T::OrOr {
                self.error(
                    "E0101",
                    "`||` is not an operator",
                    op_span,
                    "",
                    Some("Aether's boolean operators are words: use `or`"),
                );
            }
            // Any binary operator continues the line, including `>` and
            // `>>`, which `continues` leaves out for generics.
            self.after_continuation = true;
            let rhs = self.parse_binary(prec + 1);
            let span = lhs.span.to(rhs.span);
            if op.is_comparison()
                && let ExprKind::Binary { op: inner, .. } = &lhs.kind
                && inner.is_comparison()
                && !matches!(lhs.kind, ExprKind::Paren(_))
            {
                if *inner == BinOp::Lt && op == BinOp::Gt {
                    // `size_of<Reading>()`: explicit type arguments, which
                    // read as two comparisons.
                    self.error(
                        "E0190",
                        "explicit type arguments are not supported yet",
                        op_span,
                        "`<` ... `>` here reads as two comparisons",
                        Some("type arguments are inferred; for comparisons, write `a < b and b > c`"),
                    );
                } else {
                    self.error(
                        "E0101",
                        "comparison operators cannot be chained",
                        op_span,
                        "second comparison",
                        Some("compare twice and combine the results: `a < b and b < c`"),
                    );
                }
                // Reported once; an error node keeps further operators on
                // this expression from reporting it again.
                lhs = Expr {
                    kind: ExprKind::Error,
                    span,
                };
                continue;
            }
            lhs = Expr {
                kind: ExprKind::Binary {
                    op,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
                span,
            };
        }
        lhs
    }

    fn parse_cast(&mut self) -> Expr {
        let mut expr = self.parse_prefix();
        while self.eat_kw(K::As) {
            let ty = self.parse_type();
            let span = expr.span.to(ty.span);
            expr = Expr {
                kind: ExprKind::Cast {
                    expr: Box::new(expr),
                    ty,
                },
                span,
            };
        }
        expr
    }

    fn parse_prefix(&mut self) -> Expr {
        let start = self.peek_span();
        let op = match self.peek() {
            T::Minus => Some(UnOp::Neg),
            T::Keyword(K::Not) => Some(UnOp::Not),
            T::Tilde => Some(UnOp::BitNot),
            T::Star => Some(UnOp::Deref),
            T::Pipe | T::OrOr => return self.parse_closure(),
            T::Amp => {
                self.bump();
                let mutable = self.eat_kw(K::Var);
                let expr = self.parse_prefix();
                let span = start.to(expr.span);
                return Expr {
                    kind: ExprKind::Borrow {
                        mutable,
                        expr: Box::new(expr),
                    },
                    span,
                };
            }
            _ => None,
        };
        if let Some(op) = op {
            self.bump();
            let expr = self.parse_prefix();
            let span = start.to(expr.span);
            return Expr {
                kind: ExprKind::Unary {
                    op,
                    expr: Box::new(expr),
                },
                span,
            };
        }
        let primary = self.parse_primary();
        self.parse_postfix(primary)
    }

    /// `|a, b: Int32| body`, or `|x| -> T { ... }` (SPEC F.9). The body
    /// takes in as much as it can, like Rust's.
    fn parse_closure(&mut self) -> Expr {
        let open = self.bump();
        let start = open.span;
        let mut params = Vec::new();
        // `|| body` has no parameters.
        let empty = open.kind == T::OrOr;
        while !empty && !matches!(self.peek(), T::Pipe | T::Eof) {
            let before = self.pos;
            let Some(name) = self.ident("a parameter name") else {
                self.ensure_progress(before);
                break;
            };
            let ty = if self.eat(&T::Colon) {
                Some(self.parse_type())
            } else {
                None
            };
            params.push(ClosureParam { name, ty });
            if !self.eat(&T::Comma) && !self.at(&T::Pipe) {
                self.error_expected("`,` or `|`");
                break;
            }
        }
        if !empty && !self.eat(&T::Pipe) {
            self.error_expected("`|`");
        }
        let (ret, body) = if self.eat(&T::Arrow) {
            let ret = self.parse_type();
            let b = self.parse_block();
            let span = b.span;
            (
                Some(ret),
                Expr {
                    kind: ExprKind::Block(b),
                    span,
                },
            )
        } else {
            let body = self.with_no_struct(false, |p| p.parse_expr());
            // `|r| r.adon = true`: an assignment, as a block of one
            // statement.
            let op = match self.peek() {
                T::Eq => Some(AssignOp::Set),
                T::PlusEq => Some(AssignOp::Add),
                T::MinusEq => Some(AssignOp::Sub),
                T::StarEq => Some(AssignOp::Mul),
                T::SlashEq => Some(AssignOp::Div),
                _ => None,
            };
            match op {
                Some(op) => {
                    self.bump();
                    let value = self.with_no_struct(false, |p| p.parse_expr());
                    let span = body.span.to(value.span);
                    let stmt = Stmt {
                        kind: StmtKind::Assign {
                            target: body,
                            op,
                            value,
                        },
                        span,
                    };
                    (
                        None,
                        Expr {
                            kind: ExprKind::Block(Block {
                                stmts: vec![stmt],
                                span,
                            }),
                            span,
                        },
                    )
                }
                None => (None, body),
            }
        };
        let span = start.to(body.span);
        Expr {
            kind: ExprKind::Closure(Box::new(Closure { params, ret, body })),
            span,
        }
    }

    fn parse_postfix(&mut self, mut expr: Expr) -> Expr {
        loop {
            match self.peek() {
                T::Dot => {
                    self.bump();
                    if self.at_kw(K::Await) {
                        let span = expr.span.to(self.bump().span);
                        expr = Expr {
                            kind: ExprKind::Await(Box::new(expr)),
                            span,
                        };
                        continue;
                    }
                    let Some(name) = self.ident("a field or method name") else {
                        return Expr {
                            kind: ExprKind::Error,
                            span: expr.span.to(self.prev_span),
                        };
                    };
                    if self.at(&T::LParen) {
                        let args = self.parse_args();
                        let span = expr.span.to(self.prev_span);
                        expr = Expr {
                            kind: ExprKind::MethodCall {
                                receiver: Box::new(expr),
                                name,
                                args,
                            },
                            span,
                        };
                    } else {
                        let span = expr.span.to(name.span);
                        expr = Expr {
                            kind: ExprKind::Field {
                                base: Box::new(expr),
                                name,
                            },
                            span,
                        };
                    }
                }
                T::LParen => {
                    let args = self.parse_args();
                    let span = expr.span.to(self.prev_span);
                    expr = Expr {
                        kind: ExprKind::Call {
                            callee: Box::new(expr),
                            args,
                        },
                        span,
                    };
                }
                T::LBracket => {
                    self.open(&T::LBracket, false);
                    let index = self.with_no_struct(false, |p| p.parse_range_or_expr());
                    self.close(&T::RBracket);
                    let span = expr.span.to(self.prev_span);
                    expr = Expr {
                        kind: ExprKind::Index {
                            base: Box::new(expr),
                            index: Box::new(index),
                        },
                        span,
                    };
                }
                T::Question => {
                    self.bump();
                    let span = expr.span.to(self.prev_span);
                    expr = Expr {
                        kind: ExprKind::Try(Box::new(expr)),
                        span,
                    };
                }
                T::LBrace if !self.no_struct && is_type_path(&expr) && self.looks_like_struct_body() => {
                    expr = self.parse_struct_literal(expr);
                }
                _ => return expr,
            }
        }
    }

    /// After `Name`, is the `{` a struct literal? `{}` or `{ ident` followed
    /// by `:`, `,` or `}`.
    fn looks_like_struct_body(&mut self) -> bool {
        self.skip_trivia();
        let mut i = self.pos + 1;
        let skip = |i: &mut usize, tokens: &[Token]| {
            while matches!(tokens[*i].kind, T::Newline | T::DocComment(_)) {
                *i += 1;
            }
        };
        skip(&mut i, self.tokens);
        match &self.tokens[i].kind {
            T::RBrace => true,
            T::Ident(_) => {
                i += 1;
                skip(&mut i, self.tokens);
                matches!(self.tokens[i].kind, T::Colon | T::Comma | T::RBrace)
            }
            _ => false,
        }
    }

    fn parse_struct_literal(&mut self, ty: Expr) -> Expr {
        self.open(&T::LBrace, false);
        let mut fields = Vec::new();
        self.with_no_struct(false, |p| {
            while !matches!(p.peek(), T::RBrace | T::Eof) {
                let before = p.pos;
                let Some(name) = p.ident("a field name") else {
                    p.ensure_progress(before);
                    continue;
                };
                let value = if p.eat(&T::Colon) {
                    Some(p.parse_expr())
                } else {
                    None
                };
                fields.push(FieldInit { name, value });
                if !p.eat(&T::Comma) && !p.at(&T::RBrace) {
                    p.error_expected("`,` or `}`");
                    p.ensure_progress(before);
                }
            }
        });
        self.close(&T::RBrace);
        let span = ty.span.to(self.prev_span);
        Expr {
            kind: ExprKind::Struct {
                ty: Box::new(ty),
                fields,
            },
            span,
        }
    }

    fn parse_args(&mut self) -> Vec<Arg> {
        self.open(&T::LParen, false);
        let mut args = Vec::new();
        self.with_no_struct(false, |p| {
            while !matches!(p.peek(), T::RParen | T::Eof) {
                let before = p.pos;
                let name = if matches!(p.peek(), T::Ident(_)) && *p.nth(1) == T::Colon {
                    let name = p.ident("an argument name");
                    p.bump();
                    name
                } else {
                    None
                };
                let value = p.parse_expr();
                args.push(Arg { name, value });
                if !p.eat(&T::Comma) && !p.at(&T::RParen) {
                    p.error_expected("`,` or `)`");
                    p.ensure_progress(before);
                    if p.pos == before + 1 {
                        break;
                    }
                }
            }
        });
        self.close(&T::RParen);
        args
    }

    /// `a..b`, `a..=b`, `..b`, `a..` or a plain expression (in `[]`, `for`
    /// and `( )`).
    fn parse_range_or_expr(&mut self) -> Expr {
        let start = self.peek_span();
        let lo = if matches!(self.peek(), T::DotDot | T::DotDotEq) {
            None
        } else {
            Some(self.parse_expr())
        };
        let inclusive = match self.peek() {
            T::DotDot => false,
            T::DotDotEq => true,
            _ => return lo.expect("parsed above"),
        };
        self.bump();
        let hi = if can_start_expr(self.peek()) && !(self.no_struct && self.at(&T::LBrace)) {
            Some(Box::new(self.parse_expr()))
        } else {
            None
        };
        let span = start.to(self.prev_span);
        Expr {
            kind: ExprKind::Range {
                lo: lo.map(Box::new),
                hi,
                inclusive,
            },
            span,
        }
    }

    fn parse_primary(&mut self) -> Expr {
        let start = self.peek_span();
        let simple = |kind: ExprKind, p: &mut Self| {
            p.bump();
            Expr { kind, span: start }
        };
        match self.peek() {
            T::Number(n) => simple(ExprKind::Number(*n), self),
            // Already reported by the lexer.
            T::Error => simple(ExprKind::Error, self),
            T::Quantity(n, u) => simple(ExprKind::Quantity(*n, u), self),
            T::Str(s) => simple(ExprKind::Str(s.clone()), self),
            T::Bytes(b) => simple(ExprKind::Bytes(b.clone()), self),
            T::Char(c) => simple(ExprKind::Char(*c), self),
            T::Keyword(K::True) => simple(ExprKind::Bool(true), self),
            T::Keyword(K::False) => simple(ExprKind::Bool(false), self),
            T::Keyword(K::SelfValue) => simple(ExprKind::SelfValue, self),
            // `board` is a keyword, but `owns x = board.adc1` uses it as a
            // value (SPEC 7.1). Resolution decides where it's allowed.
            T::Keyword(K::Board) => simple(
                ExprKind::Name(Ident {
                    name: "board".into(),
                    span: start,
                }),
                self,
            ),
            T::Keyword(K::SelfType) => simple(
                ExprKind::Name(Ident {
                    name: "Self".into(),
                    span: start,
                }),
                self,
            ),
            T::Ident(name) => {
                let name = Ident {
                    name: name.clone(),
                    span: start,
                };
                simple(ExprKind::Name(name), self)
            }
            T::Dot => {
                self.bump();
                match self.ident("a variant name") {
                    Some(name) => Expr {
                        kind: ExprKind::Variant(name),
                        span: start.to(self.prev_span),
                    },
                    None => Expr {
                        kind: ExprKind::Error,
                        span: start,
                    },
                }
            }
            T::LParen => self.parse_paren_or_tuple(),
            T::LBracket => self.parse_array(),
            T::LBrace => {
                let block = self.parse_block();
                let span = block.span;
                Expr {
                    kind: ExprKind::Block(block),
                    span,
                }
            }
            T::Keyword(K::If) => self.parse_if(),
            T::Keyword(K::Match) => self.parse_match(),
            T::Keyword(K::For) => self.parse_for(start, false),
            T::Keyword(K::Par) => {
                self.bump();
                if self.at_kw(K::For) {
                    self.parse_for(start, true)
                } else {
                    let block = self.parse_block();
                    let span = start.to(block.span);
                    Expr {
                        kind: ExprKind::Par(block),
                        span,
                    }
                }
            }
            T::Keyword(K::While) => {
                self.bump();
                let cond = self.parse_cond();
                let bound = if self.eat_kw(K::Bound) {
                    Some(Box::new(self.parse_expr_no_struct()))
                } else {
                    None
                };
                let body = self.parse_block();
                let span = start.to(body.span);
                Expr {
                    kind: ExprKind::While {
                        cond: Box::new(cond),
                        bound,
                        body,
                    },
                    span,
                }
            }
            T::Keyword(K::Loop) => {
                self.bump();
                let body = self.parse_block();
                let span = start.to(body.span);
                Expr {
                    kind: ExprKind::Loop(body),
                    span,
                }
            }
            T::Keyword(K::Continue) => simple(ExprKind::Continue, self),
            T::Keyword(kw @ (K::Break | K::Return)) => {
                let kw = *kw;
                self.bump();
                let value = if can_start_expr(self.peek()) {
                    Some(Box::new(self.parse_expr()))
                } else {
                    None
                };
                let span = start.to(self.prev_span);
                let kind = if kw == K::Break {
                    ExprKind::Break(value)
                } else {
                    ExprKind::Return(value)
                };
                Expr { kind, span }
            }
            T::Keyword(K::Raise) => {
                self.bump();
                let value = self.parse_expr();
                let span = start.to(value.span);
                Expr {
                    kind: ExprKind::Raise(Box::new(value)),
                    span,
                }
            }
            T::Hash => {
                self.error(
                    "E0190",
                    "macros are not supported yet",
                    start,
                    "a macro call starts here",
                    Some("macros are planned for Aether 0.2"),
                );
                Expr {
                    kind: ExprKind::Error,
                    span: start,
                }
            }
            _ => {
                self.error_expected("an expression");
                Expr {
                    kind: ExprKind::Error,
                    span: start,
                }
            }
        }
    }

    fn parse_paren_or_tuple(&mut self) -> Expr {
        let start = self.peek_span();
        self.open(&T::LParen, false);
        let (items, trailing_comma) = self.with_no_struct(false, |p| {
            let mut items = Vec::new();
            let mut trailing = false;
            while !matches!(p.peek(), T::RParen | T::Eof) {
                let before = p.pos;
                // `(0..n).map(...)`: a range in parentheses is an iterator.
                items.push(p.parse_range_or_expr());
                trailing = p.eat(&T::Comma);
                if !trailing && !p.at(&T::RParen) {
                    p.error_expected("`,` or `)`");
                    p.ensure_progress(before);
                    break;
                }
            }
            (items, trailing)
        });
        self.close(&T::RParen);
        let span = start.to(self.prev_span);
        let kind = if items.len() == 1 && !trailing_comma {
            ExprKind::Paren(Box::new(items.into_iter().next().expect("one item")))
        } else {
            ExprKind::Tuple(items)
        };
        Expr { kind, span }
    }

    fn parse_array(&mut self) -> Expr {
        let start = self.peek_span();
        self.open(&T::LBracket, false);
        let kind = self.with_no_struct(false, |p| {
            if p.at(&T::RBracket) {
                return ExprKind::Array(Vec::new());
            }
            let first = p.parse_expr();
            if p.eat(&T::Semi) {
                let count = p.parse_expr();
                return ExprKind::ArrayRepeat {
                    value: Box::new(first),
                    count: Box::new(count),
                };
            }
            let mut items = vec![first];
            while p.eat(&T::Comma) {
                if p.at(&T::RBracket) {
                    break;
                }
                items.push(p.parse_expr());
            }
            ExprKind::Array(items)
        });
        self.close(&T::RBracket);
        Expr {
            kind,
            span: start.to(self.prev_span),
        }
    }

    fn parse_cond(&mut self) -> Cond {
        if self.eat_kw(K::Let) {
            let pat = self.parse_pattern();
            self.expect(&T::Eq);
            let value = self.parse_expr_no_struct();
            Cond::Let { pat, value }
        } else {
            Cond::Expr(self.parse_expr_no_struct())
        }
    }

    /// `else` may start the next line (SPEC 2.6, rule 3).
    fn eat_else(&mut self) -> bool {
        let mut i = self.pos;
        while matches!(self.tokens[i].kind, T::Newline | T::DocComment(_)) {
            i += 1;
        }
        if self.tokens[i].kind == T::Keyword(K::Else) {
            self.pos = i;
            self.bump();
            true
        } else {
            false
        }
    }

    fn parse_if(&mut self) -> Expr {
        let start = self.bump().span;
        let cond = self.parse_cond();
        let then = self.parse_block();
        let else_ = if self.eat_else() {
            let e = if self.at_kw(K::If) {
                self.parse_if()
            } else {
                let block = self.parse_block();
                let span = block.span;
                Expr {
                    kind: ExprKind::Block(block),
                    span,
                }
            };
            Some(Box::new(e))
        } else {
            None
        };
        let span = start.to(self.prev_span);
        Expr {
            kind: ExprKind::If {
                cond: Box::new(cond),
                then,
                else_,
            },
            span,
        }
    }

    fn parse_match(&mut self) -> Expr {
        let start = self.bump().span;
        let scrutinee = self.parse_expr_no_struct();
        let mut arms = Vec::new();
        if self.open(&T::LBrace, true) {
            self.with_no_struct(false, |p| {
                loop {
                    while matches!(
                        p.tokens[p.pos].kind,
                        T::Newline | T::Semi | T::Comma | T::DocComment(_)
                    ) {
                        p.pos += 1;
                        p.after_continuation = false;
                    }
                    if matches!(p.peek(), T::RBrace | T::Eof) {
                        break;
                    }
                    let before = p.pos;
                    let arm_start = p.peek_span();
                    let pat = p.parse_pattern();
                    let guard = if p.eat_kw(K::If) {
                        Some(p.parse_expr())
                    } else {
                        None
                    };
                    let body = if p.expect(&T::FatArrow) {
                        p.parse_expr()
                    } else {
                        Expr {
                            kind: ExprKind::Error,
                            span: p.peek_span(),
                        }
                    };
                    let span = arm_start.to(p.prev_span);
                    arms.push(Arm {
                        pat,
                        guard,
                        body,
                        span,
                    });
                    // An arm ends at a newline, `,`, `;` or the closing `}`.
                    let mut i = p.pos;
                    while matches!(p.tokens[i].kind, T::DocComment(_)) {
                        i += 1;
                    }
                    if !matches!(
                        p.tokens[i].kind,
                        T::Newline | T::Comma | T::Semi | T::RBrace | T::Eof
                    ) {
                        p.error_expected("end of line after the match arm");
                        p.recover_to_stmt_end();
                    }
                    p.ensure_progress(before);
                }
            });
        }
        self.close(&T::RBrace);
        let span = start.to(self.prev_span);
        Expr {
            kind: ExprKind::Match {
                scrutinee: Box::new(scrutinee),
                arms,
            },
            span,
        }
    }

    // ---- patterns -----------------------------------------------------------

    pub fn parse_pattern(&mut self) -> Pat {
        let first = self.parse_single_pattern();
        if !self.at(&T::Pipe) {
            return first;
        }
        let mut alts = vec![first];
        while self.eat(&T::Pipe) {
            alts.push(self.parse_single_pattern());
        }
        let span = alts[0].span.to(self.prev_span);
        Pat {
            kind: PatKind::Or(alts),
            span,
        }
    }

    fn parse_single_pattern(&mut self) -> Pat {
        let start = self.peek_span();
        let kind = match self.peek() {
            T::Ident(name) if name == "_" => {
                self.bump();
                PatKind::Wild
            }
            T::Keyword(K::Var) => {
                self.bump();
                match self.ident("a name") {
                    Some(name) => PatKind::Ident { name, mutable: true },
                    None => PatKind::Error,
                }
            }
            T::Ident(_) => {
                let mut path = vec![self.ident("a name").expect("at an identifier")];
                while self.at(&T::Dot) && matches!(self.nth(1), T::Ident(_)) {
                    self.bump();
                    path.push(self.ident("a name").expect("checked"));
                }
                if self.at(&T::LParen) {
                    let name = path.pop().expect("non-empty");
                    PatKind::Variant {
                        dot: false,
                        path,
                        name,
                        args: Some(self.parse_pattern_list()),
                    }
                } else if self.at(&T::LBrace) {
                    self.parse_struct_pattern(path)
                } else if path.len() > 1 {
                    let name = path.pop().expect("non-empty");
                    PatKind::Variant {
                        dot: false,
                        path,
                        name,
                        args: None,
                    }
                } else {
                    PatKind::Ident {
                        name: path.pop().expect("one"),
                        mutable: false,
                    }
                }
            }
            T::Dot => {
                self.bump();
                match self.ident("a variant name") {
                    Some(name) => {
                        let args = if self.at(&T::LParen) {
                            Some(self.parse_pattern_list())
                        } else {
                            None
                        };
                        PatKind::Variant {
                            dot: true,
                            path: Vec::new(),
                            name,
                            args,
                        }
                    }
                    None => PatKind::Error,
                }
            }
            T::LParen => {
                let mut items = self.parse_pattern_list();
                if items.len() == 1 {
                    // `(p)` is just `p`; a one-element tuple pattern isn't in M1.
                    return items.pop().expect("one");
                }
                PatKind::Tuple(items)
            }
            T::Error
            | T::Number(_)
            | T::Quantity(..)
            | T::Str(_)
            | T::Char(_)
            | T::Minus
            | T::Keyword(K::True | K::False) => {
                let lo = self.parse_pattern_literal();
                match self.peek() {
                    T::DotDot | T::DotDotEq => {
                        let inclusive = self.bump().kind == T::DotDotEq;
                        let hi = self.parse_pattern_literal();
                        PatKind::Range { lo, hi, inclusive }
                    }
                    _ => PatKind::Literal(lo),
                }
            }
            _ => {
                self.error_expected("a pattern");
                PatKind::Error
            }
        };
        Pat {
            kind,
            span: start.to(self.prev_span),
        }
    }

    fn parse_pattern_literal(&mut self) -> Expr {
        let start = self.peek_span();
        if self.eat(&T::Minus) {
            let inner = self.parse_primary();
            let span = start.to(inner.span);
            return Expr {
                kind: ExprKind::Unary {
                    op: UnOp::Neg,
                    expr: Box::new(inner),
                },
                span,
            };
        }
        match self.peek() {
            T::Error
            | T::Number(_)
            | T::Quantity(..)
            | T::Str(_)
            | T::Char(_)
            | T::Keyword(K::True | K::False) => self.parse_primary(),
            _ => {
                self.error_expected("a literal");
                Expr {
                    kind: ExprKind::Error,
                    span: start,
                }
            }
        }
    }

    fn parse_pattern_list(&mut self) -> Vec<Pat> {
        self.open(&T::LParen, false);
        let mut items = Vec::new();
        while !matches!(self.peek(), T::RParen | T::Eof) {
            let before = self.pos;
            items.push(self.parse_pattern());
            if !self.eat(&T::Comma) && !self.at(&T::RParen) {
                self.error_expected("`,` or `)`");
                self.ensure_progress(before);
                break;
            }
        }
        self.close(&T::RParen);
        items
    }

    fn parse_struct_pattern(&mut self, path: Vec<Ident>) -> PatKind {
        self.open(&T::LBrace, false);
        let mut fields = Vec::new();
        let mut rest = false;
        while !matches!(self.peek(), T::RBrace | T::Eof) {
            let before = self.pos;
            if self.eat(&T::DotDot) {
                rest = true;
            } else if let Some(name) = self.ident("a field name") {
                let pat = if self.eat(&T::Colon) {
                    Some(self.parse_pattern())
                } else {
                    None
                };
                fields.push(FieldPat { name, pat });
            }
            if !self.eat(&T::Comma) && !self.at(&T::RBrace) {
                self.error_expected("`,` or `}`");
                self.ensure_progress(before);
                break;
            }
        }
        self.close(&T::RBrace);
        PatKind::Struct { path, fields, rest }
    }

    // ---- types ----------------------------------------------------------------

    pub fn parse_type(&mut self) -> Type {
        let start = self.peek_span();
        let mut ty = match self.peek() {
            // `dyn Shape` (SPEC F.12).
            T::Keyword(K::Dyn) => {
                self.bump();
                match self.ident("a trait") {
                    Some(name) => {
                        if self.at(&T::Lt) {
                            let at = self.peek_span();
                            self.error(
                                "E0190",
                                "trait objects of generic traits are not supported yet",
                                at,
                                "type arguments",
                                Some("pass a generic function with a bound instead, as in `fn f<C: Convert<Celsius>>(c: &C)`"),
                            );
                            self.trait_args();
                        }
                        Type {
                            span: start.to(self.prev_span),
                            kind: TypeKind::Dyn(name),
                        }
                    }
                    None => Type {
                        span: start,
                        kind: TypeKind::Error,
                    },
                }
            }
            T::Amp => {
                self.bump();
                let mutable = self.eat_kw(K::Var);
                let inner = self.parse_type();
                Type {
                    span: start.to(inner.span),
                    kind: TypeKind::Ref {
                        mutable,
                        inner: Box::new(inner),
                    },
                }
            }
            T::LBracket => {
                self.open(&T::LBracket, false);
                let elem = self.parse_type();
                let kind = if self.eat(&T::Semi) {
                    let len = self.parse_expr();
                    TypeKind::Array {
                        elem: Box::new(elem),
                        len: Box::new(len),
                    }
                } else {
                    TypeKind::Slice(Box::new(elem))
                };
                self.close(&T::RBracket);
                Type {
                    kind,
                    span: start.to(self.prev_span),
                }
            }
            T::Keyword(K::Fn) => {
                self.bump();
                self.open(&T::LParen, false);
                let mut params = Vec::new();
                while !matches!(self.peek(), T::RParen | T::Eof) {
                    let before = self.pos;
                    params.push(self.parse_type());
                    if !self.eat(&T::Comma) && !self.at(&T::RParen) {
                        self.error_expected("`,` or `)`");
                        self.ensure_progress(before);
                        break;
                    }
                }
                self.close(&T::RParen);
                let ret = if self.eat(&T::Arrow) {
                    Some(Box::new(self.parse_type()))
                } else {
                    None
                };
                return Type {
                    kind: TypeKind::Fn { params, ret },
                    span: start.to(self.prev_span),
                };
            }
            T::LParen => {
                self.open(&T::LParen, false);
                let mut items = Vec::new();
                while !matches!(self.peek(), T::RParen | T::Eof) {
                    let before = self.pos;
                    items.push(self.parse_type());
                    if !self.eat(&T::Comma) && !self.at(&T::RParen) {
                        self.error_expected("`,` or `)`");
                        self.ensure_progress(before);
                        break;
                    }
                }
                self.close(&T::RParen);
                Type {
                    kind: TypeKind::Tuple(items),
                    span: start.to(self.prev_span),
                }
            }
            T::Ident(_) | T::Keyword(K::SelfType) => {
                let mut segments = vec![self.type_segment()];
                while self.at(&T::Dot) && matches!(self.nth(1), T::Ident(_)) {
                    self.bump();
                    segments.push(self.type_segment());
                }
                let args = if self.at(&T::Lt) {
                    self.parse_generic_args()
                } else {
                    Vec::new()
                };
                Type {
                    kind: TypeKind::Path { segments, args },
                    span: start.to(self.prev_span),
                }
            }
            _ => {
                self.error_expected("a type");
                return Type {
                    kind: TypeKind::Error,
                    span: start,
                };
            }
        };
        // Suffixes: `T?` and `T range lo..hi`.
        loop {
            if self.at(&T::Question) {
                self.bump();
                ty = Type {
                    span: ty.span.to(self.prev_span),
                    kind: TypeKind::Option(Box::new(ty)),
                };
            } else if matches!(self.peek(), T::Ident(w) if w == "range") {
                self.bump();
                let lo = self.parse_prefix();
                let inclusive = match self.peek() {
                    T::DotDot => false,
                    T::DotDotEq => true,
                    _ => {
                        self.error_expected("`..` or `..=`");
                        return Type {
                            kind: TypeKind::Error,
                            span: ty.span.to(self.prev_span),
                        };
                    }
                };
                self.bump();
                let hi = self.parse_prefix();
                ty = Type {
                    span: ty.span.to(hi.span),
                    kind: TypeKind::Range {
                        base: Box::new(ty),
                        lo: Box::new(lo),
                        hi: Box::new(hi),
                        inclusive,
                    },
                };
            } else {
                return ty;
            }
        }
    }

    fn type_segment(&mut self) -> Ident {
        let span = self.peek_span();
        if self.eat(&T::Keyword(K::SelfType)) {
            return Ident {
                name: "Self".into(),
                span,
            };
        }
        self.ident("a type name").unwrap_or(Ident {
            name: String::new(),
            span,
        })
    }

    /// A trait's type arguments, `<Celsius>` in `Convert<Celsius>` (SPEC
    /// F.14): none if there's no `<`.
    fn trait_args(&mut self) -> Vec<Type> {
        if !self.at(&T::Lt) {
            return Vec::new();
        }
        let mut out = Vec::new();
        for a in self.parse_generic_args() {
            match a {
                GenericArg::Type(t) => out.push(t),
                GenericArg::Const(e) => self.error(
                    "E0202",
                    "a trait takes only type arguments",
                    e.span,
                    "not a type",
                    None,
                ),
                GenericArg::Named { name, .. } | GenericArg::In(name) => self.error(
                    "E0202",
                    "a trait takes only type arguments",
                    name.span,
                    "not a type",
                    None,
                ),
            }
        }
        out
    }

    fn parse_generic_args(&mut self) -> Vec<GenericArg> {
        self.open(&T::Lt, false);
        let mut args = Vec::new();
        // `pending_gt` first: after an inner list's `>>`, a `peek` here,
        // inside this list, would skip the line break that ends the type.
        while !self.pending_gt && !matches!(self.peek(), T::Gt | T::Shr | T::Eof) {
            let before = self.pos;
            let arg = if matches!(self.peek(), T::Ident(_)) && *self.nth(1) == T::Eq {
                let name = self.ident("a name").expect("checked");
                self.bump();
                // `exhausted = raise`: the keyword, as a policy's name.
                let value = if self.at_kw(K::Raise) && matches!(self.nth(1), T::Comma | T::Gt | T::Shr) {
                    let span = self.peek_span();
                    self.bump();
                    Expr {
                        kind: ExprKind::Name(Ident {
                            name: "raise".into(),
                            span,
                        }),
                        span,
                    }
                } else {
                    self.parse_prefix()
                };
                GenericArg::Named { name, value }
            } else if self.at_kw(K::In) {
                self.bump();
                match self.ident("a heap name") {
                    Some(heap) => GenericArg::In(heap),
                    None => break,
                }
            } else if matches!(self.peek(), T::Number(_) | T::Quantity(..) | T::LBrace | T::Minus) {
                GenericArg::Const(self.parse_prefix())
            } else {
                GenericArg::Type(self.parse_type())
            };
            args.push(arg);
            if !self.pending_gt && !self.eat(&T::Comma) && !matches!(self.peek(), T::Gt | T::Shr) {
                self.error_expected("`,` or `>`");
                self.ensure_progress(before);
                break;
            }
        }
        self.pop_bracket();
        self.expect_gt();
        args
    }

    /// Closes a generic argument list, splitting `>>` into two `>`.
    fn expect_gt(&mut self) {
        if self.pending_gt {
            self.pending_gt = false;
            return;
        }
        match self.peek() {
            T::Gt => {
                self.bump();
            }
            T::Shr => {
                self.bump();
                self.pending_gt = true;
                // Closing two argument lists, `>>` ends the type: it's not
                // the shift that would carry the line on.
                self.after_continuation = false;
            }
            _ => self.error_expected("`>`"),
        }
    }
}

/// `Name` or `a.b.Name`: something that can name a struct type.
fn is_type_path(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Name(_) => true,
        ExprKind::Field { base, .. } => is_type_path(base),
        _ => false,
    }
}
