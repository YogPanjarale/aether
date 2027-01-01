//! Systems and tasks (SPEC.md section 7).

use super::Parser;
use crate::ast::*;
use crate::source::Span;
use crate::token::{Keyword as K, TokenKind as T};

const SYSTEM_ITEMS: &str = "a system item: `board`, `channel`, `pool`, `heap` or `task`";

/// System items from the guide that M1 leaves out (`E0190`), with help.
fn not_in_m1(kind: &T) -> Option<(&'static str, &'static str)> {
    let word = match kind {
        T::Keyword(k) => k.as_str(),
        T::Ident(w) => w.as_str(),
        _ => return None,
    };
    Some(match word {
        "interrupt" => (
            "interrupt handlers are",
            "interrupts are planned for a later version",
        ),
        "shared" => ("shared state is", "pass values between tasks through a channel"),
        "mode" | "initial" => ("modes are", "modes are planned for a later version"),
        "supervise" => (
            "supervision is",
            "give each task an `on fault restart` or `on fault ignore` policy",
        ),
        "topic" | "network" | "link" | "bus" => (
            "networking items are",
            "talk to other programs with the `net.tcp`, `net.ws` and `net.ws_server` modules",
        ),
        "params" => ("system parameters are", "use `const` items"),
        _ => return None,
    })
}

impl<'a> Parser<'a> {
    fn at_word(&mut self, word: &str) -> bool {
        matches!(self.peek(), T::Ident(w) if w == word)
    }

    /// An expression in a task header: struct literals are off, so a `{`
    /// after it starts the task body.
    fn header_expr(&mut self) -> Expr {
        if self.at(&T::LBrace) {
            // A missing value: the `{` is the body, not a block expression.
            let span = self.peek_span();
            self.error_expected("an expression");
            return Expr {
                kind: ExprKind::Error,
                span,
            };
        }
        self.with_no_struct(true, |p| p.parse_expr())
    }

    pub(super) fn parse_system(&mut self) -> ItemKind {
        let name = self.header(|p| {
            p.bump();
            p.ident("a system name")
        });
        let mut members = Vec::new();
        self.member_list(|p| match p.parse_system_member() {
            Some(m) => {
                members.push(m);
                true
            }
            None => false,
        });
        match name {
            Some(name) => ItemKind::System { name, members },
            None => ItemKind::Error,
        }
    }

    fn parse_system_member(&mut self) -> Option<SystemMember> {
        let start = self.peek_span();
        let mut attrs = Vec::new();
        while self.at(&T::At) {
            attrs.push(self.parse_attribute());
            while matches!(self.tokens[self.pos].kind, T::Newline | T::DocComment(_)) {
                self.pos += 1;
            }
            self.after_continuation = false;
        }
        let at_task =
            self.at_kw(K::Task) || (self.at_kw(K::Async) && matches!(self.nth(1), T::Keyword(K::Task)));
        if !attrs.is_empty() && !at_task {
            let span = attrs[0].span;
            self.error(
                "E0101",
                "attributes in a system can only go on tasks",
                span,
                "attribute",
                Some("put system attributes such as `@budget` above `system`"),
            );
            return None;
        }
        let kind = self.peek();
        if let Some((what, help)) = not_in_m1(kind) {
            let span = self.peek_span();
            self.error(
                "E0190",
                format!("{what} not supported yet"),
                span,
                "not available yet",
                Some(help),
            );
            return None;
        }
        match kind {
            T::Keyword(K::Board) => {
                self.bump();
                if !self.expect(&T::Eq) {
                    return None;
                }
                let value = self.parse_expr();
                Some(SystemMember::Board {
                    value,
                    span: start.to(self.prev_span),
                })
            }
            T::Keyword(kw @ (K::Channel | K::Pool)) => {
                let is_channel = *kw == K::Channel;
                self.bump();
                let name = self.ident(if is_channel {
                    "a channel name"
                } else {
                    "a pool name"
                })?;
                if !self.expect(&T::Colon) {
                    return None;
                }
                let ty = self.parse_type();
                let span = start.to(self.prev_span);
                Some(if is_channel {
                    SystemMember::Channel { name, ty, span }
                } else {
                    SystemMember::Pool { name, ty, span }
                })
            }
            T::Ident(w) if w == "executor" && matches!(self.nth(1), T::Ident(_)) => {
                self.bump();
                let name = self.ident("an executor name")?;
                if !self.expect(&T::Colon) {
                    return None;
                }
                let ty = self.parse_type();
                Some(SystemMember::Executor {
                    name,
                    ty,
                    span: start.to(self.prev_span),
                })
            }
            T::Ident(w) if w == "heap" && matches!(self.nth(1), T::Ident(_)) => {
                self.bump();
                let name = self.ident("a heap name")?;
                if !self.expect(&T::Colon) {
                    return None;
                }
                let ty = self.parse_type();
                Some(SystemMember::Heap {
                    name,
                    ty,
                    span: start.to(self.prev_span),
                })
            }
            T::Keyword(K::Task) => self
                .parse_task(attrs, start, false)
                .map(|t| SystemMember::Task(Box::new(t))),
            T::Keyword(K::Async) if matches!(self.nth(1), T::Keyword(K::Task)) => {
                self.bump();
                self.parse_task(attrs, start, true)
                    .map(|t| SystemMember::Task(Box::new(t)))
            }
            _ => {
                self.error_expected(SYSTEM_ITEMS);
                None
            }
        }
    }

