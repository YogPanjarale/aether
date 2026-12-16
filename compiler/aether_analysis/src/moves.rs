//! Moves (SPEC.md 9.1), moving out of borrows and lexical borrows (SPEC
//! 9.2; the borrows are in `borrows.rs`).
//!
//! Each body is walked in evaluation order, keeping the set of places that
//! have moved. A place is a local, a parameter, `self`, or a field path of
//! one (`r.temp`). Branches join their sets, and loop bodies are walked
//! twice, so a move in one iteration meets a use in the next.

use std::collections::HashSet;

use aether_diag::Diagnostic;
use aether_resolve::{FileId, LocalId, LocalKind, Program, Res, Resolution};
use aether_syntax::Span;
use aether_syntax::ast::*;
use aether_types::attrs::{Trait, supports_in};
use aether_types::{Bound, Ty, Types};

mod borrows;
use borrows::{Access, Borrow, Lasts};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Root {
    Local(LocalId),
    SelfValue,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Place {
    root: Root,
    path: Vec<String>,
}

impl Place {
    /// Is this place `other`, or inside it?
    fn within(&self, other: &Place) -> bool {
        self.root == other.root && self.path.starts_with(&other.path)
    }
}

#[derive(Clone, Debug)]
struct Moved {
    place: Place,
    at: Span,
    ty: Ty,
    /// The channel, for a move into `send`.
    into: Option<String>,
}

/// The places moved so far; `None` where control can't reach.
type State = Option<Vec<Moved>>;

fn join(a: State, b: State) -> State {
    match (a, b) {
        (None, x) | (x, None) => x,
        (Some(mut a), Some(b)) => {
            for m in b {
                if !a.iter().any(|x| x.place == m.place && x.at == m.at) {
                    a.push(m);
                }
            }
            Some(a)
        }
    }
}

/// The states that leave a loop by `break` and go round by `continue`.
#[derive(Default)]
struct Frame {
    breaks: Vec<State>,
    continues: Vec<State>,
}

fn strip(e: &Expr) -> &Expr {
    match &e.kind {
        ExprKind::Paren(x) => strip(x),
        _ => e,
    }
}

struct Mv<'a> {
    program: &'a Program,
    res: &'a Resolution,
    types: &'a Types,
    file: FileId,
    diags: Vec<Diagnostic>,
    state: State,
    loops: Vec<Frame>,
    /// Uses already reported, so the second walk of a loop body doesn't
    /// report them again.
    reported: HashSet<(u32, u32)>,
    /// In a task body, `owns` and `state` can't move out (they're kept
    /// between activations).
    task: bool,
    /// The live borrows, innermost last.
    borrows: Vec<Borrow>,
    /// Conflicts reported: the borrow's start and the access.
    conflicts: Vec<(Span, Span)>,
    /// Each `par` body around the code, innermost last (SPEC E.16).
    pars: Vec<Par>,
    /// Each closure around the code, innermost last.
    closures: Vec<ClosureCx>,
    /// The function's type parameters' bounds: `T: Copy` values are copied.
    bounds: &'a [Vec<Bound>],
}

/// Whether a type holds a borrow (or a closure, which may hold some).
fn holds_ref(t: &Ty) -> bool {
    match t {
        Ty::Ref { .. } => true,
        Ty::Tuple(ts) | Ty::Adt(_, ts) => ts.iter().any(holds_ref),
        Ty::Array(t, _) | Ty::Option(t) | Ty::Full(t) | Ty::OutOfMemory(t) => holds_ref(t),
        Ty::Result(a, b) => holds_ref(a) || holds_ref(b),
        _ => false,
    }
}

/// A closure body being checked (SPEC F.9).
struct ClosureCx {
    /// Its parameters and the locals declared in it.
    declared: HashSet<LocalId>,
    /// What it does with places declared outside it: the place, whether it
    /// changes it, and where.
    uses: Vec<(Place, bool, Span)>,
}

/// A `par` body being checked.
struct Par {
    /// `par for` or `par { }`, for the label.
    start: Span,
    block: bool,
    /// The locals declared in it, which its threads may move and change.
    declared: HashSet<LocalId>,
    /// In `par { }`: the statement, so the thread, being checked.
    stmt: usize,
    /// What it does with places declared outside it: the place, whether
    /// it changes it, where, and in which statement.
    uses: Vec<(Place, bool, Span, usize)>,
    /// For `thread.scope` (SPEC F.11): where each thread was spawned, and
    /// whether it's spawned more than once (in a loop or a closure). The
    /// scope's closure is thread 0. `None` for `par`.
    spawns: Option<Vec<(Span, bool)>>,
    /// How many closures were open where the scope started.
    depth: usize,
}

pub(crate) fn function<'a>(
    program: &'a Program,
    res: &'a Resolution,
    types: &'a Types,
    file: FileId,
    decl: &FnDecl,
    bounds: &'a [Vec<Bound>],
) -> Vec<Diagnostic> {
    let mut mv = Mv::new(program, res, types, file);
    mv.bounds = bounds;
    mv.block(&decl.body);
    mv.diags
}

pub(crate) fn task(
    program: &Program,
    res: &Resolution,
    types: &Types,
    file: FileId,
    task: &TaskDecl,
) -> Vec<Diagnostic> {
    let mut mv = Mv::new(program, res, types, file);
    for o in &task.owns {
        mv.value(&o.value);
    }
    for s in &task.state {
        mv.value(&s.value);
    }
    mv.task = true;
    mv.block(&task.body);
    mv.diags
}

