//! Systems and tasks (SPEC 7): the board, `owns` and `state`, task bodies,
//! channels and their endpoints, faults (SPEC 8.3) and `log` formats
//! (SPEC 9.4).

use std::collections::HashMap;

use aether_diag::Diagnostic;
use aether_resolve::builtins::PreludeKind;
use aether_resolve::{DefKind, FileId, LocalId, ModuleId, Program, Res, Resolution};
use aether_syntax::Span;
use aether_syntax::ast::*;

use super::{Cx, Key, strip};
use crate::lower::Types;
use crate::ty::{Overflow, Ty};

/// What checking one system found.
#[derive(Default)]
pub(super) struct Found {
    pub diags: Vec<Diagnostic>,
    pub exprs: HashMap<Key, Ty>,
    pub locals: HashMap<LocalId, Ty>,
    pub consumes: Vec<Key>,
    pub mutates: Vec<Key>,
    pub calls: Vec<(Key, aether_resolve::DefId)>,
    pub instances: Vec<(Key, Vec<Ty>)>,
    pub slots: Vec<(Key, Key)>,
}

impl Found {
    fn take(&mut self, cx: Cx<'_>) {
        self.diags.extend(cx.diags);
        self.exprs.extend(cx.exprs);
        self.locals.extend(cx.locals);
        self.consumes.extend(cx.consumes);
        self.mutates.extend(cx.mutates);
        self.calls.extend(cx.calls);
        self.instances.extend(cx.instances);
        self.slots.extend(cx.slots);
    }
}

/// Checks a system's `board` item and every task in it.
pub(super) fn system(
    program: &Program,
    res: &Resolution,
    types: &Types,
    file: FileId,
    module: ModuleId,
    members: &[SystemMember],
) -> Found {
    let mut found = Found::default();
    let mut board = None;
    for m in members {
        if let SystemMember::Board { value, .. } = m {
            let mut cx = Cx::new(program, res, types, file, module, Ty::unit(), "board");
            cx.take_allowed = matches!(strip(value).kind, ExprKind::MethodCall { .. });
            board = Some(cx.expr(value, None));
            cx.finish();
            found.take(cx);
        }
    }
    // Which task first used each channel endpoint, for `E0601`.
    let mut users: HashMap<(LocalId, bool), (String, Span)> = HashMap::new();
    for m in members {
        let SystemMember::Task(task) = m else { continue };
        let mut cx = Cx::new(program, res, types, file, module, Ty::unit(), &task.name.name);
        cx.task(task, board.clone());
        let name = task.name.name.clone();
        let mut seen = Vec::new();
        for (l, rx, span) in std::mem::take(&mut cx.endpoints) {
            if seen.contains(&(l, rx)) {
                continue;
            }
            seen.push((l, rx));
            match users.get(&(l, rx)) {
                None => {
                    users.insert((l, rx), (name.clone(), span));
                }
                Some((first, at)) => {
                    let (first, at) = (first.clone(), *at);
                    let endpoint = format!("{}.{}", res.local(l).name, if rx { "rx" } else { "tx" });
                    let i = cx.error(
                        span,
                        "E0601",
                        format!("channel endpoint `{endpoint}` is used by two tasks"),
                        &format!("also used by task `{name}`"),
                    );
                    cx.secondary(i, at, format!("used by task `{first}`"));
                    let help = if rx {
                        "only one task can receive from a channel; give each task its own channel"
                    } else {
                        "`senders = many` is not supported yet; give each task its own channel"
                    };
                    cx.add(i, |d| d.help(help));
                }
            }
        }
        found.take(cx);
    }
    found
}

