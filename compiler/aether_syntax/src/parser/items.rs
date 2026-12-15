//! Items: imports, `const`, `comptime assert`, `type`, `struct`, `enum`,
//! `fn`, `extend` and attributes (SPEC.md section 3).
//!
//! Item headers follow newline rule 4 (SPEC 2.6): from an item's first
//! attribute or keyword to its opening `{`, newlines are ignored, so
//! signatures can span lines. Items without a body (`const`, `type`,
//! `comptime assert`, `import`) end at the newline.

use aether_diag::Diagnostic;

use super::Parser;
use crate::ast::*;
use crate::source::{SourceFile, Span};
use crate::token::{Keyword as K, Token, TokenKind as T};

/// Parses a whole file.
pub fn parse_file(file: &SourceFile, tokens: &[Token]) -> (File, Vec<Diagnostic>) {
    let mut p = Parser::new(file, tokens);
    let mut imports = Vec::new();
    let mut items = Vec::new();
    loop {
        p.skip_separators();
        if *p.peek() == T::Eof {
            break;
        }
        let before = p.pos;
        if p.at_kw(K::Import) {
            imports.push(p.parse_import());
            p.expect_item_end(false);
        } else {
            items.push(p.parse_item(false));
            items.append(&mut p.extra_items);
        }
        p.ensure_progress(before);
    }
    (File { imports, items }, p.errors)
}

/// Item keywords for features outside M1 (`E0190`).
fn not_in_m1(kw: K) -> Option<&'static str> {
    Some(match kw {
        K::Static => "`static` items are not in M1; use `const`, or `state` inside a task",
        K::Unit | K::Quantity => "user-defined units and quantities are not in M1",
        K::Protocol | K::Schema | K::Service | K::Message => "this item is planned for a later milestone",
        K::Unsafe => "`unsafe` is not supported yet",
        K::Interrupt | K::Bus | K::Link => "this hardware item is planned for after M1",
        K::Test => "`test` items are not in M1",
        _ => return None,
    })
}

/// Whether a token at the start of a line begins an item; used for recovery.
fn starts_item(kind: &T) -> bool {
    match kind {
        T::At => true,
        T::Keyword(kw) => {
            matches!(
                kw,
                K::Device
                    | K::Board
                    | K::Packet
                    | K::Pub
                    | K::Fn
                    | K::Async
                    | K::Struct
                    | K::Enum
                    | K::Const
                    | K::Type
                    | K::Comptime
                    | K::Import
                    | K::Extend
                    | K::Trait
                    | K::Impl
                    | K::Let
                    | K::Var
                    | K::System
                    | K::Task
            ) || not_in_m1(*kw).is_some()
        }
        _ => false,
    }
}