    /// Reports a clause given twice; returns true if it was.
    fn duplicate(&mut self, given: bool, word: &str, span: Span) -> bool {
        if given {
            self.error(
                "E0101",
                format!("`{word}` is given twice"),
                span,
                "second time",
                Some("each task header clause can appear once"),
            );
        }
        given
    }

    fn parse_task(&mut self, attrs: Vec<Attribute>, start: Span, is_async: bool) -> Option<TaskDecl> {
        let header = self.header(|p| -> Option<_> {
            p.bump();
            let name = p.ident("a task name")?;
            let release = if is_async {
                Release::Async
            } else if p.at_word("every") {
                p.bump();
                Release::Every(p.header_expr())
            } else if p.at_word("on") {
                p.bump();
                let mut source = vec![p.ident("a channel name")?];
                while p.eat(&T::Dot) {
                    source.push(p.ident("a name")?);
                }
                if !p.at_word("min_interval") {
                    p.error_expected("`min_interval`");
                    return None;
                }
                p.bump();
                Release::On {
                    source,
                    min_interval: p.header_expr(),
                }
            } else {
                p.error_expected("a release, `every <period>` or `on <channel>.rx min_interval <time>`");
                return None;
            };
            let (mut deadline, mut priority, mut on_fault) = (None, None, None);
            let (mut owns, mut state) = (Vec::new(), Vec::new());
            loop {
                let span = p.peek_span();
                if p.at_word("deadline") {
                    if p.duplicate(deadline.is_some(), "deadline", span) {
                        return None;
                    }
                    p.bump();
                    deadline = Some(p.header_expr());
                } else if p.at_word("priority") {
                    if p.duplicate(priority.is_some(), "priority", span) {
                        return None;
                    }
                    p.bump();
                    if p.at_word("background") {
                        let span = p.peek_span();
                        p.error(
                            "E0190",
                            "`priority background` is not supported yet",
                            span,
                            "background priority",
                            Some("an `async task` already runs below every real-time task; or use a low number such as `priority 1`"),
                        );
                        return None;
                    }
                    priority = Some(p.header_expr());
                } else if p.eat_kw(K::Owns) {
                    let name = p.ident("a name for the owned value")?;
                    if !p.expect(&T::Eq) {
                        return None;
                    }
                    owns.push(Owns {
                        name,
                        value: p.header_expr(),
                    });
                } else if p.eat_kw(K::State) {
                    let name = p.ident("a state name")?;
                    if !p.expect(&T::Colon) {
                        return None;
                    }
                    let ty = p.parse_type();
                    if !p.expect(&T::Eq) {
                        return None;
                    }
                    state.push(StateDecl {
                        name,
                        ty,
                        value: p.header_expr(),
                    });
                } else if p.at_word("on") {
                    if p.duplicate(on_fault.is_some(), "on fault", span) {
                        return None;
                    }
                    p.bump();
                    if !p.at_word("fault") {
                        p.error_expected("`fault`");
                        return None;
                    }
                    p.bump();
                    on_fault = Some(if p.at_word("restart") {
                        FaultPolicy::Restart
                    } else if p.at_word("ignore") {
                        FaultPolicy::Ignore
                    } else {
                        p.error_expected("a fault policy: `restart` or `ignore`");
                        return None;
                    });
                    p.bump();
                } else {
                    break;
                }
            }
            Some((name, release, deadline, priority, owns, state, on_fault))
        });
        let (name, release, deadline, priority, owns, state, on_fault) = header?;
        let body = self.parse_block();
        Some(TaskDecl {
            attrs,
            name,
            release,
            deadline,
            priority,
            owns,
            state,
            on_fault,
            body,
            span: start.to(self.prev_span),
        })
    }
}