impl<'a> Mv<'a> {
    fn new(program: &'a Program, res: &'a Resolution, types: &'a Types, file: FileId) -> Mv<'a> {
        Mv {
            program,
            res,
            types,
            file,
            diags: Vec::new(),
            state: Some(Vec::new()),
            loops: Vec::new(),
            reported: HashSet::new(),
            task: false,
            borrows: Vec::new(),
            conflicts: Vec::new(),
            pars: Vec::new(),
            closures: Vec::new(),
            bounds: &[],
        }
    }

    // ---- helpers -------------------------------------------------------------

    fn error(&mut self, span: Span, code: &'static str, message: String, label: &str) -> Option<usize> {
        if !self.reported.insert((span.lo, span.hi)) {
            return None;
        }
        let diag = Diagnostic::error(message).with_code(code);
        self.diags
            .push(self.program.file(self.file).source.primary(diag, span, label));
        Some(self.diags.len() - 1)
    }

    fn add(&mut self, index: usize, f: impl FnOnce(Diagnostic) -> Diagnostic) {
        let d = std::mem::replace(&mut self.diags[index], Diagnostic::error(""));
        self.diags[index] = f(d);
    }

    fn text(&self, span: Span) -> String {
        self.program.file(self.file).source.slice(span).to_string()
    }

    fn show(&self, t: &Ty) -> String {
        t.display(self.res)
    }

    /// For a generic type that derives `Copy` but isn't `Copy` with these
    /// arguments: which argument isn't.
    fn uncopied_arg(&self, t: &Ty) -> Option<(String, String)> {
        use aether_types::attrs::{Trait, supports};
        let Ty::Adt(d, args) = t else { return None };
        let derived = self.types.derives.get(d)?.iter().any(|(x, _)| *x == Trait::Copy);
        let arg = args
            .iter()
            .find(|a| !supports(self.types, self.res, a, Trait::Copy))?;
        derived.then(|| (self.res.def(*d).name.clone(), self.show(arg)))
    }

    /// An expression's checked type. Struct shorthand (`Reading { temp }`)
    /// has no expression of its own, so a local's type is looked up too.
    fn ty(&self, e: &Expr) -> Option<Ty> {
        let e = strip(e);
        if let Some(t) = self.types.exprs.get(&(self.file, e.span.lo, e.span.hi)) {
            return Some(t.clone());
        }
        match &e.kind {
            ExprKind::Name(id) => match self.res.get(self.file, id.span) {
                Some(Res::Local(l)) => self.types.locals.get(&l).cloned(),
                _ => None,
            },
            _ => None,
        }
    }

    fn copy(&self, t: &Ty) -> bool {
        supports_in(self.types, self.res, self.bounds, t, Trait::Copy)
    }

    fn place(&self, e: &Expr) -> Option<Place> {
        match &strip(e).kind {
            ExprKind::Name(id) => match self.res.get(self.file, id.span) {
                Some(Res::Local(l)) => match self.res.local(l).kind {
                    // Channels and pools are the system's; they never move.
                    LocalKind::Channel | LocalKind::Pool => None,
                    _ => Some(Place {
                        root: Root::Local(l),
                        path: Vec::new(),
                    }),
                },
                _ => None,
            },
            ExprKind::SelfValue => Some(Place {
                root: Root::SelfValue,
                path: Vec::new(),
            }),
            ExprKind::Field { base, name } => {
                if self.res.get(self.file, name.span).is_some() {
                    return None;
                }
                if matches!(
                    self.ty(base),
                    Some(Ty::Ref { .. } | Ty::Owned(_) | Ty::Box(..) | Ty::Slot(..))
                ) {
                    return None;
                }
                let mut p = self.place(base)?;
                p.path.push(name.name.clone());
                Some(p)
            }
            _ => None,
        }
    }

    fn place_name(&self, p: &Place) -> String {
        let mut s = match p.root {
            Root::Local(l) => self.res.local(l).name.clone(),
            Root::SelfValue => "self".into(),
        };
        for f in &p.path {
            s.push('.');
            s.push_str(f);
        }
        s
    }

    /// What a value is reached through, if it can't be moved out of it: a
    /// borrow, `Owned<T>`, or an array or list element.
    fn behind(&self, e: &Expr) -> Option<String> {
        match &strip(e).kind {
            ExprKind::Unary {
                op: UnOp::Deref,
                expr,
            } => match self.ty(expr) {
                Some(t @ (Ty::Owned(_) | Ty::Box(..) | Ty::Slot(..))) => Some(format!("`{}`", self.show(&t))),
                _ => Some("a borrow".into()),
            },
            ExprKind::Index { base, .. } => {
                let mut t = self.ty(base);
                while let Some(Ty::Ref { inner, .. }) = t {
                    t = Some(*inner);
                }
                Some(match t {
                    Some(Ty::List(..)) => "a list element".into(),
                    _ => "an array element".into(),
                })
            }
            ExprKind::Field { base, name } if self.res.get(self.file, name.span).is_none() => {
                match self.ty(base) {
                    Some(t @ Ty::Ref { .. }) => Some(format!("a borrow (`{}`)", self.show(&t))),
                    Some(t @ (Ty::Owned(_) | Ty::Box(..))) => Some(format!("`{}`", self.show(&t))),
                    _ => self.behind(base),
                }
            }
            _ => None,
        }
    }

    // ---- uses ------------------------------------------------------------------

    /// Reports a use of a place that has moved, or that is inside or
    /// contains one that has.
    fn use_place(&mut self, span: Span, p: &Place) {
        let Some(moved) = &self.state else { return };
        let Some(m) = moved
            .iter()
            .find(|m| p.within(&m.place) || m.place.within(p))
            .cloned()
        else {
            return;
        };
        let partly = m.place != *p && m.place.within(p);
        let name = self.place_name(if partly { p } else { &m.place });
        let message = if partly {
            format!("use of partly moved value `{name}`")
        } else {
            format!("use of moved value `{name}`")
        };
        // A move in a loop that meets itself in the next iteration gets one
        // label, not two on the same spot.
        let label = if m.at == span {
            "value moved here, in the previous iteration of the loop"
        } else {
            "value used after move"
        };
        let Some(i) = self.error(span, "E0301", message, label) else {
            return;
        };
        if m.at != span {
            let at = match &m.into {
                Some(c) => format!("value moved into channel `{c}` here"),
                None if m.at.lo > span.lo => "value moved here, in the previous iteration of the loop".into(),
                None => "value moved here".into(),
            };
            let source = &self.program.file(self.file).source;
            let d = std::mem::replace(&mut self.diags[i], Diagnostic::error(""));
            self.diags[i] = source.secondary(d, m.at, at);
        }
        let shown = self.show(&m.ty);
        if let Some((name, arg)) = self.uncopied_arg(&m.ty) {
            self.add(i, |d| {
                d.help(format!(
                    "`{name}` is `Copy` only when its type arguments are, and `{arg}` is not"
                ))
            });
            return;
        }
        match m.ty {
            Ty::Adt(..) => self.add(i, |d| {
                d.help(format!(
                    "`{shown}` is not `Copy`; add `@derive(Copy)` to its declaration"
                ))
            }),
            Ty::Param { .. } if m.into.is_none() => self.add(i, |d| {
                d.note(format!("`{shown}` is not `Copy`, so it moves"))
                    .help(if shown.contains('.') {
                        format!("add `where {shown}: Copy` to copy it instead")
                    } else {
                        format!("add the bound `{shown}: Copy` to copy it instead")
                    })
            }),
            _ => {
                self.add(i, |d| d.note(format!("`{shown}` is not `Copy`, so it moves")));
                // Into a channel: the value can't be copied, so say who has
                // it and what to do instead.
                if let Some(c) = &m.into {
                    let help = format!(
                        "the task that receives from `{c}` owns it now; finish with `{name}` before sending it"
                    );
                    self.add(i, |d| d.help(help));
                }
            }
        }
    }

    /// An expression used as a value: a place whose type isn't `Copy`
    /// moves.
    fn value(&mut self, e: &Expr) {
        self.value_into(e, None);
    }

    fn value_into(&mut self, e: &Expr, into: Option<String>) {
        let t = self.ty(e);
        let moves = t.as_ref().is_some_and(|t| !self.copy(t));
        let kind = if moves && self.place(e).is_some() {
            Access::Move
        } else {
            Access::Read
        };
        self.access(e, kind);
        if let Some(p) = self.place(e) {
            self.use_place(e.span, &p);
            if !moves {
                return;
            }
            let t = t.expect("checked above");
            let outer = match p.root {
                Root::Local(l) => self.pars.last().is_some_and(|inner| !inner.declared.contains(&l)),
                Root::SelfValue => !self.pars.is_empty(),
            };
            let captured = match p.root {
                Root::Local(l) => self.closures.last().is_some_and(|c| !c.declared.contains(&l)),
                Root::SelfValue => !self.closures.is_empty(),
            };
            if captured {
                let name = self.place_name(&p);
                if let Some(i) = self.error(
                    e.span,
                    "E0306",
                    format!("cannot move `{name}` out of a closure"),
                    &format!("moves a `{}` declared outside the closure", self.show(&t)),
                ) {
                    self.add(i, |d| {
                        d.note("a closure borrows what it uses from around it, and may be called more than once")
                            .help("borrow it with `&` instead, or move it before the closure and pass it in as a parameter")
                    });
                }
                return;
            }
            if outer {
                let name = self.place_name(&p);
                if let Some(i) = self.error(
                    e.span,
                    "E1501",
                    format!("cannot move `{name}` into a thread of `par`"),
                    &format!("moves a `{}` declared outside the `par` body", self.show(&t)),
                ) {
                    self.add(i, |d| {
                        d.note("every thread of the body would try to take it").help(
                            "borrow it with `&` instead, or make a copy for each thread inside the body",
                        )
                    });
                }
                return;
            }
            if self.task
                && let Root::Local(l) = p.root
                && let kind @ (LocalKind::Owns | LocalKind::State) = self.res.local(l).kind
            {
                let what = if kind == LocalKind::Owns { "owns" } else { "state" };
                let name = self.place_name(&p);
                if let Some(i) = self.error(
                    e.span,
                    "E0306",
                    format!("cannot move `{name}` out of the task"),
                    &format!("moves a `{}`", self.show(&t)),
                ) {
                    self.add(i, |d| {
                        d.note(format!("`{what}` values stay with the task between activations"))
                            .help("borrow it with `&` or `&var` instead")
                    });
                }
                return;
            }
            if let Some(s) = &mut self.state {
                s.push(Moved {
                    place: p,
                    at: e.span,
                    ty: t,
                    into,
                });
            }
            return;
        }
        if moves && let Some(why) = self.behind(e) {
            let t = t.expect("checked above");
            let shown = self.show(&t);
            let text = self.text(strip(e).span);
            if let Some(i) = self.error(
                e.span,
                "E0306",
                format!("cannot move `{text}` out of {why}"),
                &format!("moves a `{shown}`, which is not `Copy`"),
            ) {
                let help = match t {
                    _ if let Some((name, arg)) = self.uncopied_arg(&t) => format!(
                        "borrow it with `&` instead; `{name}` is `Copy` only when its type arguments are, and `{arg}` is not"
                    ),
                    Ty::Adt(..) => format!("borrow it with `&` instead, or add `@derive(Copy)` to `{shown}`"),
                    Ty::Param { .. } => {
                        if shown.contains('.') {
                            format!("borrow it with `&` instead, or add `where {shown}: Copy`")
                        } else {
                            format!("borrow it with `&` instead, or add the bound `{shown}: Copy`")
                        }
                    }
                    _ => "borrow it with `&` instead".into(),
                };
                self.add(i, |d| d.help(help));
            }
        }
        self.walk(e);
    }

    /// Whether `receiver.name(...)` takes a format string: `log.info`, or
    /// `write` on a text.
    fn formats(&self, receiver: &Expr, name: &str) -> bool {
        if let ExprKind::Name(id) = &strip(receiver).kind
            && let Some(Res::Prelude(p)) = self.res.get(self.file, id.span)
        {
            return p.name == "log";
        }
        let mut t = self.ty(receiver);
        while let Some(Ty::Ref { inner, .. }) = t {
            t = Some(*inner);
        }
        name == "write" && matches!(t, Some(Ty::Text(_)))
    }

    /// An expression read without moving: a borrow, a receiver taken by
    /// reference, a comparison operand.
    fn read(&mut self, e: &Expr) {
        self.access(e, Access::Read);
        match self.place(e) {
            Some(p) => self.use_place(e.span, &p),
            None => self.walk(e),
        }
    }

    /// The base of a field, index or `*`: checked for moves only, as the
    /// whole path was checked against the live borrows.
    fn within(&mut self, e: &Expr) {
        match self.place(e) {
            Some(p) => self.use_place(e.span, &p),
            None => self.walk(e),
        }
    }

    /// An argument: a `&var` binding passed on is reborrowed, not moved
    /// (SPEC 9.2).
    fn arg(&mut self, e: &Expr) {
        if matches!(self.ty(e), Some(Ty::Ref { mutable: true, .. })) && self.place(e).is_some() {
            self.read(e);
        } else {
            self.value(e);
        }
    }

    // ---- expressions --------------------------------------------------------------

    fn walk(&mut self, e: &Expr) {
        let e = strip(e);
        match &e.kind {
            ExprKind::Number(_)
            | ExprKind::Quantity(..)
            | ExprKind::Str(_)
            | ExprKind::Bytes(_)
            | ExprKind::Char(_)
            | ExprKind::Bool(_)
            | ExprKind::Name(_)
            | ExprKind::SelfValue
            | ExprKind::Variant(_)
            | ExprKind::Error
            | ExprKind::Paren(_) => {}
            // The caller checked the whole path against the live borrows.
            ExprKind::Field { base, .. } => self.within(base),
            ExprKind::Call { callee, args } => {
                self.walk(callee);
                let mark = self.mark();
                for a in args {
                    self.arg(&a.value);
                    self.lasting(mark, Lasts::Call);
                }
                self.release(mark);
            }
            ExprKind::Await(x) => self.walk(x),
            ExprKind::MethodCall { receiver, name, args }
                if name.name == "scope"
                    && matches!(
                        self.res.get(self.file, strip(receiver).span),
                        Some(Res::Prelude(p)) if p.name == "thread"
                    ) =>
            {
                self.thread_scope(e, args);
            }
            ExprKind::MethodCall { receiver, name, args }
                if name.name == "spawn" && matches!(self.ty(receiver), Some(Ty::Scope)) =>
            {
                self.read(receiver);
                self.spawn(name, args);
            }
            ExprKind::MethodCall { receiver, name, args } => {
                let key = (self.file, e.span.lo, e.span.hi);
                // An iterator chain (SPEC F.10): what `xs.iter()` and each
                // adapter borrow lasts until the method that uses the
                // iterator up, since the whole chain runs as one loop.
                let iter = |t: Option<Ty>| matches!(t, Some(Ty::Iter(_)));
                let stage = iter(self.ty(e));
                let on_iter = iter(self.ty(receiver));
                let chain = self.mark();
                if stage && !on_iter {
                    self.borrow(e, false, receiver);
                } else if self.types.consumes.contains(&key) {
                    self.value(receiver);
                } else {
                    self.read(receiver);
                }
                let mark = self.mark();
                let into = match (name.name.as_str(), self.ty(receiver), &strip(receiver).kind) {
                    (
                        "send" | "try_send",
                        Some(Ty::Endpoint { rx: false, .. }),
                        ExprKind::Field { base, .. },
                    ) => Some(self.text(base.span)),
                    _ => None,
                };
                for a in args {
                    match &into {
                        Some(c) => self.value_into(&a.value, Some(c.clone())),
                        None => self.arg(&a.value),
                    }
                    self.lasting(mark, Lasts::Call);
                }
                // `log.info("{x}")` and `t.write("{x}")` read what their
                // placeholders name.
                if let [Arg { name: None, value }] = args.as_slice()
                    && let ExprKind::Str(_) = &strip(value).kind
                    && self.formats(receiver, &name.name)
                {
                    let span = strip(value).span;
                    let raw = self.text(span);
                    for p in aether_types::format::placeholders(&raw, span.lo as usize) {
                        self.read(&p);
                        self.lasting(mark, Lasts::Call);
                    }
                }
                // `&var self` borrows the receiver for the call, after the
                // arguments are worked out, so `v.push(v.len())` is fine.
                if self.types.mutates.contains(&key) {
                    self.access(receiver, Access::Exclusive);
                }
                if stage {
                    self.lasting(chain, Lasts::Chain);
                } else if on_iter {
                    self.release(chain);
                } else {
                    self.release(mark);
                }
            }
            ExprKind::Index { base, index } => {
                self.within(base);
                self.value(index);
            }
            ExprKind::Range { lo, hi, .. } => {
                for x in lo.iter().chain(hi) {
                    self.value(x);
                }
            }
            ExprKind::Unary {
                op: UnOp::Deref,
                expr,
            } => self.within(expr),
            ExprKind::Unary { expr, .. } => self.read(expr),
            ExprKind::Borrow { mutable, expr } => self.borrow(e, *mutable, expr),
            ExprKind::Binary { lhs, rhs, .. } => {
                self.read(lhs);
                self.read(rhs);
            }
            ExprKind::Cast { expr, .. } | ExprKind::Try(expr) => self.value(expr),
            ExprKind::Struct { fields, .. } => {
                for f in fields {
                    match &f.value {
                        Some(v) => self.value(v),
                        // `Reading { temp }` uses the local `temp`.
                        None => self.value(&Expr {
                            kind: ExprKind::Name(f.name.clone()),
                            span: f.name.span,
                        }),
                    }
                }
            }
            ExprKind::Array(xs) | ExprKind::Tuple(xs) => {
                for x in xs {
                    self.value(x);
                }
            }
            ExprKind::ArrayRepeat { value, .. } => self.value(value),
            ExprKind::Block(b) => self.block(b),
            ExprKind::Closure(c) => self.closure(e, c),
            ExprKind::Par(b) => {
                self.enter_par(e.span, true);
                for (k, s) in b.stmts.iter().enumerate() {
                    if let Some(p) = self.pars.last_mut() {
                        p.stmt = k;
                    }
                    self.block(&Block {
                        stmts: vec![s.clone()],
                        span: s.span,
                    });
                }
                self.leave_par();
            }
            ExprKind::If { cond, then, else_ } => {
                let mark = self.mark();
                self.cond(cond);
                match **cond {
                    Cond::Let { .. } => self.lasting(mark, Lasts::IfLet),
                    Cond::Expr(_) => self.release(mark),
                }
                let before = self.state.clone();
                self.block(then);
                let after_then = std::mem::replace(&mut self.state, before);
                if let Some(x) = else_ {
                    self.value(x);
                }
                self.state = join(after_then, self.state.take());
                self.release(mark);
            }
            ExprKind::Match { scrutinee, arms } => {
                let mark = self.mark();
                self.scrutinee(scrutinee, arms.iter().map(|a| &a.pat));
                self.lasting(mark, Lasts::Match);
                let before = self.state.clone();
                let mut after: State = None;
                for arm in arms {
                    self.state = before.clone();
                    self.declare(&arm.pat);
                    if let Some(g) = &arm.guard {
                        self.read(g);
                    }
                    self.value(&arm.body);
                    after = join(after, self.state.take());
                }
                self.state = after;
                self.release(mark);
            }
            ExprKind::For { pat, iter, body, par } => {
                let mark = self.mark();
                self.value(iter);
                self.lasting(mark, Lasts::Loop);
                if *par {
                    self.enter_par(e.span, false);
                }
                self.looping(
                    &|mv: &mut Mv| {
                        mv.declare(pat);
                        mv.block(body);
                    },
                    true,
                );
                if *par {
                    self.leave_par();
                }
                self.release(mark);
            }
            ExprKind::While { cond, body, .. } => self.looping(
                &|mv: &mut Mv| {
                    let mark = mv.mark();
                    mv.cond(cond);
                    match **cond {
                        Cond::Let { .. } => mv.lasting(mark, Lasts::Loop),
                        Cond::Expr(_) => mv.release(mark),
                    }
                    mv.block(body);
                    mv.release(mark);
                },
                true,
            ),
            ExprKind::Loop(body) => self.looping(&|mv: &mut Mv| mv.block(body), false),
            ExprKind::Break(v) => {
                if let Some(v) = v {
                    self.value(v);
                }
                let s = self.state.take();
                if let Some(f) = self.loops.last_mut() {
                    f.breaks.push(s);
                }
            }
            ExprKind::Continue => {
                let s = self.state.take();
                if let Some(f) = self.loops.last_mut() {
                    f.continues.push(s);
                }
            }
            ExprKind::Return(v) => {
                if let Some(v) = v {
                    self.value(v);
                }
                self.state = None;
            }
            ExprKind::Raise(x) => {
                self.value(x);
                self.state = None;
            }
        }
    }

    /// Walks a loop body twice: the second time starts with what the first
    /// moved, so a move meets the next iteration's use. `may_skip` is set
    /// for `for` and `while`, which can finish without a `break`.
    fn looping(&mut self, body: &dyn Fn(&mut Self), may_skip: bool) {
        let before = self.state.clone();
        self.loops.push(Frame::default());
        body(self);
        let first = self.loops.pop().expect("pushed");
        let mut head = join(before, self.state.take());
        for c in first.continues {
            head = join(head, c);
        }
        self.state = head.clone();
        self.loops.push(Frame::default());
        body(self);
        let second = self.loops.pop().expect("pushed");
        let mut after: State = None;
        for b in first.breaks.into_iter().chain(second.breaks) {
            after = join(after, b);
        }
        if may_skip {
            after = join(after, head);
            after = join(after, self.state.take());
            for c in second.continues {
                after = join(after, c);
            }
        }
        self.state = after;
    }

    fn cond(&mut self, c: &Cond) {
        match c {
            Cond::Expr(e) => self.value(e),
            Cond::Let { pat, value } => {
                self.scrutinee(value, std::iter::once(pat));
                self.declare(pat);
            }
        }
    }

    // ---- patterns ----------------------------------------------------------------

    fn bound(&self, p: &Pat, out: &mut Vec<LocalId>) {
        match &p.kind {
            PatKind::Ident { name, .. } => {
                if let Some(Res::Local(l)) = self.res.get(self.file, name.span) {
                    out.push(l);
                }
            }
            PatKind::Tuple(ps) | PatKind::Or(ps) => ps.iter().for_each(|p| self.bound(p, out)),
            PatKind::Variant { args, .. } => {
                for p in args.iter().flatten() {
                    self.bound(p, out);
                }
            }
            PatKind::Struct { fields, .. } => {
                for f in fields {
                    match &f.pat {
                        Some(p) => self.bound(p, out),
                        None => {
                            if let Some(Res::Local(l)) = self.res.get(self.file, f.name.span) {
                                out.push(l);
                            }
                        }
                    }
                }
            }
            PatKind::Wild | PatKind::Literal(_) | PatKind::Range { .. } | PatKind::Error => {}
        }
    }

    /// The value a pattern matches moves if a binding takes part of it by
    /// value and that part isn't `Copy`. Matching on a borrow binds borrows.
    fn scrutinee<'p>(&mut self, e: &Expr, pats: impl Iterator<Item = &'p Pat>) {
        if matches!(self.ty(e), Some(Ty::Ref { .. })) {
            return self.read(e);
        }
        let mut locals = Vec::new();
        for p in pats {
            self.bound(p, &mut locals);
        }
        let moves = locals
            .iter()
            .any(|l| self.types.locals.get(l).is_some_and(|t| !self.copy(t)));
        if moves { self.value(e) } else { self.read(e) }
    }