impl<'a> Parser<'a> {
    /// Runs `f` with newlines ignored, for an item header (rule 4).
    pub(super) fn header<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        self.newline_stack.push(false);
        self.open_spans.push(Span::default());
        let r = f(self);
        self.pop_bracket();
        r
    }

    /// After an item: a newline, `;`, the end of the file, or the `}` of an
    /// enclosing `extend`.
    fn expect_item_end(&mut self, nested: bool) {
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
                self.recover(nested);
            }
        }
    }

    fn recover(&mut self, nested: bool) {
        if nested {
            self.recover_to_stmt_end();
        } else {
            self.recover_to_item();
        }
    }

    /// Skips to the next line whose first token, in column 1, starts an item.
    fn recover_to_item(&mut self) {
        loop {
            let tok = &self.tokens[self.pos];
            if tok.kind == T::Eof {
                return;
            }
            if self.pos > 0
                && self.tokens[self.pos - 1].kind == T::Newline
                && starts_item(&tok.kind)
                && self.file.line_col(tok.span.lo).1 == 1
            {
                self.after_continuation = false;
                return;
            }
            self.pos += 1;
        }
    }

    /// Skips an item we don't parse: up to the `}` matching its first `{`,
    /// or to the next item if it has no braces.
    fn skip_item(&mut self) {
        let mut depth = 0usize;
        // Step past the item's keyword, which would otherwise match below.
        self.skip_trivia();
        self.pos += 1;
        loop {
            let tok = &self.tokens[self.pos];
            match tok.kind {
                T::Eof => return,
                T::LBrace => depth += 1,
                T::RBrace if depth > 0 => {
                    depth -= 1;
                    if depth == 0 {
                        self.pos += 1;
                        self.after_continuation = false;
                        return;
                    }
                }
                _ if depth == 0
                    && self.tokens[self.pos - 1].kind == T::Newline
                    && starts_item(&tok.kind)
                    && self.file.line_col(tok.span.lo).1 == 1 =>
                {
                    return;
                }
                _ => {}
            }
            self.pos += 1;
        }
    }

    fn parse_import(&mut self) -> Import {
        let start = self.bump().span;
        let mut path = Vec::new();
        let mut names = Vec::new();
        if let Some(first) = self.ident("a module name") {
            path.push(first);
            while self.eat(&T::Dot) {
                if self.at(&T::LBrace) {
                    self.open(&T::LBrace, false);
                    while !matches!(self.peek(), T::RBrace | T::Eof) {
                        let before = self.pos;
                        if let Some(name) = self.ident("a name to import") {
                            names.push(name);
                        }
                        if !self.eat(&T::Comma) && !self.at(&T::RBrace) {
                            self.error_expected("`,` or `}`");
                            self.ensure_progress(before);
                            break;
                        }
                    }
                    self.close(&T::RBrace);
                    break;
                }
                if self.at(&T::Star) {
                    let span = self.bump().span;
                    self.error(
                        "E0190",
                        "`*` imports are not in M1",
                        span,
                        "glob import",
                        Some("name the items: `import a.{B, C}`"),
                    );
                    break;
                }
                match self.ident("a module or item name") {
                    Some(seg) => path.push(seg),
                    None => break,
                }
            }
        }
        if self.at_kw(K::As) {
            let span = self.bump().span;
            self.error(
                "E0190",
                "renaming imports with `as` is not in M1",
                span,
                "rename",
                None,
            );
            self.ident("a name");
        }
        Import {
            path,
            names,
            span: start.to(self.prev_span),
        }
    }

    pub(super) fn parse_attribute(&mut self) -> Attribute {
        let start = self.bump().span;
        let name = self.ident("an attribute name").unwrap_or(Ident {
            name: String::new(),
            span: start,
        });
        let mut args = Vec::new();
        if self.at(&T::LParen) {
            self.open(&T::LParen, false);
            while !matches!(self.peek(), T::RParen | T::Eof) {
                let before = self.pos;
                // `name = value`; the name may be a keyword, as in `@budget(pool = 16 KiB)`.
                let arg_name = match self.peek() {
                    T::Ident(_) | T::Keyword(_) if *self.nth(1) == T::Eq => {
                        let tok = self.bump();
                        let text = match &tok.kind {
                            T::Ident(s) => s.clone(),
                            T::Keyword(k) => k.as_str().to_string(),
                            _ => unreachable!(),
                        };
                        self.bump();
                        Some(Ident {
                            name: text,
                            span: tok.span,
                        })
                    }
                    _ => None,
                };
                let value = self.parse_expr();
                args.push(Arg {
                    name: arg_name,
                    value,
                });
                if !self.eat(&T::Comma) && !self.at(&T::RParen) {
                    self.error_expected("`,` or `)`");
                    self.ensure_progress(before);
                    break;
                }
            }
            self.close(&T::RParen);
        }
        Attribute {
            name,
            args,
            span: start.to(self.prev_span),
        }
    }

    /// One item. `nested` is true inside `extend`, where recovery must stop
    /// at the closing `}` instead of looking for the next top-level item.
    pub(super) fn parse_item(&mut self, nested: bool) -> Item {
        let start = self.peek_span();
        let mut attrs = Vec::new();
        while self.at(&T::At) {
            attrs.push(self.parse_attribute());
            // Attributes may sit on their own lines above the item.
            while matches!(self.tokens[self.pos].kind, T::Newline | T::DocComment(_)) {
                self.pos += 1;
            }
            self.after_continuation = false;
        }
        let is_pub = self.eat_kw(K::Pub);
        let errors_before = self.errors.len();
        let kind = match self.peek() {
            T::Keyword(K::Const) => {
                self.bump();
                let name = self.ident("a constant name");
                let ty = if self.eat(&T::Colon) {
                    Some(self.parse_type())
                } else {
                    None
                };
                self.expect(&T::Eq);
                let value = self.parse_expr();
                match name {
                    Some(name) => ItemKind::Const { name, ty, value },
                    None => ItemKind::Error,
                }
            }
            T::Keyword(K::Comptime) => {
                self.bump();
                if self.expect_kw(K::Assert) {
                    ItemKind::ComptimeAssert(self.parse_expr())
                } else {
                    ItemKind::Error
                }
            }
            T::Keyword(K::Type) => {
                self.bump();
                let name = self.ident("a type name");
                self.expect(&T::Eq);
                let ty = self.parse_type();
                match name {
                    Some(name) => ItemKind::TypeAlias { name, ty },
                    None => ItemKind::Error,
                }
            }
            T::Keyword(K::Struct) => self.parse_struct(),
            T::Keyword(K::Enum) => self.parse_enum(),
            T::Keyword(K::Fn) => match self.parse_fn() {
                Some(f) => ItemKind::Fn(f),
                None => ItemKind::Error,
            },
            T::Keyword(K::Async) if matches!(self.nth(1), T::Keyword(K::Fn)) => {
                self.bump();
                match self.parse_fn() {
                    Some(f) => ItemKind::Fn(FnDecl { is_async: true, ..f }),
                    None => ItemKind::Error,
                }
            }
            T::Keyword(K::Extend) => self.parse_extend(),
            T::Keyword(K::Impl) if !nested => self.parse_impl(),
            T::Keyword(K::Trait) if !nested => self.parse_trait(),
            T::Keyword(K::Extern) if !nested => match self.parse_extern(&attrs, is_pub, start) {
                Some(kind) => kind,
                None => ItemKind::Error,
            },
            T::Keyword(K::Device) => self.parse_device(),
            T::Keyword(K::Board) => self.parse_board(),
            T::Keyword(K::Packet) => self.parse_packet(),
            T::Keyword(K::System) => self.parse_system(),
            T::Keyword(K::Task) => {
                let span = self.peek_span();
                self.error(
                    "E0101",
                    "a task must be inside a `system`",
                    span,
                    "task outside a system",
                    Some("declare tasks in a system: `system Name { task ... }`"),
                );
                self.skip_item();
                return Item {
                    attrs,
                    is_pub,
                    kind: ItemKind::Error,
                    span: start.to(self.prev_span),
                };
            }
            T::Keyword(kw) if not_in_m1(*kw).is_some() => {
                let kw = *kw;
                let span = self.peek_span();
                self.error(
                    "E0190",
                    format!("`{}` is not supported yet", kw.as_str()),
                    span,
                    "not in M1",
                    not_in_m1(kw),
                );
                self.skip_item();
                return Item {
                    attrs,
                    is_pub,
                    kind: ItemKind::Error,
                    span: start.to(self.prev_span),
                };
            }
            T::Keyword(K::Let | K::Var) => {
                let span = self.peek_span();
                self.error(
                    "E0101",
                    "expected an item, found a variable declaration",
                    span,
                    "not allowed outside a function",
                    Some("values at the top of a file are `const`"),
                );
                self.bump();
                self.recover(nested);
                return Item {
                    attrs,
                    is_pub,
                    kind: ItemKind::Error,
                    span: start.to(self.prev_span),
                };
            }
            _ => {
                self.error_expected("an item");
                self.recover(nested);
                return Item {
                    attrs,
                    is_pub,
                    kind: ItemKind::Error,
                    span: start.to(self.prev_span),
                };
            }
        };
        let span = start.to(self.prev_span);
        if self.errors.len() > errors_before {
            // The error already said what went wrong; resume at the next item.
            self.recover(nested);
        } else {
            self.expect_item_end(nested);
        }
        Item {
            attrs,
            is_pub,
            kind,
            span,
        }
    }

    /// `<T>` after an item name: generics on user items are not in M1.
    pub(super) fn reject_generics(&mut self, what: &str) {
        if !self.at(&T::Lt) {
            return;
        }
        let span = self.peek_span();
        self.error(
            "E0190",
            format!("generic parameters on {what} are not supported yet"),
            span,
            "generic parameters",
            Some("M1 has generics only on built-in types such as `Vec` and `Channel`"),
        );
        let mut depth = 0;
        loop {
            match self.peek() {
                T::Lt => depth += 1,
                T::Gt => depth -= 1,
                T::Shr => depth -= 2,
                T::Eof | T::LBrace | T::LParen => return,
                _ => {}
            }
            self.bump();
            if depth <= 0 {
                return;
            }
        }
    }

    /// Fields or variants: one per line or `;`, until `}`. `each` parses
    /// one entry and returns false if it failed.
    pub(super) fn member_list(&mut self, mut each: impl FnMut(&mut Self) -> bool) {
        if !self.open(&T::LBrace, true) {
            self.pop_bracket();
            return;
        }
        loop {
            self.skip_separators();
            if matches!(self.peek(), T::RBrace | T::Eof) {
                break;
            }
            let before = self.pos;
            if each(self) {
                let next = &self.tokens[self.pos].kind;
                if !matches!(next, T::Newline | T::Semi | T::RBrace | T::Eof | T::DocComment(_)) {
                    if *next == T::Comma {
                        let span = self.tokens[self.pos].span;
                        self.error(
                            "E0101",
                            "members are separated by new lines or `;`, not `,`",
                            span,
                            "write `;` or start a new line",
                            None,
                        );
                        self.pos += 1;
                    } else {
                        self.error_expected("end of line");
                        self.recover_to_stmt_end();
                    }
                }
            } else {
                self.recover_to_stmt_end();
            }
            self.ensure_progress(before);
        }
        self.close(&T::RBrace);
    }

    fn parse_struct(&mut self) -> ItemKind {
        let name = self.header(|p| {
            p.bump();
            let name = p.ident("a struct name");
            let generics = p.parse_generics();
            name.map(|n| (n, generics))
        });
        let mut fields = Vec::new();
        self.member_list(|p| {
            let is_pub = p.eat_kw(K::Pub);
            let Some(name) = p.ident("a field name") else {
                return false;
            };
            if !p.expect(&T::Colon) {
                return false;
            }
            let ty = p.parse_type();
            fields.push(FieldDef { is_pub, name, ty });
            true
        });
        match name {
            Some((name, generics)) => ItemKind::Struct {
                name,
                generics,
                fields,
            },
            None => ItemKind::Error,
        }
    }

    fn parse_enum(&mut self) -> ItemKind {
        let name = self.header(|p| {
            p.bump();
            let name = p.ident("an enum name");
            let generics = p.parse_generics();
            name.map(|n| (n, generics))
        });
        let mut variants = Vec::new();
        self.member_list(|p| {
            let Some(name) = p.ident("a variant name") else {
                return false;
            };
            let mut payload = Vec::new();
            if p.at(&T::LParen) {
                p.open(&T::LParen, false);
                while !matches!(p.peek(), T::RParen | T::Eof) {
                    let before = p.pos;
                    payload.push(p.parse_type());
                    if !p.eat(&T::Comma) && !p.at(&T::RParen) {
                        p.error_expected("`,` or `)`");
                        p.ensure_progress(before);
                        break;
                    }
                }
                p.close(&T::RParen);
            } else if p.at(&T::LBrace) {
                let span = p.peek_span();
                p.error(
                    "E0190",
                    "variants with named fields are not supported yet",
                    span,
                    "named fields",
                    Some("use positional payloads: `Fault(Code, UInt8)`"),
                );
                return false;
            }
            let value = if p.eat(&T::Eq) { Some(p.parse_expr()) } else { None };
            variants.push(VariantDef { name, payload, value });
            true
        });
        match name {
            Some((name, generics)) => ItemKind::Enum {
                name,
                generics,
                variants,
            },
            None => ItemKind::Error,
        }
    }

    fn parse_extend(&mut self) -> ItemKind {
        let (ty, generics) = self.header(|p| {
            p.bump();
            let ty = p.ident("a type name");
            (ty, p.parse_generics())
        });
        let items = self.methods("extend");
        match ty {
            Some(ty) => ItemKind::Extend {
                ty,
                generics,
                items,
                trait_: None,
                trait_args: Vec::new(),
            },
            None => ItemKind::Error,
        }
    }

    /// `impl Shape for Square { ... }`, and `impl Shape for Pair<A, B>`
    /// with the type's parameters named as in `extend`.
    fn parse_impl(&mut self) -> ItemKind {
        let header = self.header(|p| {
            p.bump();
            if p.at(&T::Lt) {
                let span = p.peek_span();
                p.error(
                    "E0101",
                    "`impl` takes no parameters before the trait",
                    span,
                    "parameters here",
                    Some("name the type's parameters after it, as in `impl Shape for Pair<A, B>`"),
                );
                p.parse_generics();
            }
            let trait_ = p.ident("a trait name");
            let trait_args = p.trait_args();
            if !p.eat_kw(K::For) {
                let span = p.peek_span();
                p.error(
                    "E0101",
                    "expected `for` and a type after the trait",
                    span,
                    "expected `for`",
                    Some("write `impl Trait for Type { ... }`; to add methods that aren't a trait's, use `extend Type { ... }`"),
                );
                return None;
            }
            let ty = p.ident("a type name");
            Some((trait_, trait_args, ty, p.parse_generics()))
        });
        let items = self.methods("impl");
        match header {
            Some((Some(trait_), trait_args, Some(ty), generics)) => ItemKind::Extend {
                ty,
                generics,
                items,
                trait_: Some(trait_),
                trait_args,
            },
            _ => ItemKind::Error,
        }
    }

    /// `trait Shape { fn area(&self) -> Int32 ... }`: signatures without
    /// bodies.
    fn parse_trait(&mut self) -> ItemKind {
        let (name, generics) = self.header(|p| {
            p.bump();
            let name = p.ident("a trait name");
            (name, p.parse_generics())
        });
        let mut items = Vec::new();
        if self.open(&T::LBrace, true) {
            loop {
                self.skip_separators();
                if matches!(self.peek(), T::RBrace | T::Eof) {
                    break;
                }
                let before = self.pos;
                let start = self.peek_span();
                match self.peek() {
                    T::Keyword(K::Fn) => {
                        if let Some(f) = self.trait_fn() {
                            let span = start.to(self.prev_span);
                            items.push(Item {
                                attrs: Vec::new(),
                                is_pub: false,
                                kind: ItemKind::Fn(f),
                                span,
                            });
                        }
                        // The signature's header may have read past the
                        // line's end already.
                        if !matches!(self.tokens[self.pos - 1].kind, T::Newline) {
                            self.expect_item_end(true);
                        }
                    }
                    T::Keyword(K::Type) => {
                        self.bump();
                        let name = self.ident("a type name");
                        if matches!(self.peek(), T::Colon | T::Eq) {
                            let span = self.peek_span();
                            let n = name.as_ref().map_or("Output", |n| n.name.as_str());
                            let (what, help) = if self.at(&T::Colon) {
                                (
                                    "bounds on an associated type",
                                    format!("bound it where it's used, as in `where T.{n}: Debug`"),
                                )
                            } else {
                                (
                                    "default associated types",
                                    format!("name the type in each `impl`: `type {n} = ...`"),
                                )
                            };
                            self.error(
                                "E0190",
                                format!("{what} are not supported yet"),
                                span,
                                "here",
                                Some(&help),
                            );
                            self.recover(true);
                        } else {
                            if let Some(name) = name {
                                items.push(Item {
                                    attrs: Vec::new(),
                                    is_pub: false,
                                    kind: ItemKind::AssocType { name },
                                    span: start.to(self.prev_span),
                                });
                            }
                            self.expect_item_end(true);
                        }
                    }
                    _ => {
                        self.error(
                            "E0101",
                            "only method signatures and associated types can go in a trait",
                            start,
                            "not a method signature",
                            Some("write `fn name(&self, ...) -> Type`, without a body"),
                        );
                        self.recover(true);
                    }
                }
                self.ensure_progress(before);
            }
            self.close(&T::RBrace);
        } else {
            self.pop_bracket();
        }
        match name {
            Some(name) => ItemKind::Trait {
                name,
                generics,
                items,
            },
            None => ItemKind::Error,
        }
    }

    /// A trait's method: a signature, ended by the line.
    fn trait_fn(&mut self) -> Option<FnDecl> {
        let (name, generics, self_param, params, ret, effects) = self.header(|p| {
            p.bump();
            p.parse_sig()
        });
        let body_span = self.peek_span();
        // A body is the default, for implementations that leave the
        // method out (SPEC F.5).
        let has_body = self.at(&T::LBrace);
        let body = if has_body {
            self.parse_block()
        } else {
            Block {
                stmts: Vec::new(),
                span: body_span,
            }
        };
        Some(FnDecl {
            is_async: false,
            extern_js: false,
            extern_rt: false,
            name: name?,
            generics,
            self_param,
            params,
            ret,
            effects,
            where_: Vec::new(),
            body,
            has_body,
        })
    }

    /// The functions of an `extend` or `impl` block.
    fn methods(&mut self, block: &str) -> Vec<Item> {
        let mut items = Vec::new();
        if self.open(&T::LBrace, true) {
            loop {
                self.skip_separators();
                if matches!(self.peek(), T::RBrace | T::Eof) {
                    break;
                }
                let before = self.pos;
                let item = self.parse_item(true);
                // An `impl` names its trait's associated types:
                // `type Output = Celsius`.
                let alias = block == "impl" && matches!(item.kind, ItemKind::TypeAlias { .. });
                if !alias && !matches!(item.kind, ItemKind::Fn(_) | ItemKind::Error) {
                    let help = if matches!(item.kind, ItemKind::TypeAlias { .. }) {
                        "an associated type goes in an `impl` of a trait that declares it".to_string()
                    } else {
                        format!("declare it outside the `{block}` block")
                    };
                    let what = if block == "impl" {
                        "functions and associated types"
                    } else {
                        "functions"
                    };
                    self.error(
                        "E0101",
                        format!("only {what} can go in `{block}`"),
                        item.span,
                        "not a function",
                        Some(&help),
                    );
                }
                items.push(item);
                self.ensure_progress(before);
            }
            self.close(&T::RBrace);
        } else {
            self.pop_bracket();
        }
        items
    }

    /// `extern "js" { fn f(...) -> T uses ... }`: each function becomes an
    /// item of its own, with the block's attributes. The first is returned;
    /// the rest wait in `extra_items`. `extern "rt"` is the same for the
    /// runtime's functions; the type checker allows it only in standard
    /// modules.
    fn parse_extern(&mut self, attrs: &[Attribute], is_pub: bool, start: Span) -> Option<ItemKind> {
        self.bump();
        let abi_span = self.peek_span();
        let runtime = match self.peek() {
            T::Str(s) if s == "js" || s == "rt" => {
                let rt = s == "rt";
                self.bump();
                rt
            }
            T::Str(s) => {
                let s = s.clone();
                self.error(
                    "E0190",
                    format!("`extern \"{s}\"` is not supported yet"),
                    abi_span,
                    "not supported",
                    Some("only `extern \"js\"` is supported, for web pages"),
                );
                self.skip_item();
                return None;
            }
            _ => {
                self.error_expected("the foreign language, as in `extern \"js\"`");
                return None;
            }
        };
        let mut fns = Vec::new();
        self.member_list(|p| {
            let fstart = p.peek_span();
            if !p.at_kw(K::Fn) {
                p.error_expected("a function declaration: `fn name(...) -> T`");
                return false;
            }
            p.bump();
            let (name, generics, self_param, params, ret, effects) = p.parse_sig();
            let Some(name) = name else { return false };
            if let Some(g) = generics.first() {
                p.error(
                    "E0101",
                    "a function in an `extern` block can't be generic",
                    g.name.span,
                    "a type parameter",
                    None,
                );
            }
            if self_param.is_some() {
                p.error(
                    "E0101",
                    "a JavaScript function has no `self`",
                    name.span,
                    "declared with `self`",
                    None,
                );
            }
            let span = fstart.to(p.prev_span);
            if p.at(&T::LBrace) {
                let at = p.peek_span();
                p.error(
                    "E0101",
                    "a function in an `extern \"js\"` block has no body",
                    at,
                    "a body",
                    Some("its body is the JavaScript function; declare it here and write it in the module"),
                );
                return false;
            }
            fns.push(Item {
                attrs: attrs.to_vec(),
                is_pub,
                kind: ItemKind::Fn(FnDecl {
                    is_async: false,
                    extern_js: !runtime,
                    extern_rt: runtime,
                    name,
                    generics: Vec::new(),
                    self_param: None,
                    params,
                    ret,
                    effects,
                    where_: Vec::new(),
                    has_body: false,
                    body: Block {
                        stmts: Vec::new(),
                        span: Span::new(span.hi as usize, span.hi as usize),
                    },
                }),
                span: start.to(span),
            });
            true
        });
        if fns.is_empty() {
            return None;
        }
        let first = fns.remove(0);
        self.extra_items = fns;
        Some(first.kind)
    }

    /// An item's parameters in `<...>`, if there are any: type parameters
    /// `<T, U: Shape + Named>` and constant parameters `<const N: Size>`.
    fn parse_generics(&mut self) -> Vec<GenericParam> {
        let mut out = Vec::new();
        if !self.eat(&T::Lt) {
            return out;
        }
        loop {
            if self.at(&T::Gt) {
                break;
            }
            let is_const = self.eat_kw(K::Const);
            let Some(name) = self.ident(if is_const {
                "a constant parameter"
            } else {
                "a type parameter"
            }) else {
                self.skip_generics_rest();
                return out;
            };
            let ty = if is_const {
                if !self.expect(&T::Colon) {
                    self.skip_generics_rest();
                    return out;
                }
                Some(self.parse_type())
            } else {
                None
            };
            let bounds = if !is_const && self.eat(&T::Colon) {
                match self.bounds() {
                    Some(b) => b,
                    None => {
                        self.skip_generics_rest();
                        return out;
                    }
                }
            } else {
                Vec::new()
            };
            out.push(GenericParam { name, ty, bounds });
            if self.pending_gt || !self.eat(&T::Comma) {
                break;
            }
        }
        // `<C: Convert<Celsius>>` ends with `>>`, split in two.
        self.expect_gt();
        out
    }

    /// Traits after `T:`: `Shape + Named`, or `Convert<Celsius>`.
    fn bounds(&mut self) -> Option<Vec<TraitRef>> {
        let mut out = Vec::new();
        loop {
            let name = self.ident("a trait name")?;
            let args = self.trait_args();
            out.push(TraitRef { name, args });
            if !self.eat(&T::Plus) {
                return Some(out);
            }
        }
    }

    /// `where T: Shape, U: Named + Eq` after a function's signature.
    fn where_clause(&mut self) -> Vec<WherePred> {
        let mut out = Vec::new();
        if !self.eat_kw(K::Where) {
            return out;
        }
        while let Some(param) = self.ident("a type parameter") {
            let assoc = if self.eat(&T::Dot) {
                match self.ident("an associated type") {
                    Some(a) => Some(a),
                    None => break,
                }
            } else {
                None
            };
            if !self.expect(&T::Colon) {
                break;
            }
            let Some(bounds) = self.bounds() else { break };
            out.push(WherePred { param, assoc, bounds });
            if !self.eat(&T::Comma) || matches!(self.peek(), T::LBrace) {
                break;
            }
        }
        out
    }

    /// Skips to the end of a list of type parameters after an error.
    fn skip_generics_rest(&mut self) {
        loop {
            match self.peek() {
                T::Gt => {
                    self.bump();
                    return;
                }
                T::Eof | T::LBrace | T::LParen => return,
                _ => {
                    self.bump();
                }
            }
        }
    }

    /// A function's signature after `fn`: name, type parameters, `self`,
    /// parameters, result and effects.
    #[allow(clippy::type_complexity)]
    fn parse_sig(
        &mut self,
    ) -> (
        Option<Ident>,
        Vec<GenericParam>,
        Option<SelfParam>,
        Vec<Param>,
        Option<Type>,
        Vec<Effect>,
    ) {
        let name = self.ident("a function name");
        let generics = self.parse_generics();
        let (self_param, params) = self.parse_params();
        let ret = if self.eat(&T::Arrow) {
            Some(self.parse_type())
        } else {
            None
        };
        let mut effects = Vec::new();
        if self.eat_kw(K::Uses) {
            loop {
                let before = self.pos;
                match self.parse_effect() {
                    Some(e) => effects.push(e),
                    None => break,
                }
                if !self.eat(&T::Comma) {
                    break;
                }
                self.ensure_progress(before);
            }
        }
        (name, generics, self_param, params, ret, effects)
    }

    fn parse_fn(&mut self) -> Option<FnDecl> {
        let header = self.header(|p| {
            p.bump();
            let (name, generics, self_param, params, ret, effects) = p.parse_sig();
            let where_ = p.where_clause();
            if let T::Keyword(kw @ (K::Requires | K::Ensures)) = p.peek() {
                let kw = *kw;
                let span = p.peek_span();
                p.error(
                    "E0190",
                    format!("`{}` contracts are not supported yet", kw.as_str()),
                    span,
                    "contract",
                    Some("contracts are planned for after M1; use `assert` in the body"),
                );
                while !matches!(p.peek(), T::LBrace | T::Eof) {
                    p.bump();
                }
            }
            (name, generics, self_param, params, ret, effects, where_)
        });
        let (name, generics, self_param, params, ret, effects, where_) = header;
        let body = self.parse_block();
        Some(FnDecl {
            is_async: false,
            extern_js: false,
            extern_rt: false,
            name: name?,
            generics,
            self_param,
            params,
            ret,
            effects,
            where_,
            body,
            has_body: true,
        })
    }

    fn parse_params(&mut self) -> (Option<SelfParam>, Vec<Param>) {
        let mut self_param = None;
        let mut params = Vec::new();
        if !self.open(&T::LParen, false) {
            self.pop_bracket();
            return (None, params);
        }
        let mut first = true;
        while !matches!(self.peek(), T::RParen | T::Eof) {
            let before = self.pos;
            let start = self.peek_span();
            let this = match (self.peek(), self.nth(1), self.nth(2)) {
                (T::Keyword(K::SelfValue), _, _) => Some((SelfParam::Value, 1)),
                (T::Amp, T::Keyword(K::SelfValue), _) => Some((SelfParam::Ref, 2)),
                (T::Amp, T::Keyword(K::Var), T::Keyword(K::SelfValue)) => Some((SelfParam::RefVar, 3)),
                _ => None,
            };
            if let Some((kind, len)) = this {
                for _ in 0..len {
                    self.bump();
                }
                if first {
                    self_param = Some(kind);
                } else {
                    self.error(
                        "E0101",
                        "`self` must be the first parameter",
                        start.to(self.prev_span),
                        "move this to the front",
                        None,
                    );
                }
            } else if let Some(name) = self.ident("a parameter name") {
                if self.expect(&T::Colon) {
                    let ty = self.parse_type();
                    params.push(Param { name, ty });
                } else {
                    self.skip_to_comma_or(&T::RParen);
                }
            } else {
                self.skip_to_comma_or(&T::RParen);
            }
            first = false;
            if self.at(&T::LBrace) {
                // A missing `)`: leave the `{` for the body.
                break;
            }
            if !self.eat(&T::Comma) && !self.at(&T::RParen) {
                self.error_expected("`,` or `)`");
                self.ensure_progress(before);
                break;
            }
        }
        self.close(&T::RParen);
        (self_param, params)
    }

    /// Skips a broken list entry: up to the next `,`, `close` or `{` outside
    /// nested brackets.
    fn skip_to_comma_or(&mut self, close: &T) {
        let mut depth = 0usize;
        loop {
            let kind = &self.tokens[self.pos].kind;
            match kind {
                T::Eof => return,
                // A `{` outside brackets is the item's body: stop there too.
                _ if depth == 0 && (kind == &T::Comma || kind == close || kind == &T::LBrace) => return,
                T::LParen | T::LBracket | T::LBrace => depth += 1,
                T::RParen | T::RBracket | T::RBrace => {
                    if depth == 0 {
                        return;
                    }
                    depth -= 1;
                }
                _ => {}
            }
            self.pos += 1;
        }
    }

    /// `hw`, `block`, `block(50 us)`, `alloc(frame_pool)`, `raise(SensorFault)`.
    fn parse_effect(&mut self) -> Option<Effect> {
        let span = self.peek_span();
        let name = if self.eat_kw(K::Raise) {
            Ident {
                name: "raise".into(),
                span,
            }
        } else if self.eat_kw(K::Await) {
            Ident {
                name: "await".into(),
                span,
            }
        } else {
            self.ident("an effect")?
        };
        let args = if self.at(&T::LParen) {
            self.open(&T::LParen, false);
            let mut args = Vec::new();
            while !matches!(self.peek(), T::RParen | T::Eof) {
                let before = self.pos;
                args.push(self.parse_expr());
                if !self.eat(&T::Comma) && !self.at(&T::RParen) {
                    self.error_expected("`,` or `)`");
                    self.ensure_progress(before);
                    break;
                }
            }
            self.close(&T::RParen);
            Some(args)
        } else {
            None
        };
        Some(Effect { name, args })
    }
}