impl Cx<'_> {
    /// Checks a task: `owns` with `board` in scope, `state` against its
    /// type, then the body (SPEC 7.1).
    fn task(&mut self, task: &TaskDecl, board: Option<Ty>) {
        self.board = board;
        for o in &task.owns {
            let t = self.expr(&o.value, None);
            if let Some(Res::Local(l)) = self.res.get(self.file, o.name.span) {
                self.locals.insert(l, t);
            }
        }
        self.board = None;
        for s in &task.state {
            let Some(Res::Local(l)) = self.res.get(self.file, s.name.span) else {
                continue;
            };
            let t = self.types.locals.get(&l).cloned().unwrap_or(Ty::Error);
            let v = self.expr(&s.value, Some(&t));
            self.coerce(&s.value, &v, &t);
            if !self.constant_init(&s.value) {
                let i = self.error(
                    s.value.span,
                    "E0131",
                    "a `state` initializer must be a constant or an associated function call".into(),
                    "not a constant",
                );
                self.add(i, |d| {
                    d.note("it runs once at system start, before any task, as in `Ring.new()`")
                });
            }
        }
        if let Release::On { source, .. } = &task.release
            && let [ch, rx] = &source[..]
            && rx.name == "rx"
            && let Some(Res::Local(l)) = self.res.get(self.file, ch.span)
        {
            self.released_by = Some(l);
            // Being released by `c.rx` uses it (SPEC 7.2).
            self.endpoints
                .push((l, true, Span::new(ch.span.lo as usize, rx.span.hi as usize)));
        }
        self.in_task = true;
        self.in_async = matches!(task.release, Release::Async);
        self.block(&task.body, None, false);
        self.finish();
    }

    /// Is a `state` initializer a constant expression, or an associated
    /// function call with constant arguments (SPEC 7.1)?
    fn constant_init(&self, e: &Expr) -> bool {
        let all = |xs: &mut dyn Iterator<Item = &Expr>| {
            let mut ok = true;
            for x in xs {
                ok &= self.constant_init(x);
            }
            ok
        };
        match &strip(e).kind {
            ExprKind::Number(_)
            | ExprKind::Quantity(..)
            | ExprKind::Str(_)
            | ExprKind::Bytes(_)
            | ExprKind::Char(_)
            | ExprKind::Bool(_)
            | ExprKind::Variant(_)
            | ExprKind::Error => true,
            ExprKind::Name(id) => match self.res.get(self.file, id.span) {
                Some(Res::Def(d)) => self.res.def(d).kind == DefKind::Const,
                Some(Res::Prelude(p)) => p.name == "None",
                _ => false,
            },
            ExprKind::Unary { expr, .. } | ExprKind::Cast { expr, .. } => self.constant_init(expr),
            ExprKind::Binary { lhs, rhs, .. } => self.constant_init(lhs) && self.constant_init(rhs),
            ExprKind::Array(xs) | ExprKind::Tuple(xs) => all(&mut xs.iter()),
            ExprKind::ArrayRepeat { value, .. } => self.constant_init(value),
            ExprKind::Struct { fields, .. } => fields
                .iter()
                .all(|f| f.value.as_ref().is_some_and(|v| self.constant_init(v))),
            // `Mode.Nominal`, `H.WIRE_SIZE`, `module.CONST`.
            ExprKind::Field { base, name } => {
                self.named_type(self.target(base)).is_some()
                    || matches!(self.res.get(self.file, name.span),
                        Some(Res::Def(d)) if self.res.def(d).kind == DefKind::Const)
            }
            ExprKind::Call { callee, args } => {
                matches!(self.target(callee), Some(Res::Prelude(p)) if p.kind == PreludeKind::Value)
                    && all(&mut args.iter().map(|a| &a.value))
            }
            // `Ring.new()`, `Log.empty()`, `Fault.Code(3)`.
            ExprKind::MethodCall { receiver, args, .. } => {
                let typed = self.named_type(self.target(receiver)).is_some()
                    || matches!(self.target(receiver),
                        Some(Res::Prelude(p)) if matches!(p.name, "Vec" | "Ring" | "List" | "Text" | "HashMap" | "TaskGroup" | "Slot"));
                typed && all(&mut args.iter().map(|a| &a.value))
            }
            _ => false,
        }
    }

    // ---- channels ------------------------------------------------------------

    /// `ch.tx` or `ch.rx` (SPEC 7.2).
    pub(super) fn endpoint(&mut self, base: &Expr, channel: &Ty, name: &Ident) -> Ty {
        let rx = match name.name.as_str() {
            "tx" => false,
            "rx" => true,
            _ => {
                let shown = self.show(channel);
                let i = self.error(
                    name.span,
                    "E0204",
                    format!("`{shown}` has no field `{}`", name.name),
                    "unknown field",
                );
                self.add(i, |d| d.note("a channel's endpoints are `tx` and `rx`"));
                return Ty::Error;
            }
        };
        if self.in_task
            && let ExprKind::Name(id) = &strip(base).kind
            && let Some(Res::Local(l)) = self.res.get(self.file, id.span)
        {
            self.endpoints
                .push((l, rx, Span::new(base.span.lo as usize, name.span.hi as usize)));
        }
        Ty::Endpoint {
            rx,
            channel: Box::new(channel.clone()),
        }
    }

    /// The methods of `ch.tx` and `ch.rx`. `None` for a name they don't
    /// have, which is reported with the other unknown methods.
    pub(super) fn endpoint_method(
        &mut self,
        span: Span,
        receiver: &Expr,
        rx: bool,
        channel: &Ty,
        name: &Ident,
        args: &[Arg],
    ) -> Option<Ty> {
        let Ty::Channel { elem, overflow, .. } = channel else {
            return Some(Ty::Error);
        };
        let elem = (**elem).clone();
        let full = || Ty::Result(Box::new(Ty::unit()), Box::new(Ty::Full(Box::new(elem.clone()))));
        // The channel's name, for messages: `readings` in `readings.tx`.
        let chan = match &strip(receiver).kind {
            ExprKind::Field { base, .. } => self.text(base.span),
            _ => self.text(receiver.span),
        };
        Some(match (rx, name.name.as_str()) {
            (false, "send" | "try_send") => {
                let decl = match &strip(receiver).kind {
                    ExprKind::Field { base, .. } => match &strip(base).kind {
                        ExprKind::Name(id) => match self.res.get(self.file, id.span) {
                            Some(Res::Local(l)) => Some(l),
                            _ => None,
                        },
                        _ => None,
                    },
                    _ => None,
                };
                self.message(span, &chan, decl, channel, &elem, name, args);
                if name.name == "try_send" || *overflow == Overflow::Reject {
                    full()
                } else {
                    Ty::unit()
                }
            }
            (true, "recv") => {
                self.awaited(span, &format!("`{chan}.rx.recv()`"));
                self.arguments(span, &name.name, &[], args);
                elem
            }
            (true, "try_recv") => {
                self.arguments(span, &name.name, &[], args);
                Ty::Option(Box::new(elem))
            }
            (true, "drain") => {
                self.arguments(span, &name.name, &[], args);
                Ty::Drain(Box::new(elem))
            }
            (true, "take") => {
                self.arguments(span, &name.name, &[], args);
                let released = match &strip(receiver).kind {
                    ExprKind::Field { base, .. } => match &strip(base).kind {
                        ExprKind::Name(id) => match self.res.get(self.file, id.span) {
                            Some(Res::Local(l)) => self.released_by == Some(l),
                            _ => true,
                        },
                        _ => true,
                    },
                    _ => true,
                };
                if !released {
                    let label = if self.in_task {
                        format!("this task isn't released by `{chan}`")
                    } else {
                        "not in a task".into()
                    };
                    let i = self.error(
                        span,
                        "E0604",
                        format!("`{chan}.rx.take()` is only allowed in a task released by `{chan}`"),
                        &label,
                    );
                    self.add(i, |d| {
                        d.help(format!(
                            "release the task with `on {chan}.rx min_interval ...`, or use `try_recv()`"
                        ))
                    });
                }
                elem
            }
            _ => return None,
        })
    }

    /// The value given to `send` or `try_send`: a mismatch is `E0602`.
    #[allow(clippy::too_many_arguments)]
    fn message(
        &mut self,
        span: Span,
        chan: &str,
        decl: Option<LocalId>,
        channel: &Ty,
        elem: &Ty,
        name: &Ident,
        args: &[Arg],
    ) {
        let [Arg { name: None, value }] = args else {
            self.error(
                span,
                "E0202",
                format!("`{}` takes one message", name.name),
                "needs one value",
            );
            self.skip_args(args);
            return;
        };
        let t = self.expr(value, Some(elem));
        let before = self.diags.len();
        self.coerce(value, &t, elem);
        if self.diags.len() == before + 1 && self.diags[before].code == Some("E0201") {
            self.diags.truncate(before);
            let (want, got, shown) = (self.show(elem), self.show(&t), self.show(channel));
            let i = self.error(
                value.span,
                "E0602",
                format!("message type does not match channel `{chan}`"),
                &format!("expected `{want}`, found `{got}`"),
            );
            let at = decl.map(|l| self.declared_at(l)).unwrap_or_default();
            self.add(i, |d| d.note(format!("`{chan}` is declared as `{shown}`{at}")));
        }
    }

    /// " at src/main.ae:11": where a local is declared, for notes.
    fn declared_at(&self, l: LocalId) -> String {
        let local = self.res.local(l);
        let source = &self.program.file(local.file).source;
        let (line, _) = source.line_col(local.span.lo);
        format!(" at {}:{line}", source.name)
    }

    // ---- faults ----------------------------------------------------------------

    /// Is a type an enum marked `@fault` (SPEC 8.3)?
    fn is_fault(&self, t: &Ty) -> bool {
        let Ty::Adt(id, _) = t else { return false };
        let def = self.res.def(*id);
        if def.kind != DefKind::Enum {
            return false;
        }
        def.item.is_some_and(|p| {
            self.program.file(p.file).ast.items[p.index]
                .attrs
                .iter()
                .any(|a| a.name.name == "fault")
        })
    }

    /// `raise e` and `.or_raise(e)` need a fault value.
    pub(super) fn fault_value(&mut self, e: &Expr, t: &Ty, what: &str) {
        self.default_var(t);
        let t = self.shallow(t);
        if matches!(t, Ty::Error | Ty::Never) || self.is_fault(&t) {
            return;
        }
        let shown = self.show(&t);
        let i = self.error(
            e.span,
            "E0201",
            format!("{what} needs a fault value, found `{shown}`"),
            &format!("this is `{shown}`"),
        );
        let enum_ = matches!(t, Ty::Adt(id, _) if self.res.def(id).kind == DefKind::Enum);
        self.add(i, |d| {
            if enum_ {
                d.help(format!("mark `{shown}` with `@fault` to raise its values"))
            } else {
                d.note("fault values are variants of an enum marked `@fault`")
            }
        });
    }

    // ---- log formats -------------------------------------------------------------

    /// Checks the `{path}` and `{path:?}` placeholders of a `log` string
    /// literal (SPEC 9.4). `span` covers the literal, quotes included.
    pub(super) fn log_format(&mut self, span: Span) {
        let raw = self.text(span);
        let bytes = raw.as_bytes();
        let at = |i: usize, j: usize| Span::new(span.lo as usize + i, span.lo as usize + j);
        let mut i = 0;
        while i < bytes.len() {
            match bytes[i] {
                b'\\' => i += 2,
                b'{' if bytes.get(i + 1) == Some(&b'{') => i += 2,
                b'{' => {
                    let Some(len) = raw[i..].find('}') else {
                        let e = self.error(
                            at(i, i + 1),
                            "E0102",
                            "unclosed `{` in a format string".into(),
                            "never closed",
                        );
                        self.add(e, |d| d.help("write `{{` for a literal brace"));
                        return;
                    };
                    self.placeholder(&raw[i + 1..i + len], span.lo as usize + i + 1, at(i, i + len + 1));
                    i += len + 1;
                }
                _ => i += 1,
            }
        }
    }

    /// One placeholder's text, between the braces, starting at `lo`.
    fn placeholder(&mut self, text: &str, lo: usize, whole: Span) {
        let (path, debug) = match text.strip_suffix(":?") {
            Some(p) => (p, true),
            None => (text, false),
        };
        let ident = |s: &str| {
            !s.is_empty()
                && !s.as_bytes()[0].is_ascii_digit()
                && s.bytes().all(|b| b == b'_' || b.is_ascii_alphanumeric())
        };
        let segments: Vec<&str> = path.split('.').collect();
        // Tuple fields (`{pair.0}`) are allowed after the first name.
        if !ident(segments[0])
            || segments[1..]
                .iter()
                .any(|s| s.is_empty() || !s.bytes().all(|b| b == b'_' || b.is_ascii_alphanumeric()))
        {
            let i = self.error(
                whole,
                "E0190",
                format!("the placeholder `{{{text}}}` is not supported"),
                "not `{name}` or `{name:?}`",
            );
            self.add(i, |d| {
                d.note("a placeholder holds a name or a field path: `{x}`, `{r.temp}` or `{e:?}`")
            });
            return;
        }
        // Build `a.b.c` as an expression and check it like one.
        let mut offset = lo;
        let mut expr: Option<Expr> = None;
        for s in &segments {
            let id = Ident {
                name: s.to_string(),
                span: Span::new(offset, offset + s.len()),
            };
            expr = Some(match expr {
                None => Expr {
                    kind: ExprKind::Name(id.clone()),
                    span: id.span,
                },
                Some(base) => Expr {
                    span: Span::new(lo, offset + s.len()),
                    kind: ExprKind::Field {
                        base: Box::new(base),
                        name: id,
                    },
                },
            });
            offset += s.len() + 1;
        }
        let e = expr.expect("at least one segment");
        let t = self.expr(&e, None);
        if debug {
            self.require(
                e.span,
                &t,
                crate::attrs::Trait::Debug,
                &format!("`{{{path}:?}}` needs"),
            );
            return;
        }
        let mut inner = self.shallow(&t);
        while let Ty::Ref { inner: x, .. } = inner {
            inner = self.shallow(&x);
        }
        let printable = matches!(
            inner,
            Ty::Int(_)
                | Ty::Float(_)
                | Ty::Bool
                | Ty::Char
                | Ty::Str
                | Ty::Text(_)
                | Ty::Quantity(_)
                | Ty::Range { .. }
                | Ty::Var(..)
                | Ty::Error
        );
        if !printable {
            let shown = self.show(&t);
            let i = self.error(
                e.span,
                "E0201",
                format!("`{shown}` can't be formatted with `{{{path}}}`"),
                &format!("this is `{shown}`"),
            );
            let resolved = self.resolve(&t);
            if self.supports(&resolved, crate::attrs::Trait::Debug) {
                self.add(i, |d| {
                    d.help(format!("print it with `{{{path}:?}}`, which uses `Debug`"))
                });
            } else if let Ty::Adt(id, _) = resolved {
                let name = self.res.def(id).name.clone();
                self.add(i, |d| {
                    d.help(format!(
                        "add `@derive(Debug)` to `{name}`, then print it with `{{{path}:?}}`"
                    ))
                });
            }
        }
    }
}