    /// New bindings are new values, even in a loop.
    fn declare(&mut self, p: &Pat) {
        let mut locals = Vec::new();
        self.bound(p, &mut locals);
        if let Some(inner) = self.pars.last_mut() {
            inner.declared.extend(locals.iter().copied());
        }
        if let Some(inner) = self.closures.last_mut() {
            inner.declared.extend(locals.iter().copied());
        }
        if let Some(s) = &mut self.state {
            s.retain(|m| !matches!(m.place.root, Root::Local(l) if locals.contains(&l)));
        }
    }

    // ---- statements ----------------------------------------------------------------

    fn block(&mut self, b: &Block) {
        let block = self.mark();
        for s in &b.stmts {
            let mark = self.mark();
            // A `let` that binds a borrow keeps it until the end of the
            // block; every other borrow in a statement ends with it.
            let mut keep = false;
            match &s.kind {
                StmtKind::Let {
                    pat, value, else_, ..
                } => {
                    self.scrutinee(value, std::iter::once(pat));
                    keep = self.binds_borrow(value);
                    if let Some(b) = else_ {
                        let before = self.state.clone();
                        self.block(b);
                        self.state = before;
                    }
                    self.declare(pat);
                }
                StmtKind::Assign { target, op, value } => {
                    self.value(value);
                    keep = self.binds_borrow(value);
                    self.access(target, Access::Assign);
                    match (op, self.place(target)) {
                        (AssignOp::Set, Some(p)) => {
                            // Assigning to a field of a moved value uses it.
                            let whole_moved = self
                                .state
                                .as_ref()
                                .is_some_and(|s| s.iter().any(|m| p.within(&m.place) && m.place != p));
                            if whole_moved {
                                self.use_place(target.span, &p);
                            }
                            if let Some(s) = &mut self.state {
                                s.retain(|m| !m.place.within(&p));
                            }
                        }
                        (AssignOp::Set, None) => self.walk(target),
                        _ => self.read(target),
                    }
                }
                StmtKind::Expr(e) => self.value(e),
                StmtKind::Error => {}
            }
            if keep {
                self.lasting(mark, Lasts::Block);
            } else {
                self.release(mark);
            }
        }
        self.release(block);
    }

