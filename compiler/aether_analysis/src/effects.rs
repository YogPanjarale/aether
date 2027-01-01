//! Effects (SPEC.md 8.1), the real-time rules (8.2) and fault handlers
//! (8.3).
//!
//! Every function body gets a summary: whether it touches hardware, how long
//! it can block, which faults it raises, and its first loop without a
//! bound. Summaries are combined through calls, so a task's summary covers
//! everything it calls. Then:
//!
//! - a function that declares `uses`, and every public one, must declare
//!   what it does (`E0401`);
//! - a task must not block without a bound (`E0402`) or loop without one
//!   (`E0504`);
//! - a task that can raise a fault needs `on fault` (`E0901`);
//! - a task with a written `deadline` must not allocate from a heap
//!   (`E0405`).

use std::collections::HashMap;

use aether_diag::Diagnostic;
use aether_resolve::{DefId, DefKind, FileId, Program, Res, Resolution};
use aether_syntax::Span;
use aether_syntax::ast::*;
use aether_syntax::token::Number;
use aether_types::{Const, Overflow, Ty, Types, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Site {
    file: FileId,
    span: Span,
}

/// Where something a task must not do comes from: the operation itself,
/// and the calls that lead to it from the body being checked.
#[derive(Clone, Debug)]
struct Origin {
    /// What it is, as in "`send` on channel `commands`".
    what: String,
    at: Site,
    /// More about it, shown when it's in the task body itself.
    note: Option<String>,
    help: Option<String>,
    /// The call in the current body that leads to it, and the functions on
    /// the way (outermost first).
    via: Option<Site>,
    path: Vec<String>,
    /// Blocking that's unbounded only because of a loop without a bound;
    /// `E0504` reports that loop instead.
    endless_loop: bool,
    /// A function's `uses block` without a bound, rather than an operation.
    declared: bool,
}

#[derive(Clone, Debug, Default)]
enum Blocking {
    #[default]
    None,
    Bounded(i64),
    Unbounded(Box<Origin>),
}

#[derive(Clone, Debug)]
struct Raise {
    fault: DefId,
    /// `SensorFault.ReadFailed`, or just the type when the variant isn't
    /// written.
    text: String,
    at: Site,
}

#[derive(Clone, Debug, Default)]
struct Summary {
    hw: Option<Site>,
    block: Blocking,
    /// The first operation that blocks, bounded or not.
    block_at: Option<Site>,
    /// The call in the current body that leads to `hw` or `block_at`, and
    /// the function it calls (for `E0403`).
    hw_call: Option<(Site, String)>,
    block_call: Option<(Site, String)>,
    raises: Vec<Raise>,
    /// The heaps it allocates from (`alloc(h)`), by name, with where each
    /// comes from.
    allocs: Vec<(String, Site)>,
    /// The call in the current body that leads to the first of `allocs`,
    /// and the function it calls (for `E0405`).
    alloc_call: Option<(Site, String)>,
    endless: Option<Box<Origin>>,
    /// The code has an `.await`: a loop that has one gives the page back
    /// each time round, so it isn't endless for a web page.
    awaits: bool,
}

impl Summary {
    fn then(&mut self, other: Summary) {
        self.merge(other, |a, b| a.saturating_add(b));
    }

    fn or(&mut self, other: Summary) {
        self.merge(other, i64::max);
    }

    fn merge(&mut self, other: Summary, bounds: impl Fn(i64, i64) -> i64) {
        if self.hw.is_none() {
            self.hw_call = other.hw_call.clone();
        }
        self.hw = self.hw.or(other.hw);
        if self.block_at.is_none() {
            self.block_call = other.block_call.clone();
        }
        self.block_at = self.block_at.or(other.block_at);
        self.block = match (std::mem::take(&mut self.block), other.block) {
            // Blocking that's unbounded only inside an endless loop is
            // reported as the loop (`E0504`); a real one is worth more.
            (Blocking::Unbounded(a), Blocking::Unbounded(b)) if a.endless_loop && !b.endless_loop => {
                Blocking::Unbounded(b)
            }
            (u @ Blocking::Unbounded(_), _) | (Blocking::None, u) => u,
            (b, Blocking::None) => b,
            (Blocking::Bounded(_), u @ Blocking::Unbounded(_)) => u,
            (Blocking::Bounded(a), Blocking::Bounded(b)) => Blocking::Bounded(bounds(a, b)),
        };
        for r in other.raises {
            if !self.raises.iter().any(|x| x.text == r.text) {
                self.raises.push(r);
            }
        }
        if self.allocs.is_empty() {
            self.alloc_call = other.alloc_call.clone();
        }
        for a in other.allocs {
            if !self.allocs.iter().any(|x| x.0 == a.0) {
                self.allocs.push(a);
            }
        }
        if self.endless.is_none() {
            self.endless = other.endless;
        }
        self.awaits |= other.awaits;
    }

    /// The summary as seen through a call to `name` at `call`.
    fn through(mut self, call: Site, name: &str) -> Summary {
        let mark = |o: &mut Origin| {
            o.via = Some(call);
            o.path.insert(0, name.to_string());
        };
        if let Blocking::Unbounded(o) = &mut self.block {
            mark(o);
        }
        if let Some(o) = &mut self.endless {
            mark(o);
        }
        if self.hw.is_some() {
            self.hw_call = Some((call, name.to_string()));
        }
        if self.block_at.is_some() {
            self.block_call = Some((call, name.to_string()));
        }
        if !self.allocs.is_empty() {
            self.alloc_call = Some((call, name.to_string()));
        }
        self
    }
}

/// What a closure's body, or a function used as a value, does, counted
/// where it's written: it may be called any number of times, so bounded
/// blocking has no bound there.
fn any_times(mut s: Summary, at: Site, what: &str) -> Summary {
    if let Blocking::Bounded(ns) = s.block {
        s.block = Blocking::Unbounded(Box::new(Origin {
            what: format!("{what} that blocks (up to {} each call)", ns_text(ns)),
            at: s.block_at.unwrap_or(at),
            note: Some(format!(
                "{what} may be called any number of times, so its blocking has no bound"
            )),
            help: Some("block outside it, where the number of times is known".into()),
            via: None,
            path: Vec::new(),
            endless_loop: false,
            declared: false,
        }));
    }
    s
}

fn ns_text(ns: i64) -> String {
    aether_types::consts::duration(ns as f64 / 1e9)
}

fn strip(e: &Expr) -> &Expr {
    match &e.kind {
        ExprKind::Paren(x) => strip(x),
        _ => e,
    }
}

/// The keyword at the start of a loop, for its label.
fn keyword(span: Span, word: &str) -> Span {
    Span {
        lo: span.lo,
        hi: span.lo + word.len() as u32,
    }
}

/// The names of the program's heaps (`heaps`) or pools.
fn names(program: &Program, heaps: bool) -> Vec<String> {
    let mut out = Vec::new();
    for file in &program.files {
        for item in &file.ast.items {
            let ItemKind::System { members, .. } = &item.kind else {
                continue;
            };
            for m in members {
                match m {
                    SystemMember::Heap { name, .. } if heaps => out.push(name.name.clone()),
                    SystemMember::Pool { name, .. } if !heaps => out.push(name.name.clone()),
                    _ => {}
                }
            }
        }
    }
    out
}

/// What a function declares in `uses`.
#[derive(Default)]
struct Declared {
    hw: bool,
    /// `None`: no `block`. `Some(None)`: `block` without a bound.
    block: Option<Option<i64>>,
    raises: Vec<DefId>,
    /// `alloc(h)`: the heaps and pools named.
    allocs: Vec<String>,
}

struct Fx<'a> {
    program: &'a Program,
    res: &'a Resolution,
    types: &'a Types,
    /// `None` while a function's summary is being worked out (recursion).
    memo: HashMap<DefId, Option<Summary>>,
    /// The functions whose summaries are being worked out, outermost
    /// first: a call to one of them closes a cycle (`E0503`).
    active: Vec<DefId>,
    diags: Vec<Diagnostic>,
    /// The program's heaps and pools, by name: what `alloc(h)` can name.
    heaps: Vec<String>,
    pools: Vec<String>,
}

