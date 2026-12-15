//! Scoped threads (SPEC F.11): `thread.scope(|s| { s.spawn(|| ...) })`.
//!
//! The scope's closure runs on the caller's thread and spawns threads with
//! `s.spawn`; `thread.scope` returns when they have all finished. So a
//! spawned closure may borrow what's declared outside the scope. What's
//! declared inside it (a loop's variable, say) ends before the threads
//! may, so each thread gets a copy of it instead, which must be `Copy`.
//! Like a `par` body, a spawned closure can't use what isn't `Share`.

use aether_resolve::{LocalKind, Res};
use aether_syntax::Span;
use aether_syntax::ast::*;

use super::Cx;
use crate::ty::Ty;

/// `&fn(params)`, the type of a closure argument returning `()`.
fn closure(params: Vec<Ty>) -> Ty {
    Ty::Ref {
        mutable: false,
        inner: Box::new(Ty::Fn {
            params,
            ret: Box::new(Ty::unit()),
        }),
    }
}

impl Cx<'_> {
    /// `thread.scope(f)`.
    pub(super) fn thread_scope(&mut self, span: Span, args: &[Arg]) -> Ty {
        self.par_profile(span, "thread.scope");
        let Some(c) = self.closure_arg("thread.scope", "|s| { s.spawn(|| ...) }", span, args) else {
            return Ty::unit();
        };
        self.thread_scopes.push(c.span);
        self.arguments(
            span,
            "thread.scope",
            &[("f".into(), closure(vec![Ty::Scope]))],
            args,
        );
        self.thread_scopes.pop();
        Ty::unit()
    }

    /// `s.spawn(f)`, on the scope `s`.
    pub(super) fn spawn(&mut self, span: Span, args: &[Arg]) -> Ty {
        let Some(c) = self.closure_arg("spawn", "|| { ... }", span, args) else {
            return Ty::unit();
        };
        let c = c.clone();
        self.arguments(span, "spawn", &[("f".into(), closure(Vec::new()))], args);
        let Some(&scope) = self.thread_scopes.last() else {
            return Ty::unit();
        };
        let ExprKind::Closure(cl) = &c.kind else {
            return Ty::unit();
        };
        // What a thread copies: what it uses that's declared inside the
        // scope, but outside the spawned closure.
        let captures = crate::closure_captures(self.res, self.file, c.span, &cl.body);
        let mut said = Vec::new();
        for cap in captures {
            let crate::Capture::Local(l) = cap else { continue };
            let local = self.res.local(l);
            if local.span.lo < scope.lo || local.span.hi > scope.hi || said.contains(&l) {
                continue;
            }
            said.push(l);
            let Some(t) = self.locals.get(&l).cloned() else {
                continue;
            };
            let t = self.resolve(&t);
            let at = self.first_use(&cl.body, l).unwrap_or(c.span);
            if matches!(t, Ty::Scope) {
                let i = self.error(
                    at,
                    "E1501",
                    format!("a spawned thread can't use `{}`", local.name),
                    "the scope, which stays with the code that made it",
                );
                self.add(i, |d| d.help("spawn every thread from the scope's closure"));
                continue;
            }
            if !matches!(local.kind, LocalKind::Binding { .. } | LocalKind::Param)
                || self.supports(&t, crate::attrs::Trait::Copy)
            {
                continue;
            }
            let shown = self.show(&t);
            let i = self.error(
                at,
                "E1501",
                format!(
                    "`{}` would be copied into the thread, but `{shown}` isn't `Copy`",
                    local.name
                ),
                "declared inside `thread.scope`",
            );
            self.add(i, |d| {
                d.note("a thread may outlive what's declared inside the scope, so it gets its own copy of it")
                    .help("declare it before `thread.scope`, so the thread can borrow it")
            });
        }
        // Like a `par` body: nothing from outside that isn't `Share`.
        self.par_shares_in(&cl.body, scope.lo, "a spawned thread");
        Ty::unit()
    }

    /// The one argument of `name`, which must be a closure written there.
    fn closure_arg<'e>(
        &mut self,
        name: &str,
        example: &str,
        span: Span,
        args: &'e [Arg],
    ) -> Option<&'e Expr> {
        match args {
            [Arg { name: None, value }] if matches!(super::strip(value).kind, ExprKind::Closure(_)) => {
                Some(super::strip(value))
            }
            _ => {
                let i = self.error(
                    span,
                    "E0202",
                    format!("`{name}` takes a closure, written in the call"),
                    "needs a closure",
                );
                let example = example.to_string();
                self.add(i, |d| d.help(format!("write `{name}({example})`")));
                self.skip_args(args);
                None
            }
        }
    }

    /// Where `body` first names local `l`.
    fn first_use(&self, body: &Expr, l: aether_resolve::LocalId) -> Option<Span> {
        struct Find<'a> {
            res: &'a aether_resolve::Resolution,
            file: aether_resolve::FileId,
            l: aether_resolve::LocalId,
            at: Option<Span>,
        }
        impl aether_syntax::visit::Visitor for Find<'_> {
            fn visit_expr(&mut self, e: &Expr) {
                if self.at.is_none()
                    && let ExprKind::Name(id) = &e.kind
                    && self.res.get(self.file, id.span) == Some(Res::Local(self.l))
                {
                    self.at = Some(id.span);
                }
                aether_syntax::visit::walk_expr(self, e);
            }
        }
        let mut f = Find {
            res: self.res,
            file: self.file,
            l,
            at: None,
        };
        aether_syntax::visit::Visitor::visit_expr(&mut f, body);
        f.at
    }
}