    /// Adds a secondary label to diagnostic `i`.
    fn secondary(&mut self, i: usize, span: Span, text: &str) {
        let source = &self.program.file(self.file).source;
        let d = std::mem::replace(&mut self.diags[i], Diagnostic::error(""));
        self.diags[i] = source.secondary(d, span, text);
    }

    fn enter_par(&mut self, span: Span, block: bool) {
        let n = if block { 3 } else { 7 };
        self.pars.push(Par {
            start: Span::new(span.lo as usize, (span.lo + n).min(span.hi) as usize),
            block,
            declared: HashSet::new(),
            stmt: 0,
            uses: Vec::new(),
            spawns: None,
            depth: self.closures.len(),
        });
    }

    /// `thread.scope(f)` (SPEC F.11): checked like `par { }`, with the
    /// scope's closure and each spawned closure as threads.
    fn thread_scope(&mut self, call: &Expr, args: &[Arg]) {
        self.enter_par(call.span, true);
        if let Some(p) = self.pars.last_mut() {
            p.start = Span::new(
                call.span.lo as usize,
                (call.span.lo + 12).min(call.span.hi) as usize,
            );
            p.spawns = Some(vec![(call.span, false)]);
        }
        let mark = self.mark();
        for a in args {
            self.arg(&a.value);
        }
        self.lasting(mark, Lasts::Call);
        self.release(mark);
        self.leave_par();
    }