pub(crate) fn check(program: &Program, res: &Resolution, types: &Types) -> Vec<Diagnostic> {
    let mut fx = Fx {
        program,
        res,
        types,
        memo: HashMap::new(),
        active: Vec::new(),
        diags: Vec::new(),
        heaps: names(program, true),
        pools: names(program, false),
    };
    for id in 0..res.defs.len() {
        let d = DefId(id as u32);
        if let Some((file, item, decl)) = fx.function(d) {
            fx.declaration(file, decl);
            // A call through a bound has the effects the trait declares, so
            // a default body must keep to them (SPEC F.5). Its summary is
            // the declared one, so the body is walked here.
            let default = matches!(res.def(d).kind, DefKind::TraitMethod { .. });
            let s = if default {
                if !decl.has_body {
                    continue;
                }
                fx.active.push(d);
                let s = Body { fx: &mut fx, file }.block(&decl.body);
                fx.active.pop();
                s
            } else {
                fx.summary(d)
            };
            fx.undeclared(file, item, decl, &s, default);
        }
    }
    for (f, file) in program.files.iter().enumerate() {
        for item in &file.ast.items {
            if let ItemKind::System { members, .. } = &item.kind {
                let profile = aether_types::attrs::Profile::of(&item.attrs);
                for m in members {
                    if let SystemMember::Task(task) = m {
                        fx.task(FileId(f as u32), task, profile);
                    }
                }
            }
        }
    }
    fx.diags
}

/// Each task's total blocking bound in nanoseconds (`None` when it has no
/// bound), by file and the start of the task's name, as in
/// `TaskConsts`. The schedule analysis adds it to the response time (SPEC
/// 10.2).
pub(crate) fn task_blocking(
    program: &Program,
    res: &Resolution,
    types: &Types,
) -> HashMap<(FileId, u32), Option<i64>> {
    let mut fx = Fx {
        program,
        res,
        types,
        memo: HashMap::new(),
        active: Vec::new(),
        diags: Vec::new(),
        heaps: names(program, true),
        pools: names(program, false),
    };
    let mut out = HashMap::new();
    for (f, file) in program.files.iter().enumerate() {
        let file_id = FileId(f as u32);
        for item in &file.ast.items {
            let ItemKind::System { members, .. } = &item.kind else {
                continue;
            };
            for m in members {
                if let SystemMember::Task(task) = m {
                    let s = Body {
                        fx: &mut fx,
                        file: file_id,
                    }
                    .block(&task.body);
                    let bound = match s.block {
                        Blocking::None => Some(0),
                        Blocking::Bounded(ns) => Some(ns),
                        Blocking::Unbounded(_) => None,
                    };
                    out.insert((file_id, task.name.span.lo), bound);
                }
            }
        }
    }
    out
}

impl<'a> Fx<'a> {
    // ---- helpers --------------------------------------------------------------

    fn error(&mut self, site: Site, code: &'static str, message: String, label: &str) -> usize {
        let d = Diagnostic::error(message).with_code(code);
        self.diags
            .push(self.program.file(site.file).source.primary(d, site.span, label));
        self.diags.len() - 1
    }

    fn add(&mut self, i: usize, f: impl FnOnce(Diagnostic) -> Diagnostic) {
        let d = std::mem::replace(&mut self.diags[i], Diagnostic::error(""));
        self.diags[i] = f(d);
    }

    fn text(&self, site: Site) -> String {
        self.program.file(site.file).source.slice(site.span).to_string()
    }

    /// `file:line` of a site, for notes.
    fn at(&self, site: Site) -> String {
        let f = self.program.file(site.file);
        let line = f.source.line_col(site.span.lo).0;
        format!("{}:{line}", f.source.name)
    }

    /// A user function's file, item and declaration.
    fn function(&self, d: DefId) -> Option<(FileId, &'a Item, &'a FnDecl)> {
        let def = self.res.def(d);
        if !matches!(
            def.kind,
            DefKind::Fn | DefKind::Method { .. } | DefKind::TraitMethod { .. }
        ) {
            return None;
        }
        let path = def.item?;
        let program: &'a Program = self.program;
        let item = &program.file(path.file).ast.items[path.index];
        let item = match (&item.kind, path.member) {
            (ItemKind::Extend { items, .. } | ItemKind::Trait { items, .. }, Some(m)) => &items[m],
            _ => item,
        };
        match &item.kind {
            ItemKind::Fn(decl) => Some((path.file, item, decl)),
            _ => None,
        }
    }

    fn is_fault(&self, d: DefId) -> bool {
        let def = self.res.def(d);
        def.kind == DefKind::Enum
            && def.item.is_some_and(|p| {
                self.program.file(p.file).ast.items[p.index]
                    .attrs
                    .iter()
                    .any(|a| a.name.name == "fault")
            })
    }