    /// `s.spawn(f)`: `f` runs on a thread of its own.
    fn spawn(&mut self, name: &Ident, args: &[Arg]) {
        let many = !self.loops.is_empty()
            || self
                .pars
                .last()
                .is_some_and(|p| self.closures.len() > p.depth + 1);
        let before = match self.pars.last_mut() {
            Some(Par {
                spawns: Some(s),
                stmt,
                ..
            }) => {
                s.push((name.span, many));
                let before = *stmt;
                *stmt = s.len() - 1;
                Some(before)
            }
            _ => None,
        };
        let mark = self.mark();
        for a in args {
            self.arg(&a.value);
        }
        self.lasting(mark, Lasts::Call);
        self.release(mark);
        if let (Some(b), Some(p)) = (before, self.pars.last_mut()) {
            p.stmt = b;
        }
    }

    /// Records a use of a place inside a `par` body, if it was declared
    /// outside it.
    pub(super) fn par_use(&mut self, p: &Place, kind: Access, span: Span) {
        if let Some(c) = self.closures.last_mut()
            && !matches!(p.root, Root::Local(l) if c.declared.contains(&l))
        {
            let writes = matches!(kind, Access::Exclusive | Access::Assign | Access::Move);
            c.uses.push((p.clone(), writes, span));
        }
        let Some(inner) = self.pars.last_mut() else { return };
        if let Root::Local(l) = p.root
            && inner.declared.contains(&l)
        {
            // In a spawned thread, what's declared in the scope is a copy
            // (SPEC F.11): changing it would change only the copy.
            let copied = inner.spawns.is_some()
                && inner.stmt != 0
                && matches!(kind, Access::Exclusive | Access::Assign | Access::Move)
                && !self.closures.last().is_some_and(|c| c.declared.contains(&l));
            if copied {
                let name = self.place_name(p);
                if let Some(i) = self.error(
                    span,
                    "E1502",
                    format!("a spawned thread can't change `{name}`, which it copies"),
                    "changed here",
                ) {
                    self.add(i, |d| {
                        d.note("what's declared inside `thread.scope` is copied into each thread that uses it")
                            .help("declare it before `thread.scope` to share it, or change a variable of the thread's own")
                    });
                }
            }
            return;
        }
        let writes = matches!(kind, Access::Exclusive | Access::Assign);
        inner.uses.push((p.clone(), writes, span, inner.stmt));
    }