    /// The type a `raise(F)` argument names.
    fn named_type(&self, file: FileId, e: &Expr) -> Option<DefId> {
        let id = match &strip(e).kind {
            ExprKind::Name(id) => id,
            ExprKind::Field { name, .. } => name,
            _ => return None,
        };
        match self.res.get(file, id.span) {
            Some(Res::Def(d)) => Some(d),
            _ => None,
        }
    }

    fn declared(&self, file: FileId, decl: &FnDecl) -> Declared {
        let mut d = Declared::default();
        for e in &decl.effects {
            match (e.name.name.as_str(), e.args.as_deref()) {
                ("hw", _) => d.hw = true,
                ("block", None | Some([])) => d.block = Some(None),
                ("block", Some([t])) => {
                    let ns = self
                        .types
                        .consts
                        .blocks
                        .get(&(file, t.span.lo, t.span.hi))
                        .copied();
                    // A bad duration was reported already; treat it as no bound.
                    d.block = Some(ns);
                }
                ("raise", Some(args)) => {
                    d.raises
                        .extend(args.iter().filter_map(|a| self.named_type(file, a)));
                }
                ("alloc", Some(args)) => {
                    for a in args {
                        if let ExprKind::Name(id) = &strip(a).kind {
                            d.allocs.push(id.name.clone());
                        }
                    }
                }
                _ => {}
            }
        }
        d
    }

    fn deadline(&self, file: FileId, task: &TaskDecl) -> Option<String> {
        let c = self.types.consts.tasks.get(&(file, task.name.span.lo))?;
        c.deadline_ns.or(c.period_ns).or(c.min_interval_ns).map(ns_text)
    }

    // ---- summaries ------------------------------------------------------------

    fn summary(&mut self, d: DefId) -> Summary {
        match self.memo.get(&d) {
            Some(Some(s)) => return s.clone(),
            // Recursion: the cycle adds nothing more.
            Some(None) => return Summary::default(),
            None => {}
        }
        let Some((file, _, decl)) = self.function(d) else {
            return Summary::default();
        };
        // A trait's method, called through a bound: whatever an
        // implementation does is within the trait's `uses`.
        if matches!(self.res.def(d).kind, DefKind::TraitMethod { .. }) {
            let at = Site {
                file,
                span: decl.name.span,
            };
            let declared = self.declared(file, decl);
            let s = Summary {
                hw: declared.hw.then_some(at),
                raises: declared
                    .raises
                    .iter()
                    .map(|&fault| Raise {
                        fault,
                        text: self.res.def(fault).name.clone(),
                        at,
                    })
                    .collect(),
                ..Summary::default()
            };
            self.memo.insert(d, Some(s.clone()));
            return s;
        }
        self.memo.insert(d, None);
        self.active.push(d);
        let s = Body { fx: self, file }.block(&decl.body);
        self.active.pop();
        self.memo.insert(d, Some(s.clone()));
        s
    }

    /// `E0503`: a call that closes a cycle in the call graph (SPEC 3.6).
    fn recursion(&mut self, d: DefId, call: Site) {
        let Some(start) = self.active.iter().position(|&a| a == d) else {
            return;
        };
        let names: Vec<String> = self.active[start..]
            .iter()
            .chain([&d])
            .map(|&f| format!("`{}`", self.res.def(f).name))
            .collect();
        let name = &names[0];
        let message = if names.len() == 2 {
            format!("{name} calls itself, so its stack has no bound")
        } else {
            format!("{name} calls itself through other functions, so its stack has no bound")
        };
        let i = self.error(call, "E0503", message, "this call closes the cycle");
        let cycle = names.join(" → ");
        self.add(i, |d| {
            d.note(format!("the cycle: {cycle}"))
                .help("Aether has no `@recursion` yet; use a bounded `for` loop instead")
        });
    }

    /// What a call to `d` does, as its caller sees it: what its body does,
    /// with a declared `block(t)` standing for the body's blocking.
    fn callee(&mut self, d: DefId, call: Site) -> Summary {
        if matches!(self.memo.get(&d), Some(None)) {
            self.recursion(d, call);
        }
        let mut s = self.summary(d);
        if let Some((file, _, decl)) = self.function(d) {
            let name = self.res.def(d).name.clone();
            let declared = self.declared(file, decl);
            for h in declared.allocs.into_iter().filter(|h| self.heaps.contains(h)) {
                if !s.allocs.iter().any(|x| x.0 == h) {
                    s.allocs.push((
                        h,
                        Site {
                            file,
                            span: decl.name.span,
                        },
                    ));
                }
            }
            let declared_block = declared.block;
            if declared_block.is_some() && s.block_at.is_none() {
                s.block_at = Some(Site {
                    file,
                    span: decl.name.span,
                });
            }
            match declared_block {
                Some(Some(ns)) if !matches!(s.block, Blocking::Unbounded(_)) => {
                    s.block = Blocking::Bounded(ns)
                }
                Some(None) => {
                    s.block = Blocking::Unbounded(Box::new(Origin {
                        what: format!("`{name}` declares `uses block` with no bound"),
                        at: Site {
                            file,
                            span: decl.name.span,
                        },
                        note: None,
                        help: None,
                        via: None,
                        path: Vec::new(),
                        endless_loop: false,
                        declared: true,
                    }))
                }
                _ => {}
            }
            return s.through(call, &name);
        }
        s
    }

    // ---- declarations (E0401) --------------------------------------------------