    /// `E1502`: a place declared outside a `par` body that one thread
    /// changes while another uses it.
    fn leave_par(&mut self) {
        let Some(par) = self.pars.pop() else { return };
        let mut reported: Vec<Place> = Vec::new();
        for (i, (p, writes, at, stmt)) in par.uses.iter().enumerate() {
            if reported.iter().any(|r| p.within(r) || r.within(p)) {
                continue;
            }
            let name = self.place_name(p);
            if let Some(spawns) = &par.spawns {
                let many = spawns.get(*stmt).filter(|s| s.1).map(|s| s.0);
                if let Some(at_spawn) = many
                    && *writes
                {
                    reported.push(p.clone());
                    if let Some(d) = self.error(
                        *at,
                        "E1502",
                        format!("`{name}` is mutated from several threads at once"),
                        &format!("needs `&var {name}`, which only one thread may hold"),
                    ) {
                        self.secondary(d, at_spawn, "this spawns a thread more than once");
                        self.add(d, |d| {
                            d.help("to change one element of an array per thread, use `par for x in &var xs`; otherwise give each thread its own variable, declared before `thread.scope`")
                        });
                    }
                    continue;
                }
                let other = par.uses[..i]
                    .iter()
                    .find(|(q, w, _, s)| s != stmt && (q.within(p) || p.within(q)) && (*w || *writes));
                let Some((_, other_writes, other_at, _)) = other else {
                    continue;
                };
                reported.push(p.clone());
                let label = if *writes { "changed here" } else { "used here" };
                let other_label = if *other_writes {
                    "changed here, by another thread"
                } else {
                    "used here, by another thread"
                };
                let other_at = *other_at;
                if let Some(d) = self.error(
                    *at,
                    "E1502",
                    format!("`{name}` is mutated from several threads at once"),
                    label,
                ) {
                    self.secondary(d, other_at, other_label);
                    self.add(d, |d| {
                        d.note("each spawned closure runs on a thread of its own, at the same time as the rest of the scope's closure")
                            .help("change it in one thread only, and use it after `thread.scope`")
                    });
                }
                continue;
            }
            if !par.block {
                if !writes {
                    continue;
                }
                reported.push(p.clone());
                if let Some(d) = self.error(
                    *at,
                    "E1502",
                    format!("`{name}` is mutated from several threads at once"),
                    &format!("needs `&var {name}`, which only one thread may hold"),
                ) {
                    self.secondary(d, par.start, "body runs on many threads");
                    self.add(d, |d| {
                        d.help(
                            "go over `&var` of the collection to change one element per thread, \
                             or give each thread its own value and combine them after `par`",
                        )
                    });
                }
                continue;
            }
            // `par { }`: another statement's use of the same place.
            let other = par.uses[..i]
                .iter()
                .find(|(q, w, _, s)| s != stmt && (q.within(p) || p.within(q)) && (*w || *writes));
            let Some((_, other_writes, other_at, _)) = other else {
                continue;
            };
            reported.push(p.clone());
            let label = if *writes { "changed here" } else { "used here" };
            let other_label = if *other_writes {
                "changed here, by another thread"
            } else {
                "used here, by another thread"
            };
            let other_at = *other_at;
            if let Some(d) = self.error(
                *at,
                "E1502",
                format!("`{name}` is mutated from several threads at once"),
                label,
            ) {
                self.secondary(d, other_at, other_label);
                self.add(d, |d| {
                    d.note("each statement of `par { }` runs on a thread of its own")
                        .help("change it in one statement only, and use it after `par`")
                });
            }
        }
        // Moving out, assigning and borrowing in the body count as uses
        // where the `par` is, for the code around it.
        if let Some(outer) = self.pars.last_mut() {
            for (p, writes, at, _) in par.uses {
                if let Root::Local(l) = p.root
                    && outer.declared.contains(&l)
                {
                    continue;
                }
                outer.uses.push((p, writes, at, outer.stmt));
            }
        }
    }