    /// Checks the effects a `uses` clause names.
    fn declaration(&mut self, file: FileId, decl: &FnDecl) {
        for e in &decl.effects {
            let site = Site {
                file,
                span: e.name.span,
            };
            let args = e.args.as_deref();
            match e.name.name.as_str() {
                "hw" if args.is_some() => {
                    self.error(site, "E0202", "`hw` takes no arguments".into(), "write just `hw`");
                }
                "block" if args.is_some_and(|a| a.len() > 1) => {
                    self.error(
                        site,
                        "E0202",
                        "`block` takes at most one duration".into(),
                        "too many arguments",
                    );
                }
                "raise" => match args {
                    None | Some([]) => {
                        let i = self.error(
                            site,
                            "E0202",
                            "`raise` needs a fault type".into(),
                            "no fault type",
                        );
                        self.add(i, |d| d.help("name the fault type: `raise(SensorFault)`"));
                    }
                    Some(args) => {
                        for a in args {
                            if !self.named_type(file, a).is_some_and(|d| self.is_fault(d)) {
                                let text = self.text(Site { file, span: a.span });
                                let i = self.error(
                                    Site { file, span: a.span },
                                    "E0201",
                                    format!("`{text}` is not a fault type"),
                                    "expected a type marked `@fault`",
                                );
                                self.add(i, |d| d.note("`raise(F)` names an enum declared with `@fault`"));
                            }
                        }
                    }
                },
                "hw" | "block" => {}
                "await" if decl.is_async => {}
                "await" => {
                    let i = self.error(
                        site,
                        "E0208",
                        "only an async function can use `await`".into(),
                        "not async",
                    );
                    self.add(i, |d| d.help("declare it with `async fn`"));
                }
                // JavaScript can do anything; `io` says it talks to the
                // world. It isn't tracked further yet.
                "io" if decl.extern_js || decl.extern_rt => {}
                "alloc" => match args {
                    None | Some([]) => {
                        let i = self.error(site, "E0202", "`alloc` needs a heap".into(), "no heap");
                        self.add(i, |d| d.help("name the heap: `alloc(main)`"));
                    }
                    Some(args) => {
                        for a in args {
                            let at = Site { file, span: a.span };
                            let name = match &strip(a).kind {
                                ExprKind::Name(id) => Some(id.name.clone()),
                                _ => None,
                            };
                            let known = name
                                .as_ref()
                                .is_some_and(|n| self.heaps.contains(n) || self.pools.contains(n));
                            if !known {
                                let text = self.text(at);
                                let i = self.error(
                                    at,
                                    "E0111",
                                    format!("there is no heap or pool `{text}`"),
                                    "not a heap or pool",
                                );
                                let heaps = self.heaps.clone();
                                self.add(i, |d| {
                                    if heaps.is_empty() {
                                        d.note("`alloc(h)` names a `heap` declared in a system with `@profile(native)`")
                                    } else {
                                        d.note(format!(
                                            "the heaps are {}",
                                            heaps.iter().map(|h| format!("`{h}`")).collect::<Vec<_>>().join(", ")
                                        ))
                                    }
                                });
                            }
                        }
                    }
                },
                other @ ("io" | "net") => {
                    self.error(
                        site,
                        "E0190",
                        format!("the `{other}` effect is not supported yet"),
                        "not available yet",
                    );
                }
                other => {
                    let i = self.error(
                        site,
                        "E0111",
                        format!("there is no effect `{other}`"),
                        "unknown effect",
                    );
                    self.add(i, |d| {
                        d.help("the effects are `hw`, `block`, `block(t)`, `alloc(h)` and `raise(F)`")
                    });
                }
            }
        }
    }

    /// `E0401`: a public function, or one with a `uses` clause, must
    /// declare what its body does.
    fn undeclared(&mut self, file: FileId, item: &Item, decl: &FnDecl, s: &Summary, default: bool) {
        if !item.is_pub && decl.effects.is_empty() && !default {
            return;
        }
        let declared = self.declared(file, decl);
        let mut missing = false;
        let mut bound_note = None;
        if s.hw.is_some() && !declared.hw {
            missing = true;
        }
        match (&s.block, declared.block) {
            (Blocking::None, _) | (_, Some(None)) => {}
            (Blocking::Bounded(_), None) | (Blocking::Unbounded(_), Some(Some(_)) | None) => missing = true,
            (Blocking::Bounded(t), Some(Some(d))) if *t > d => {
                missing = true;
                bound_note = Some(format!(
                    "the body can block for up to {}, but the signature declares `block({})`",
                    ns_text(*t),
                    ns_text(d)
                ));
            }
            (Blocking::Bounded(_), Some(Some(_))) => {}
        }
        let mut faults: Vec<DefId> = Vec::new();
        for r in &s.raises {
            if !faults.contains(&r.fault) {
                faults.push(r.fault);
            }
        }
        if faults.iter().any(|f| !declared.raises.contains(f)) {
            missing = true;
        }
        if s.allocs.iter().any(|(h, _)| !declared.allocs.contains(h)) {
            missing = true;
        }
        if !missing {
            return;
        }
        // The full clause the body needs, in a fixed order.
        let mut clause = Vec::new();
        if s.hw.is_some() || declared.hw {
            clause.push("hw".to_string());
        }
        match (&s.block, declared.block) {
            (Blocking::Unbounded(_), _) | (_, Some(None)) => clause.push("block".into()),
            (Blocking::Bounded(t), d) => {
                clause.push(format!("block({})", ns_text((*t).max(d.flatten().unwrap_or(0)))))
            }
            (Blocking::None, Some(Some(d))) => clause.push(format!("block({})", ns_text(d))),
            (Blocking::None, None) => {}
        }
        for h in declared.allocs.iter().chain(s.allocs.iter().map(|(h, _)| h)) {
            let a = format!("alloc({h})");
            if !clause.contains(&a) {
                clause.push(a);
            }
        }
        for f in declared.raises.iter().chain(&faults) {
            let r = format!("raise({})", self.res.def(*f).name);
            if !clause.contains(&r) {
                clause.push(r);
            }
        }
        let clause = format!("uses {}", clause.join(", "));
        let name = &decl.name.name;
        let site = Site {
            file,
            span: decl.name.span,
        };
        let public = if default {
            "default method"
        } else if item.is_pub {
            "public function"
        } else {
            "function"
        };
        let i = self.error(
            site,
            "E0401",
            format!("{public} `{name}` performs effects not declared in its signature"),
            &format!("inferred: `{clause}`"),
        );
        if let Some(n) = bound_note {
            self.add(i, |d| d.note(n));
        }
        if default {
            self.add(i, |d| {
                d.note("a call through a bound has the effects the trait declares, so a default body keeps to them")
            });
        }
        if decl.effects.is_empty() {
            let end = decl.body.span.lo;
            let sig = self.text(Site {
                file,
                span: Span {
                    lo: item.span.lo,
                    hi: end,
                },
            });
            let sig = sig.trim_end();
            self.add(i, |d| {
                d.help(format!("add the effects to the signature: `{sig} {clause}`"))
            });
        } else {
            self.add(i, |d| d.help(format!("change the clause to `{clause}`")));
        }
    }

    // ---- tasks (E0402, E0504, E0901) ----------------------------------------------

    fn task(&mut self, file: FileId, task: &TaskDecl, profile: aether_types::attrs::Profile) {
        let s = Body { fx: self, file }.block(&task.body);
        let name = &task.name.name;
        if profile == aether_types::attrs::Profile::WasmBrowser {
            self.browser_task(name, &s);
            self.page_loop(task, &s, true);
            self.handlers(file, task, &s);
            return;
        }
        let deadline = self.deadline(file, task);
        let within = deadline.as_ref().map(|d| format!(" ({d})")).unwrap_or_default();
        // A native async task runs in the background on the event loop
        // (SPEC E.11): its loops must wait, as in a web page, and it has no
        // deadline.
        let is_async = matches!(task.release, Release::Async);
        if is_async {
            self.page_loop(task, &s, false);
        }

        if let Some(o) = s.endless.as_ref().filter(|_| !is_async) {
            let (site, label) = match o.via {
                None => (o.at, "this loop has no bound".to_string()),
                Some(call) => (call, format!("`{}` has a loop with no bound", o.path[0])),
            };
            let i = self.error(
                site,
                "E0504",
                format!("unbounded loop in real-time task `{name}`"),
                &label,
            );
            if o.via.is_some() {
                let path = o.path.join("` → `");
                let at = self.at(o.at);
                self.add(i, |d| {
                    d.note(format!(
                        "the loop is the {} at {at}, reached through `{path}`",
                        o.what
                    ))
                });
            }
            self.add(i, |d| {
                d.note(format!(
                    "real-time task bodies must finish before their deadline{within}"
                ))
            });
            let help = match (&task.release, o.via) {
                (_, Some(_)) => "give the loop a bound: `while cond bound N { ... }`",
                (Release::Every(_), None) => {
                    "a periodic task already repeats; move the body out of the loop,\nor write `while cond bound N { ... }`"
                }
                (Release::On { .. }, None) => {
                    "a sporadic task runs again for each message; move the body out of the loop,\nor write `while cond bound N { ... }`"
                }
                (Release::Async, None) => "give the loop a bound: `while cond bound N { ... }`",
            };
            self.add(i, |d| d.help(help));
        }

        if let Blocking::Unbounded(o) = &s.block
            && !(o.endless_loop && s.endless.is_some())
        {
            let (site, label) = match o.via {
                None => (o.at, format!("{} uses `block`", o.what)),
                Some(call) => (call, format!("`{}` may block without a bound", o.path[0])),
            };
            let kind = if is_async { "async" } else { "real-time" };
            let i = self.error(
                site,
                "E0402",
                format!("{kind} task `{name}` calls a function that may block"),
                &label,
            );
            match o.via {
                None => {
                    if let Some(n) = &o.note {
                        let n = n.clone();
                        self.add(i, |d| d.note(n));
                    }
                }
                Some(_) => {
                    let path = o.path.join("` → `");
                    let at = self.at(o.at);
                    let note = match (o.declared, o.path.len()) {
                        (true, 1) => format!("{} ({at})", o.what),
                        (true, _) => format!("{} ({at}), reached through `{path}`", o.what),
                        (false, _) => format!("it blocks at {} ({at}), reached through `{path}`", o.what),
                    };
                    self.add(i, |d| d.note(note));
                }
            }
            if is_async {
                self.add(i, |d| {
                    d.note("async tasks take turns on one event loop: while one blocks, the others wait")
                });
            } else {
                self.add(i, |d| {
                    d.note(format!(
                        "blocking inside a real-time task can make it miss its deadline{within}"
                    ))
                });
            }
            if let (None, Some(h)) = (o.via, &o.help) {
                let h = h.clone();
                self.add(i, |d| d.help(h));
            }
        }

        if task.deadline.is_some() {
            self.heap_in_task(name, &s, &within);
        }

        self.handlers(file, task, &s);
    }

    /// `E0405`: a task that promises a deadline allocates from a heap,
    /// whose allocation time has no bound (SPEC E.8).
    fn heap_in_task(&mut self, name: &str, s: &Summary, within: &str) {
        let Some((heap, at)) = s.allocs.first().cloned() else {
            return;
        };
        let (site, label) = match &s.alloc_call {
            Some((c, f)) => (*c, format!("`{f}` uses alloc({heap})")),
            None => (at, format!("this uses alloc({heap})")),
        };
        let i = self.error(
            site,
            "E0405",
            format!("real-time task `{name}` allocates from `{heap}`, which has no time bound"),
            &label,
        );
        if s.alloc_call.is_some() {
            let where_ = self.at(at);
            self.add(i, |d| d.note(format!("the allocation is at {where_}")));
        }
        self.add(i, |d| {
            d.note(format!(
                "`{heap}` is a general-purpose `Heap`; allocation time is unbounded"
            ))
            .note(format!(
                "a slow allocation can make the task miss its deadline{within}"
            ))
        });
        self.add(i, |d| {
            d.help("allocate in a task without a written `deadline`, or use a fixed-size `Vec` or a `pool`")
        });
    }

    /// `E0403`: a task in profile `wasm-browser` uses hardware or blocks.
    /// The browser's main thread must never wait, and a web page has no
    /// hardware. The real-time rules (`E0402`, `E0504`) don't apply there.
    fn browser_task(&mut self, name: &str, s: &Summary) {
        let effects = [
            (s.hw, &s.hw_call, "hw", "uses hardware"),
            (s.block_at, &s.block_call, "block", "may wait"),
        ];
        for (at, call, effect, does) in effects {
            let Some(at) = at else { continue };
            let (site, label) = match call {
                Some((c, f)) => (*c, format!("`{f}` {does}")),
                None => (at, format!("this {does}")),
            };
            let i = self.error(
                site,
                "E0403",
                format!("effect `{effect}` is not allowed in profile `wasm-browser`"),
                &label,
            );
            if call.is_some() {
                let where_ = self.at(at);
                let what = if effect == "hw" {
                    "the hardware access"
                } else {
                    "the wait"
                };
                self.add(i, |d| d.note(format!("{what} is at {where_}")));
            }
            let note = match effect {
                "hw" => format!("task `{name}` runs in a web page, which has no hardware"),
                _ => format!(
                    "task `{name}` runs on the browser's main thread, which must never wait; waiting freezes the page"
                ),
            };
            self.add(i, |d| d.note(note));
            if effect == "block"
                && call.is_none()
                && let Blocking::Unbounded(o) = &s.block
            {
                let (n, h) = (o.note.clone(), o.help.clone());
                if let Some(n) = n {
                    self.add(i, |d| d.note(n));
                }
                if let Some(h) = h {
                    self.add(i, |d| d.help(h));
                }
            }
        }
    }