    /// `|params| body` (SPEC F.9). The body is checked like a function's,
    /// with what it uses from around it recorded; then the closure borrows
    /// each of those variables, exclusively if the body changes it, for as
    /// long as a borrow written in its place would last.
    fn closure(&mut self, e: &Expr, c: &Closure) {
        // Like a function, a closure can't return a borrow: what it
        // borrows could be moved while the result lives on.
        let ret = match self.ty(e) {
            Some(Ty::Fn { ret, .. }) => Some(*ret),
            Some(Ty::Ref { inner, .. }) => match *inner {
                Ty::Fn { ret, .. } => Some(*ret),
                _ => None,
            },
            _ => None,
        };
        if let Some(r) = ret
            && holds_ref(&r)
        {
            let shown = self.show(&r);
            if let Some(i) = self.error(
                e.span,
                "E0190",
                "a closure can't return a borrow in M1".into(),
                &format!("returns `{shown}`"),
            ) {
                self.add(i, |d| {
                    d.help("return the value itself, or a copy of what you need")
                });
            }
        }
        let declared = c
            .params
            .iter()
            .filter_map(|p| match self.res.get(self.file, p.name.span) {
                Some(Res::Local(l)) => Some(l),
                _ => None,
            })
            .collect();
        self.closures.push(ClosureCx {
            declared,
            uses: Vec::new(),
        });
        // The body runs when the closure is called, not here: its moves and
        // borrows are its own, and the borrows live around it are checked
        // against the closure's own below.
        let state = self.state.clone();
        let borrows = std::mem::take(&mut self.borrows);
        let loops = std::mem::take(&mut self.loops);
        self.value(&c.body);
        self.state = state;
        self.borrows = borrows;
        self.loops = loops;
        let Some(cx) = self.closures.pop() else { return };
        if let Some(outer) = self.closures.last_mut() {
            for (p, w, at) in &cx.uses {
                if !matches!(p.root, Root::Local(l) if outer.declared.contains(&l)) {
                    outer.uses.push((p.clone(), *w, *at));
                }
            }
        }
        // Each variable is borrowed whole: the environment holds a borrow
        // of it.
        let mut whole: Vec<(Place, bool, Span)> = Vec::new();
        for (p, writes, at) in cx.uses {
            let root = Place {
                root: p.root,
                path: Vec::new(),
            };
            match whole.iter_mut().find(|(q, _, _)| *q == root) {
                Some((_, w, used)) => {
                    if writes && !*w {
                        *w = true;
                        *used = at;
                    }
                }
                None => whole.push((root, writes, at)),
            }
        }
        if self.state.is_none() {
            return;
        }
        for (p, writes, used) in whole {
            self.capture(p, writes, e.span, used);
        }
    }

    /// Does this value hold a borrow, so a `let` binding it keeps it?
    fn binds_borrow(&self, value: &Expr) -> bool {
        matches!(strip(value).kind, ExprKind::Borrow { .. }) || matches!(self.ty(value), Some(Ty::Ref { .. }))
    }
}