    /// `E0504` in a web page: a loop with no bound and no `.await` never
    /// gives the page back.
    /// `E0504` for a loop that never waits, in a task on an event loop: a
    /// web page's (`page`), or a native async task.
    fn page_loop(&mut self, task: &TaskDecl, s: &Summary, page: bool) {
        let Some(o) = &s.endless else { return };
        let (site, label) = match o.via {
            None => (o.at, "this loop has no bound and doesn't wait".to_string()),
            Some(call) => (call, format!("`{}` has a loop with no bound", o.path[0])),
        };
        let name = &task.name.name;
        let message = if page {
            format!("task `{name}` has a loop that never gives the page back")
        } else {
            format!("async task `{name}` has a loop that never gives way")
        };
        let i = self.error(site, "E0504", message, &label);
        let note = if page {
            "a web page runs its tasks one at a time on its event loop: while this loop runs, nothing else on the page can"
        } else {
            "async tasks take turns on one event loop: while this loop runs without waiting, the others can't"
        };
        self.add(i, |d| d.note(note));
        let help = if matches!(task.release, Release::Async) {
            "wait in the loop with `.await`, such as `sleep(100 ms).await`, or give it a bound: `while cond bound N { ... }`"
        } else {
            "a periodic task already repeats; move the body out of the loop,\nor make it an `async task` that waits in the loop with `.await`"
        };
        self.add(i, |d| d.help(help));
    }

    /// `E0901`: a task that can raise a fault needs `on fault`.
    fn handlers(&mut self, file: FileId, task: &TaskDecl, s: &Summary) {
        let name = &task.name.name;
        if task.on_fault.is_none() && !s.raises.is_empty() {
            let site = Site {
                file,
                span: task.name.span,
            };
            let first = &s.raises[0];
            let i = if s.raises.len() == 1 {
                let at = self.at(first.at);
                self.error(
                    site,
                    "E0901",
                    format!("fault `{}` raised by `{name}` has no handler", first.text),
                    &format!("may raise {} ({at})", first.text),
                )
            } else {
                let i = self.error(
                    site,
                    "E0901",
                    format!("faults raised by `{name}` have no handler"),
                    &format!("may raise {} faults", s.raises.len()),
                );
                for r in &s.raises {
                    let at = self.at(r.at);
                    let t = r.text.clone();
                    self.add(i, |d| d.note(format!("`{t}` is raised at {at}")));
                }
                i
            };
            self.add(i, |d| {
                d.note(format!(
                    "`{name}` has no `on fault` clause, and `supervise` is not available yet"
                ))
                .help("add `on fault restart` or `on fault ignore` to the task header")
            });
        }
    }
}

/// Walks one body, building its summary.
struct Body<'f, 'a> {
    fx: &'f mut Fx<'a>,
    file: FileId,
}

impl Body<'_, '_> {
    /// `E1507`: a `par` body that uses hardware, blocks or allocates
    /// (SPEC E.16). Its threads run at once, and peripherals, channels and
    /// heaps serve one thread at a time.
    /// `E1507` for `who`, a `par` body or a spawned thread, which runs
    /// beside other threads (`around` names what to do it outside of).
    fn par_effects(&mut self, s: &Summary, who: &str, around: &str) {
        let found = [
            (s.hw, &s.hw_call, "use hardware", "`hw`"),
            (s.block_at, &s.block_call, "block", "`block`"),
            (
                s.allocs.first().map(|a| a.1),
                &s.alloc_call,
                "allocate",
                "`alloc`",
            ),
        ];
        for (at, call, what, effect) in found {
            let Some(at) = at else { continue };
            let (site, label) = match call {
                Some((c, f)) => (*c, format!("calls `{f}`, which has {effect}")),
                None => (at, format!("{effect} here")),
            };
            let i = self
                .fx
                .error(site, "E1507", format!("{who} can't {what}"), &label);
            let help = format!("{what} before or after {around}, and pass the threads what they need");
            let threads = if around == "`par`" {
                "the threads of a `par`"
            } else {
                "spawned threads"
            };
            let note =
                format!("{threads} run at once; peripherals, channels and heaps serve one thread at a time");
            self.fx.add(i, |d| d.note(note).help(help));
            return;
        }
    }

    fn site(&self, span: Span) -> Site {
        Site {
            file: self.file,
            span,
        }
    }

    fn ty(&self, e: &Expr) -> Option<&Ty> {
        let e = strip(e);
        self.fx.types.exprs.get(&(self.file, e.span.lo, e.span.hi))
    }

    fn text(&self, span: Span) -> String {
        self.fx.text(self.site(span))
    }

    fn constant(&self, c: &Const) -> Option<i128> {
        match c {
            Const::Value(v) => Some(*v),
            Const::Expr { file, span, .. } => self
                .fx
                .types
                .consts
                .exprs
                .get(&(*file, span.lo, span.hi))
                .copied(),
            Const::Param { .. } | Const::Var(_) => None,
        }
    }

    /// An integer written as a literal or a constant's name.
    fn int(&self, e: &Expr) -> Option<i128> {
        match &strip(e).kind {
            ExprKind::Number(Number::Int(v)) => Some(*v as i128),
            ExprKind::Name(id) => match self.fx.res.get(self.file, id.span) {
                Some(Res::Def(d)) => match self.fx.types.consts.consts.get(&d) {
                    Some((Value::Int(v), _)) => Some(*v),
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        }
    }

    /// How many times a `for` loop can run, when that's known (SPEC 8.1).
    fn for_bound(&self, iter: &Expr) -> Option<i128> {
        let iter = strip(iter);
        if let ExprKind::Range {
            lo: Some(lo),
            hi: Some(hi),
            inclusive,
        } = &iter.kind
        {
            let n = self.int(hi)? - self.int(lo)? + i128::from(*inclusive);
            return Some(n.max(0));
        }
        if let ExprKind::MethodCall { receiver, name, .. } = &iter.kind
            && name.name == "drain"
            && let Some(Ty::Endpoint { channel, .. }) = self.ty(receiver)
            && let Ty::Channel { capacity, .. } = &**channel
        {
            return self.constant(capacity);
        }
        let mut t = self.ty(iter)?;
        while let Ty::Ref { inner, .. } = t {
            t = inner;
        }
        match t {
            Ty::Array(_, c) | Ty::Vec(_, c) | Ty::Ring(_, c) => self.constant(c),
            _ => None,
        }
    }

    /// A fault raised by `raise e` or `.or_raise(e)`.
    fn raise(&self, e: &Expr) -> Option<Raise> {
        let Some(Ty::Adt(fault, _)) = self.ty(e) else {
            return None;
        };
        let enum_name = &self.fx.res.def(*fault).name;
        let written = match &strip(e).kind {
            ExprKind::Call { callee, .. } => Some(self.text(callee.span)),
            // `SensorFault.Hot(t)` parses as a call on the enum.
            ExprKind::MethodCall { receiver, name, .. } => {
                Some(format!("{}.{}", self.text(receiver.span), name.name))
            }
            ExprKind::Field { .. } | ExprKind::Variant(_) => Some(self.text(strip(e).span)),
            _ => None,
        };
        let text = match written {
            Some(w) if w.starts_with('.') => format!("{enum_name}{w}"),
            Some(w) if w.contains('.') => w,
            _ => enum_name.clone(),
        };
        Some(Raise {
            fault: *fault,
            text,
            at: self.site(e.span),
        })
    }

    // ---- walking ------------------------------------------------------------------

    fn block(&mut self, b: &Block) -> Summary {
        let mut s = Summary::default();
        for st in &b.stmts {
            match &st.kind {
                StmtKind::Let { value, else_, .. } => {
                    s.then(self.expr(value));
                    if let Some(e) = else_ {
                        // The `else` runs instead of the rest.
                        let alt = self.block(e);
                        s.or(alt);
                    }
                }
                StmtKind::Assign { target, value, .. } => {
                    s.then(self.expr(value));
                    s.then(self.expr(target));
                }
                StmtKind::Expr(e) => s.then(self.expr(e)),
                StmtKind::Error => {}
            }
        }
        s
    }

    fn all<'e>(&mut self, es: impl IntoIterator<Item = &'e Expr>) -> Summary {
        let mut s = Summary::default();
        for e in es {
            s.then(self.expr(e));
        }
        s
    }

    /// A loop body's effects, repeated: `Some(n)` times, or without a
    /// known bound. `endless` is the loop's keyword site for `loop` and
    /// `while` without `bound`.
    fn repeat(
        &mut self,
        body: Summary,
        times: Option<i128>,
        at: Span,
        endless: Option<&'static str>,
    ) -> Summary {
        let mut s = body;
        s.block = match (s.block, times) {
            (Blocking::Bounded(t), Some(n)) => {
                Blocking::Bounded(t.saturating_mul(i64::try_from(n).unwrap_or(i64::MAX)))
            }
            (Blocking::Bounded(_), None) => Blocking::Unbounded(Box::new(Origin {
                what: format!("the `{}` loop, which has no known bound,", endless.unwrap_or("for")),
                at: self.site(keyword(at, endless.unwrap_or("for"))),
                note: Some("the loop has no known bound, so the time it blocks has no bound either".into()),
                help: Some(
                    "loop over a constant range, an array or a collection, or write `while cond bound N { ... }`".into(),
                ),
                via: None,
                path: Vec::new(),
                endless_loop: endless.is_some(),
                declared: false,
            })),
            (b, _) => b,
        };
        if let Some(word) = endless
            && !s.awaits
        {
            // The outermost loop is the one to fix.
            s.endless = Some(Box::new(Origin {
                what: format!("`{word}`"),
                at: self.site(keyword(at, word)),
                note: None,
                help: None,
                via: None,
                path: Vec::new(),
                endless_loop: true,
                declared: false,
            }));
        }
        s
    }

    fn expr(&mut self, e: &Expr) -> Summary {
        let e = strip(e);
        match &e.kind {
            ExprKind::Number(_)
            | ExprKind::Quantity(..)
            | ExprKind::Str(_)
            | ExprKind::Bytes(_)
            | ExprKind::Char(_)
            | ExprKind::Bool(_)
            | ExprKind::SelfValue
            | ExprKind::Variant(_)
            | ExprKind::Continue
            | ExprKind::Error
            | ExprKind::Paren(_) => Summary::default(),
            // A function named as a value (SPEC F.9): what it does counts
            // here, as for a closure.
            ExprKind::Name(id) => match self.fx.res.get(self.file, id.span) {
                Some(Res::Def(d)) if self.fx.res.def(d).kind == DefKind::Fn => {
                    let site = self.site(e.span);
                    let s = self.fx.callee(d, site);
                    any_times(s, site, "a function used as a value")
                }
                _ => Summary::default(),
            },
            ExprKind::Field { base, .. } => self.expr(base),
            ExprKind::Call { callee, args } => {
                let mut s = match &strip(callee).kind {
                    ExprKind::Name(_) => Summary::default(),
                    _ => self.expr(callee),
                };
                s.then(self.all(args.iter().map(|a| &a.value)));
                if let ExprKind::Name(id) = &strip(callee).kind
                    && let Some(Res::Def(d)) = self.fx.res.get(self.file, id.span)
                {
                    let site = self.site(e.span);
                    s.then(self.fx.callee(d, site));
                }
                s
            }
            ExprKind::Await(x) => {
                let mut s = self.expr(x);
                s.awaits = true;
                s
            }
            // A spawned thread (SPEC F.11) runs beside the others, like a
            // `par` body.
            ExprKind::MethodCall { receiver, name, args }
                if name.name == "spawn" && matches!(self.ty(receiver), Some(Ty::Scope)) =>
            {
                let mut s = Summary::default();
                for a in args {
                    if let ExprKind::Closure(c) = &strip(&a.value).kind {
                        let b = self.expr(&c.body);
                        self.par_effects(&b, "a spawned thread", "`thread.scope`");
                        s.then(any_times(b, self.site(a.value.span), "a spawned thread"));
                    }
                }
                s
            }
            ExprKind::MethodCall { receiver, name, args } => {
                let mut s = self.expr(receiver);
                s.then(self.all(args.iter().map(|a| &a.value)));
                s.then(self.method(e, receiver, &name.name, args));
                s
            }
            ExprKind::Index { base, index } => {
                let mut s = self.expr(base);
                s.then(self.expr(index));
                s
            }
            ExprKind::Range { lo, hi, .. } => self.all(lo.iter().chain(hi).map(|x| &**x)),
            ExprKind::Unary { expr, .. }
            | ExprKind::Borrow { expr, .. }
            | ExprKind::Cast { expr, .. }
            | ExprKind::Try(expr) => self.expr(expr),
            ExprKind::Binary { lhs, rhs, .. } => {
                let mut s = self.expr(lhs);
                s.then(self.expr(rhs));
                s
            }
            ExprKind::Struct { fields, .. } => self.all(fields.iter().filter_map(|f| f.value.as_ref())),
            ExprKind::Array(xs) | ExprKind::Tuple(xs) => self.all(xs),
            ExprKind::ArrayRepeat { value, .. } => self.expr(value),
            ExprKind::Block(b) => self.block(b),
            ExprKind::Par(b) => {
                let s = self.block(b);
                self.par_effects(&s, "a `par` body", "`par`");
                s
            }
            // A closure can't outlive the call that writes it, so what its
            // body does counts here (SPEC F.9).
            ExprKind::Closure(c) => {
                let s = self.expr(&c.body);
                any_times(s, self.site(e.span), "a closure")
            }
            ExprKind::If { cond, then, else_ } => {
                let mut s = self.cond(cond);
                let mut branch = self.block(then);
                branch.or(match else_ {
                    Some(x) => self.expr(x),
                    None => Summary::default(),
                });
                s.then(branch);
                s
            }
            ExprKind::Match { scrutinee, arms } => {
                let mut s = self.expr(scrutinee);
                let mut branches: Option<Summary> = None;
                for arm in arms {
                    let mut a = match &arm.guard {
                        Some(g) => self.expr(g),
                        None => Summary::default(),
                    };
                    a.then(self.expr(&arm.body));
                    match &mut branches {
                        Some(b) => b.or(a),
                        None => branches = Some(a),
                    }
                }
                s.then(branches.unwrap_or_default());
                s
            }
            ExprKind::For { iter, body, par, .. } => {
                let mut s = self.expr(iter);
                let n = self.for_bound(iter);
                let b = self.block(body);
                if *par {
                    self.par_effects(&b, "a `par` body", "`par`");
                }
                s.then(self.repeat(b, n, e.span, None));
                s
            }
            ExprKind::While { cond, bound, body } => {
                let mut b = self.cond(cond);
                b.then(self.block(body));
                let n = bound.as_ref().and_then(|x| {
                    self.fx
                        .types
                        .consts
                        .exprs
                        .get(&(self.file, x.span.lo, x.span.hi))
                        .copied()
                });
                let endless = bound.is_none().then_some("while");
                self.repeat(b, n, e.span, endless)
            }
            ExprKind::Loop(body) => {
                let b = self.block(body);
                self.repeat(b, None, e.span, Some("loop"))
            }
            ExprKind::Break(v) | ExprKind::Return(v) => match v {
                Some(v) => self.expr(v),
                None => Summary::default(),
            },
            ExprKind::Raise(x) => {
                let mut s = self.expr(x);
                if let Some(r) = self.raise(x) {
                    s.raises.push(r);
                }
                s
            }
        }
    }

    fn cond(&mut self, c: &Cond) -> Summary {
        match c {
            Cond::Expr(e) | Cond::Let { value: e, .. } => self.expr(e),
        }
    }

    /// The effects of the method itself, beyond its receiver and arguments.
    fn method(&mut self, call: &Expr, receiver: &Expr, name: &str, args: &[Arg]) -> Summary {
        let site = self.site(call.span);
        if let Some(&d) = self.fx.types.calls.get(&(self.file, call.span.lo, call.span.hi)) {
            return self.fx.callee(d, site);
        }
        let mut s = Summary::default();
        let mut t = self.ty(receiver);
        while let Some(Ty::Ref { inner, .. } | Ty::Owned(inner) | Ty::Box(inner, _) | Ty::Slot(inner, _)) = t
        {
            t = Some(inner);
        }
        // `Box.new(x)` allocates from the box's heap (SPEC F.13).
        if name == "new"
            && let Some(Ty::Box(_, h)) = self.ty(call).map(|t| match t {
                Ty::Result(ok, _) => (**ok).clone(),
                t => t.clone(),
            })
        {
            s.allocs.push((h, site));
            return s;
        }
        match t {
            // Growing a list allocates from its heap (SPEC E.4).
            Some(Ty::List(_, h)) if name == "push" => s.allocs.push((h.clone(), site)),
            Some(Ty::Map(_, _, h)) if name == "insert" => s.allocs.push((h.clone(), site)),
            Some(Ty::Text(h)) if matches!(name, "write" | "push_str" | "push") => {
                s.allocs.push((h.clone(), site))
            }
            Some(Ty::Builtin(d)) => {
                let ty = self.fx.res.def(*d).name.as_str();
                match (ty, name) {
                    ("Adc", "read") => {
                        s.hw = Some(site);
                        s.block = Blocking::Bounded(50_000);
                        s.block_at = Some(site);
                    }
                    ("Uart", "read" | "write")
                    | ("Pin", "into_output")
                    | ("OutputPin", "set_high" | "set_low" | "toggle") => s.hw = Some(site),
                    _ => {}
                }
            }
            Some(Ty::Endpoint { rx: false, channel }) if name == "send" => {
                if let Ty::Channel {
                    overflow: Overflow::Block,
                    ..
                } = &**channel
                {
                    let ch = match &strip(receiver).kind {
                        ExprKind::Field { base, .. } => self.text(base.span),
                        _ => self.text(receiver.span),
                    };
                    s.block_at = Some(site);
                    s.block = Blocking::Unbounded(Box::new(Origin {
                        what: format!("`send` on channel `{ch}`"),
                        at: site,
                        note: Some(format!(
                            "`{ch}` is declared with `overflow = block`, so `send` waits while it is full"
                        )),
                        help: Some(format!(
                            "use `{ch}.tx.try_send(...)`, which returns immediately,\nor declare the channel with `overflow = reject` or `overflow = drop_oldest`"
                        )),
                        via: None,
                        path: Vec::new(),
                        endless_loop: false,
                        declared: false,
                    }));
                }
            }
            Some(Ty::Result(..) | Ty::Option(_)) if name == "or_raise" => {
                if let [a] = args
                    && let Some(r) = self.raise(&a.value)
                {
                    s.raises.push(r);
                }
            }
            _ => {}
        }
        // A pool's `take` has `alloc(p)`; the memory analysis (SPEC 10.1)
        // counts pools, so it isn't tracked here.
        s
    }
}
