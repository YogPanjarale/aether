//! Type checking function bodies (SPEC.md 5 and 6).
//!
//! Checking is bidirectional: the type a context expects flows into an
//! expression, which is how number literals get their types. A literal with
//! no context gets an inference variable, which the first use decides; one
//! that nothing decides becomes `Int` or `Float` (SPEC 5.1).
//!
//! Some expressions are typed in later sittings: method calls, enum
//! variants, `match`, `if let`, `?` and task bodies. Until then they get
//! the error type, which is compatible with everything, so they cause no
//! diagnostics of their own.

use std::collections::HashMap;

use aether_diag::Diagnostic;
use aether_resolve::builtins::PreludeKind;
use aether_resolve::{DefId, DefKind, FileId, LocalId, LocalKind, ModuleId, Program, Res, Resolution};
use aether_syntax::ast::*;
use aether_syntax::{Number, Span, units};

use crate::attrs::{Trait, supports_in};
use crate::consts::{Value, int_range};
use crate::lower::{Bound, FnSig, ItemSig, Types};
use crate::ops::{self, Side, base_symbol};
use crate::ty::{Const, FloatTy, IntTy, Ty, VarKind};

mod asyncs;
mod iter;
mod js;
mod method;
pub use method::{Builtins, SERVICE_FUNCTIONS, type_functions};
mod pat;
mod system;
mod threads;

type Key = (FileId, u32, u32);

fn key(file: FileId, span: Span) -> Key {
    (file, span.lo, span.hi)
}

/// Looks through parentheses.
fn strip(e: &Expr) -> &Expr {
    match &e.kind {
        ExprKind::Paren(x) => strip(x),
        _ => e,
    }
}

/// Is `e` built only from number literals? It then takes its type from the
/// other operand.
fn literal_like(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Number(_) => true,
        ExprKind::Paren(x) | ExprKind::Unary { expr: x, .. } => literal_like(x),
        ExprKind::Binary { lhs, rhs, .. } => literal_like(lhs) && literal_like(rhs),
        _ => false,
    }
}

/// The expression that gives a block its value, if any.
fn tail(b: &Block) -> Option<&Expr> {
    match b.stmts.last().map(|s| &s.kind) {
        Some(StmtKind::Expr(e)) => Some(e),
        _ => None,
    }
}

fn list(items: &[String]) -> String {
    let quoted: Vec<String> = items.iter().map(|i| format!("`{i}`")).collect();
    match quoted.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => quoted.join(""),
    }
}

/// Checks every function and method body. Fills in [`Types::exprs`] and
/// the types of local bindings in [`Types::locals`].
pub fn check(program: &Program, res: &Resolution, types: &mut Types) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let mut exprs = HashMap::new();
    let mut locals = HashMap::new();
    let mut consumes = std::collections::HashSet::new();
    let mut mutates = std::collections::HashSet::new();
    let mut calls = HashMap::new();
    let mut instances = HashMap::new();
    let mut slots = Vec::new();
    for i in 0..res.defs.len() {
        let id = DefId(i as u32);
        let def = res.def(id);
        let owner = match def.kind {
            DefKind::Fn => None,
            DefKind::Method { owner } => Some(owner),
            // A default body (SPEC F.5).
            DefKind::TraitMethod { trait_ } => Some(trait_),
            _ => continue,
        };
        let Some(path) = def.item else { continue };
        let item = &program.file(path.file).ast.items[path.index];
        let item = match (&item.kind, path.member) {
            (ItemKind::Extend { items, .. } | ItemKind::Trait { items, .. }, Some(m)) => &items[m],
            _ => item,
        };
        let ItemKind::Fn(decl) = &item.kind else { continue };
        // Implemented in JavaScript or the runtime, or a trait's method
        // without a default: there is no body to check.
        if decl.extern_js || decl.extern_rt || !decl.has_body {
            continue;
        }
        let Some(ItemSig::Fn(sig)) = types.items.get(&id) else {
            continue;
        };
        let mut cx = Cx::new(
            program,
            res,
            types,
            path.file,
            def.module,
            sig.ret.clone(),
            &decl.name.name,
        );
        // JavaScript can't choose a type argument, so there would be no
        // instance to export.
        if let Some(g) = decl.generics.first()
            && item.attrs.iter().any(|a| a.name.name == "export")
        {
            let i = cx.error(
                g.name.span,
                "E0201",
                "a function exported to JavaScript can't be generic".into(),
                "a type parameter",
            );
            cx.add(i, |d| {
                d.help("export a function for each type that calls the generic one: `fn pick_int(a: Int32, b: Int32) -> Int32 { pick(true, a, b) }`")
            });
        }
        cx.function(decl, sig, owner);
        diags.extend(cx.diags);
        exprs.extend(cx.exprs);
        locals.extend(cx.locals);
        consumes.extend(cx.consumes);
        mutates.extend(cx.mutates);
        calls.extend(cx.calls);
        instances.extend(cx.instances);
        slots.extend(cx.slots);
    }
    for (f, file) in program.files.iter().enumerate() {
        for item in &file.ast.items {
            if let ItemKind::System { members, .. } = &item.kind {
                let found = system::system(program, res, types, FileId(f as u32), file.module, members);
                diags.extend(found.diags);
                exprs.extend(found.exprs);
                locals.extend(found.locals);
                consumes.extend(found.consumes);
                mutates.extend(found.mutates);
                calls.extend(found.calls);
                instances.extend(found.instances);
                slots.extend(found.slots);
            }
        }
    }
    types.exprs = exprs;
    types.consumes = consumes;
    types.mutates = mutates;
    types.calls = calls;
    types.instances = instances;
    types.slots = slots;
    types.locals.extend(locals);
    diags.extend(asyncs::cycles(program, res, types));
    diags.extend(js::check(program, res, types));
    diags
}

/// An inference variable: a union-find node.
struct Var {
    parent: u32,
    kind: VarKind,
    bound: Option<Ty>,
    /// Where an open variable (`VarKind::Any`) came from, to report it if
    /// nothing decides it.
    span: Option<Span>,
    /// For a type parameter's variable at a call: the parameter's name
    /// and the function's, for that report.
    param: Option<(&'static str, String, String, String)>,
    /// For a closure parameter without a type: its name.
    closure_param: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LoopKind {
    Loop,
    While,
    For,
    /// A `par for` body or a `par { }` block (SPEC E.16): `break` and
    /// `continue` can't leave it.
    Par,
}

struct LoopCx {
    kind: LoopKind,
    /// The type of `break value`, once one is seen.
    value: Option<Ty>,
    breaks: bool,
}

struct Cx<'a> {
    program: &'a Program,
    res: &'a Resolution,
    types: &'a Types,
    file: FileId,
    module: ModuleId,
    diags: Vec<Diagnostic>,
    exprs: HashMap<Key, Ty>,
    locals: HashMap<LocalId, Ty>,
    vars: Vec<Var>,
    /// Integer literals typed by a variable, checked against its final type.
    literals: Vec<(u32, Span, i128)>,
    ret: Ty,
    fn_name: String,
    self_ty: Option<Ty>,
    loops: Vec<LoopCx>,
    /// How many `par` bodies the expression being checked is in: `return`
    /// and `?` can't leave one (`E1506`).
    par_depth: u32,
    /// Set just before checking a method's receiver or a `for` loop's
    /// iterator: the one place an iterator can be (SPEC F.10).
    iter_here: bool,
    /// The closures of the `thread.scope` calls being checked, innermost
    /// last (SPEC F.11).
    thread_scopes: Vec<Span>,
    /// The divisor's text while checking `(a + b)` in `(a + b) / d`.
    halving: Option<String>,
    /// The type of `board` in a system's `board =` item and `owns` clauses.
    board: Option<Ty>,
    /// Set while checking `board = SimSat.take()`, the only place for
    /// `take()` (SPEC 7.1).
    take_allowed: bool,
    /// In a task body: the channel whose `rx` releases the task, if any.
    released_by: Option<LocalId>,
    in_task: bool,
    /// In an async function or task: `.await` is allowed.
    in_async: bool,
    /// The operand of the `.await` being checked: the call that may be
    /// awaited. Taken by the call it names.
    awaited: Option<Span>,
    /// Channel endpoints used in a task body, for `E0601`: the channel,
    /// whether it's `rx`, and where.
    endpoints: Vec<(LocalId, bool, Span)>,
    /// Method calls that take their receiver by value.
    consumes: Vec<Key>,
    /// Method calls that take their receiver as `&var self`.
    mutates: Vec<Key>,
    /// User functions that method-style calls resolved to.
    calls: Vec<(Key, DefId)>,
    /// Each `Slot.new(x)`: the call and `x`, whose size the memory
    /// analysis checks against the slot's (SPEC F.15).
    slots: Vec<(Key, Key)>,
    /// Calls of generic functions and their type arguments, resolved by
    /// [`Cx::finish`].
    instances: Vec<(Key, Vec<Ty>)>,
    /// The traits each type parameter of the function being checked is
    /// bounded by.
    bounds: Vec<Vec<Bound>>,
    /// Calls whose type arguments must implement their parameters'
    /// bounds, checked once they're inferred.
    bound_checks: Vec<BoundCheck>,
    /// The associated types of the function being checked (`T.Output`),
    /// and the index of the first of them among its type parameters.
    assoc: Vec<aether_resolve::AssocParam>,
    assoc_start: usize,
    /// Calls' associated types waiting for their type argument: `S.Output`
    /// is `out` once `base`, `S`, is known (SPEC F.8).
    projections: Vec<Projection>,
}

/// An associated type of a call's type argument, decided once the
/// argument is.
struct Projection {
    base: Ty,
    trait_: DefId,
    name: String,
    /// Instead of an associated type, the trait's `k`th argument: `T` in
    /// a bound `C: Convert<T>`, decided by `C`'s `impl` (SPEC F.14).
    arg: Option<usize>,
    out: Ty,
}

/// A call of a function with bounds: its span and name, its type
/// arguments' variables, and its parameters' names and bounds.
struct BoundCheck {
    span: Span,
    name: String,
    args: Vec<Ty>,
    params: Vec<String>,
    bounds: Vec<Vec<Bound>>,
}

impl<'a> Cx<'a> {
    #[allow(clippy::too_many_arguments)]
    fn new(
        program: &'a Program,
        res: &'a Resolution,
        types: &'a Types,
        file: FileId,
        module: ModuleId,
        ret: Ty,
        fn_name: &str,
    ) -> Cx<'a> {
        Cx {
            program,
            res,
            types,
            file,
            module,
            diags: Vec::new(),
            exprs: HashMap::new(),
            locals: HashMap::new(),
            vars: Vec::new(),
            literals: Vec::new(),
            ret,
            fn_name: fn_name.to_string(),
            self_ty: None,
            loops: Vec::new(),
            par_depth: 0,
            iter_here: false,
            thread_scopes: Vec::new(),
            halving: None,
            board: None,
            take_allowed: false,
            released_by: None,
            in_task: false,
            in_async: false,
            awaited: None,
            endpoints: Vec::new(),
            consumes: Vec::new(),
            mutates: Vec::new(),
            calls: Vec::new(),
            slots: Vec::new(),
            instances: Vec::new(),
            bounds: Vec::new(),
            bound_checks: Vec::new(),
            assoc: Vec::new(),
            assoc_start: 0,
            projections: Vec::new(),
        }
    }
}

impl Cx<'_> {
    // ---- diagnostics ---------------------------------------------------------

    fn error(&mut self, span: Span, code: &'static str, message: String, label: &str) -> usize {
        let diag = Diagnostic::error(message).with_code(code);
        self.diags
            .push(self.program.file(self.file).source.primary(diag, span, label));
        self.diags.len() - 1
    }

    fn add(&mut self, index: usize, f: impl FnOnce(Diagnostic) -> Diagnostic) {
        let d = std::mem::replace(&mut self.diags[index], Diagnostic::error(""));
        self.diags[index] = f(d);
    }

    fn secondary(&mut self, index: usize, span: Span, text: String) {
        let d = std::mem::replace(&mut self.diags[index], Diagnostic::error(""));
        self.diags[index] = self.program.file(self.file).source.secondary(d, span, text);
    }

    fn text(&self, span: Span) -> String {
        self.program.file(self.file).source.slice(span).to_string()
    }

    fn show(&self, t: &Ty) -> String {
        self.resolve(t).display(self.res)
    }

    // ---- inference variables ---------------------------------------------------

    fn new_var(&mut self, kind: VarKind) -> Ty {
        let id = self.vars.len() as u32;
        self.vars.push(Var {
            parent: id,
            kind,
            bound: None,
            span: None,
            param: None,
            closure_param: None,
        });
        Ty::Var(id, kind)
    }

    /// An open variable for part of a type the context may decide later,
    /// such as the `T` of `None`.
    fn new_any(&mut self, span: Span) -> Ty {
        let t = self.new_var(VarKind::Any);
        if let Ty::Var(v, _) = t {
            self.vars[v as usize].span = Some(span);
        }
        t
    }

    /// A generic struct or enum named without its type arguments, where the
    /// same type with them is expected: the expected type, so its values are
    /// checked against those (`let c: Shape<Bool> = Shape.Circle(3)` is an
    /// error at `3`).
    pub(super) fn adopt(&self, t: Ty, expected: Option<&Ty>) -> Ty {
        match (&t, expected.map(|e| self.shallow(e))) {
            (Ty::Adt(d, args), Some(e @ Ty::Adt(f, _))) if args.is_empty() && *d == f => e,
            _ => t,
        }
    }

    /// A generic struct or enum named without its type arguments, as in
    /// `Pair { ... }` or `Tree.Leaf(x)`: with an open variable for each,
    /// which the values and the context decide.
    pub(super) fn fresh_args(&mut self, t: Ty, span: Span) -> Ty {
        match t {
            Ty::Adt(id, args) if args.is_empty() => {
                let params = crate::lower::generic_params(self.program, self.res, id);
                let owner = self.res.def(id).name.clone();
                let shown: Vec<&str> = params
                    .iter()
                    .map(|g| if g.is_const() { "4" } else { "Int32" })
                    .collect();
                let example = format!("{owner}<{}>", shown.join(", "));
                let vars = params
                    .into_iter()
                    .map(|g| {
                        let t = self.new_any(span);
                        if let Ty::Var(v, _) = t {
                            let p = g.name.name;
                            let (what, help) = if g.ty.is_some() {
                                (
                                    "constant parameter",
                                    format!("write the type wanted on the binding, as in `let x: {example} = ...`"),
                                )
                            } else {
                                (
                                    "type parameter",
                                    format!(
                                        "write the type wanted on the binding, as in `let x: {example} = ...`, or give `{owner}` a value of type `{p}`"
                                    ),
                                )
                            };
                            self.vars[v as usize].param = Some((what, p, owner.clone(), help));
                        }
                        t
                    })
                    .collect();
                Ty::Adt(id, vars)
            }
            t => t,
        }
    }

    fn root(&self, mut v: u32) -> u32 {
        while self.vars[v as usize].parent != v {
            v = self.vars[v as usize].parent;
        }
        v
    }

    /// Follows a variable to its type, or to its root if it's unbound.
    fn shallow(&self, t: &Ty) -> Ty {
        match t {
            Ty::Var(v, _) => {
                let r = self.root(*v);
                let var = &self.vars[r as usize];
                match &var.bound {
                    Some(t) => self.shallow(t),
                    None => Ty::Var(r, var.kind),
                }
            }
            t => t.clone(),
        }
    }

    /// Replaces every bound variable inside a type.
    fn resolve(&self, t: &Ty) -> Ty {
        let r = |t: &Ty| Box::new(self.resolve(t));
        match self.shallow(t) {
            Ty::Tuple(ts) => Ty::Tuple(ts.iter().map(|t| self.resolve(t)).collect()),
            Ty::Adt(d, ts) => Ty::Adt(d, ts.iter().map(|t| self.resolve(t)).collect()),
            Ty::Array(e, n) => Ty::Array(r(&e), self.resolve_const(&n)),
            Ty::Value(c) => Ty::Value(self.resolve_const(&c)),
            Ty::Slice(e) => Ty::Slice(r(&e)),
            Ty::Ref { mutable, inner } => Ty::Ref {
                mutable,
                inner: r(&inner),
            },
            Ty::Option(e) => Ty::Option(r(&e)),
            Ty::Iter(e) => Ty::Iter(r(&e)),
            Ty::Result(a, b) => Ty::Result(r(&a), r(&b)),
            Ty::Full(e) => Ty::Full(r(&e)),
            Ty::OutOfMemory(e) => Ty::OutOfMemory(r(&e)),
            Ty::List(e, h) => Ty::List(r(&e), h),
            Ty::Map(k, v, h) => Ty::Map(r(&k), r(&v), h),
            Ty::Owned(e) => Ty::Owned(r(&e)),
            Ty::Box(e, h) => Ty::Box(r(&e), h),
            Ty::Slot(e, n) => Ty::Slot(r(&e), self.resolve_const(&n)),
            Ty::Vec(e, n) => Ty::Vec(r(&e), self.resolve_const(&n)),
            Ty::Ring(e, n) => Ty::Ring(r(&e), self.resolve_const(&n)),
            Ty::Pool(e, n) => Ty::Pool(r(&e), self.resolve_const(&n)),
            Ty::Fn { params, ret } => Ty::Fn {
                params: params.iter().map(|t| self.resolve(t)).collect(),
                ret: r(&ret),
            },
            t => t,
        }
    }

    /// Binds a variable to a type it can become.
    fn bind(&mut self, v: u32, t: &Ty) -> bool {
        let r = self.root(v);
        let kind = self.vars[r as usize].kind;
        let t = match (kind, t) {
            (_, Ty::Error) => return true,
            (VarKind::Any, t) => t.clone(),
            (VarKind::Int, Ty::Int(_)) | (_, Ty::Float(_)) => t.clone(),
            (VarKind::Int, Ty::Range { base, .. }) => Ty::Int(*base),
            _ => return false,
        };
        self.vars[r as usize].bound = Some(t);
        true
    }

    fn unify(&mut self, a: &Ty, b: &Ty) -> bool {
        let (a, b) = (self.shallow(a), self.shallow(b));
        match (&a, &b) {
            (Ty::Error | Ty::Never, _) | (_, Ty::Error | Ty::Never) => true,
            (Ty::Var(x, kx), Ty::Var(y, ky)) => {
                if x != y {
                    let rank = |k: &VarKind| match k {
                        VarKind::Any => 0,
                        VarKind::Int => 1,
                        VarKind::Float => 2,
                    };
                    let kind = if rank(kx) >= rank(ky) { *kx } else { *ky };
                    let span = self.vars[*y as usize].span.or(self.vars[*x as usize].span);
                    self.vars[*x as usize].parent = *y;
                    self.vars[*y as usize].kind = kind;
                    self.vars[*y as usize].span = span;
                    if self.vars[*y as usize].closure_param.is_none() {
                        let p = self.vars[*x as usize].closure_param.take();
                        self.vars[*y as usize].closure_param = p;
                    }
                }
                true
            }
            (Ty::Var(v, _), t) | (t, Ty::Var(v, _)) => self.bind(*v, t),
            (Ty::Tuple(xs), Ty::Tuple(ys)) => {
                xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| self.unify(x, y))
            }
            (Ty::Adt(d, xs), Ty::Adt(e, ys)) => {
                d == e && xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| self.unify(x, y))
            }
            (Ty::Array(x, n), Ty::Array(y, m))
            | (Ty::Vec(x, n), Ty::Vec(y, m))
            | (Ty::Ring(x, n), Ty::Ring(y, m))
            | (Ty::Slot(x, n), Ty::Slot(y, m))
            | (Ty::Pool(x, n), Ty::Pool(y, m)) => self.unify_const(n, m) && self.unify(x, y),
            (Ty::Value(n), Ty::Value(m)) => self.unify_const(n, m),
            (Ty::List(x, h), Ty::List(y, g)) => h == g && self.unify(x, y),
            (Ty::Text(h), Ty::Text(g)) => h == g,
            (Ty::Map(k, v, h), Ty::Map(l, w, g)) => h == g && self.unify(k, l) && self.unify(v, w),
            (Ty::Slice(x), Ty::Slice(y))
            | (Ty::Option(x), Ty::Option(y))
            | (Ty::Full(x), Ty::Full(y))
            | (Ty::OutOfMemory(x), Ty::OutOfMemory(y))
            | (Ty::Iter(x), Ty::Iter(y))
            | (Ty::Owned(x), Ty::Owned(y)) => self.unify(x, y),
            (Ty::Box(x, h), Ty::Box(y, g)) => h == g && self.unify(x, y),
            (
                Ty::Ref {
                    mutable: m1,
                    inner: x,
                },
                Ty::Ref {
                    mutable: m2,
                    inner: y,
                },
            ) => m1 == m2 && self.unify(x, y),
            (Ty::Result(a1, b1), Ty::Result(a2, b2)) => self.unify(a1, a2) && self.unify(b1, b2),
            (Ty::Fn { params: p1, ret: r1 }, Ty::Fn { params: p2, ret: r2 }) => {
                p1.len() == p2.len() && p1.iter().zip(p2).all(|(x, y)| self.unify(x, y)) && self.unify(r1, r2)
            }
            _ => a == b,
        }
    }

    /// Unifies two constants in types, where either can be a constant
    /// parameter's variable at a call (`[T; N]` against `[Int32; 3]`).
    fn unify_const(&mut self, a: &Const, b: &Const) -> bool {
        match (self.resolve_const(a), self.resolve_const(b)) {
            (Const::Var(x), Const::Var(y)) => {
                self.unify(&Ty::Var(x, VarKind::Any), &Ty::Var(y, VarKind::Any))
            }
            (Const::Var(x), c) | (c, Const::Var(x)) => self.bind(x, &Ty::Value(c)),
            (a, b) => a == b,
        }
    }

    /// A constant with a decided variable replaced by its value.
    fn resolve_const(&self, c: &Const) -> Const {
        match c {
            Const::Var(v) => match self.shallow(&Ty::Var(*v, VarKind::Any)) {
                Ty::Value(c) => self.resolve_const(&c),
                Ty::Var(r, _) => Const::Var(r),
                _ => c.clone(),
            },
            c => c.clone(),
        }
    }

    /// Gives every undecided variable its default, checks the literals that
    /// waited for one, and replaces the variables in every recorded type.
    fn finish(&mut self) {
        self.settle();
        for v in 0..self.vars.len() as u32 {
            let r = self.root(v);
            if self.vars[r as usize].bound.is_none() {
                let t = match self.vars[r as usize].kind {
                    VarKind::Int => Ty::Int(IntTy::I32),
                    VarKind::Float => Ty::Float(FloatTy::F32),
                    VarKind::Any => {
                        let param = self.vars[r as usize].param.take();
                        if let (Some(span), Some((what, t, f, help))) = (self.vars[r as usize].span, param) {
                            self.vars[r as usize].span = None;
                            let i = self.error(
                                span,
                                "E0201",
                                format!("the {what} `{t}` of `{f}` isn't known here"),
                                &format!("nothing decides `{t}`"),
                            );
                            self.add(i, |d| d.help(help));
                        } else if let (Some(span), Some(name)) = (
                            self.vars[r as usize].span,
                            self.vars[r as usize].closure_param.take(),
                        ) {
                            self.vars[r as usize].span = None;
                            let i = self.error(
                                span,
                                "E0201",
                                format!("the type of the closure's parameter `{name}` isn't known"),
                                "nothing decides its type",
                            );
                            self.add(i, |d| {
                                d.help(format!(
                                    "write its type, as in `|{name}: Int32| ...`, or pass the closure where a function type is expected"
                                ))
                            });
                        } else if let Some(span) = self.vars[r as usize].span.take() {
                            let i = self.error(
                                span,
                                "E0201",
                                "the type of this isn't known".into(),
                                "nothing decides its type",
                            );
                            self.add(i, |d| {
                                d.help("write the type on the binding, as in `let x: UInt8? = None`")
                            });
                        }
                        Ty::Error
                    }
                };
                self.vars[r as usize].bound = Some(t);
            }
        }
        for (v, span, value) in std::mem::take(&mut self.literals) {
            if let Ty::Int(t) = self.shallow(&Ty::Var(v, VarKind::Int)) {
                self.fits(span, value, t);
            }
        }
        let exprs = std::mem::take(&mut self.exprs);
        self.exprs = exprs.into_iter().map(|(k, t)| (k, self.resolve(&t))).collect();
        let locals = std::mem::take(&mut self.locals);
        self.locals = locals.into_iter().map(|(k, t)| (k, self.resolve(&t))).collect();
        let instances = std::mem::take(&mut self.instances);
        self.instances = instances
            .into_iter()
            .map(|(k, ts)| (k, ts.iter().map(|t| self.resolve(t)).collect()))
            .collect();
        for c in std::mem::take(&mut self.bound_checks) {
            self.check_bounds(c);
        }
    }

    /// `E0212`: each type argument of a call implements its parameter's
    /// bounds.
    fn check_bounds(&mut self, c: BoundCheck) {
        for ((arg, param), bounds) in c.args.iter().zip(&c.params).zip(&c.bounds) {
            let t = self.resolve(arg);
            if t.is_error() {
                continue;
            }
            for b in bounds {
                // `T: Convert<U>`: the bound's arguments in the call's terms.
                let b = match b {
                    Bound::Trait(d, args) => {
                        Bound::Trait(*d, args.iter().map(|a| a.subst(&c.args)).collect())
                    }
                    b => b.clone(),
                };
                if self.implements(&t, b.clone()) {
                    continue;
                }
                let shown = self.show(&t);
                let trait_ = self.show_bound(&b);
                let i = self.error(
                    c.span,
                    "E0212",
                    format!(
                        "`{shown}` doesn't implement `{trait_}`, which `{param}` of `{}` needs",
                        c.name
                    ),
                    &if shown == *param {
                        format!("`{param}` is passed on here")
                    } else {
                        format!("`{param}` is `{shown}` here")
                    },
                );
                let help = match (&t, &b) {
                    (&Ty::Adt(id, _), &Bound::Builtin(tr)) if derivable(tr) => {
                        format!("add `@derive({trait_})` to `{}`", self.res.def(id).name)
                    }
                    (_, &Bound::Builtin(Trait::Ord)) => {
                        "`Ord` holds for numbers, quantities, characters and instants".into()
                    }
                    (_, &Bound::Builtin(Trait::Numeric)) => "`Numeric` holds for integers and floats".into(),
                    (&Ty::Adt(id, _), Bound::Trait(..)) if self.res.def(id).module == self.module => {
                        format!(
                            "implement it: `impl {trait_} for {} {{ ... }}`",
                            self.res.def(id).name
                        )
                    }
                    (Ty::Param { name, .. }, _) => add_bound(name, &trait_),
                    _ => format!("pass a value of a type that implements `{trait_}`"),
                };
                self.add(i, |d| d.help(help));
            }
        }
    }

    /// Whether `t` implements `trait_`: an `impl` for its type, or a bound
    /// on the type parameter it is. A built-in trait is a derive, or what
    /// the type is.
    fn implements(&self, t: &Ty, trait_: Bound) -> bool {
        let (trait_, args) = match trait_ {
            Bound::Builtin(tr) => return self.supports(t, tr),
            Bound::Trait(d, args) => (d, args),
        };
        // A generic trait's arguments must be the same (SPEC F.14).
        let same = |have: &[Ty]| {
            have.len() == args.len()
                && have
                    .iter()
                    .zip(&args)
                    .all(|(h, a)| self.resolve(h) == self.resolve(a) || h.is_error() || a.is_error())
        };
        match t {
            Ty::Adt(id, _)
                if !self
                    .res
                    .impls
                    .iter()
                    .any(|i| i.trait_ == trait_ && i.owner == *id) =>
            {
                false
            }
            Ty::Adt(..) | Ty::Dyn(_) => self.trait_args_of(t, trait_).is_some_and(|have| same(&have)),
            Ty::Param { index, .. } => self.bounds.get(*index as usize).is_some_and(|b| {
                b.iter()
                    .any(|b| matches!(b, Bound::Trait(d, have) if *d == trait_ && same(have)))
            }),
            Ty::Error => true,
            _ => false,
        }
    }

    /// The type arguments `t`'s implementation of `trait_` gives it: the
    /// `impl`'s for a struct or enum, the bound's for a type parameter
    /// (SPEC F.14). None if it doesn't implement the trait.
    pub(super) fn trait_args_of(&self, t: &Ty, trait_: DefId) -> Option<Vec<Ty>> {
        match t {
            Ty::Adt(id, targs) => {
                if !self
                    .res
                    .impls
                    .iter()
                    .any(|i| i.trait_ == trait_ && i.owner == *id)
                {
                    return None;
                }
                let n = crate::lower::trait_params(self.program, self.res, trait_).len();
                Some(match self.types.impl_args.get(&(trait_, *id)) {
                    Some(args) => args.iter().map(|a| a.subst(targs)).collect(),
                    None => vec![Ty::Error; n],
                })
            }
            Ty::Param { index, .. } => self.bounds.get(*index as usize)?.iter().find_map(|b| match b {
                Bound::Trait(d, args) if *d == trait_ => Some(args.clone()),
                _ => None,
            }),
            // A trait object implements its trait (SPEC F.12), which has no
            // parameters.
            Ty::Dyn(d) if *d == trait_ => Some(Vec::new()),
            _ => None,
        }
    }

    /// `Shape`, `Convert<Celsius>` or `Eq`.
    fn show_bound(&self, b: &Bound) -> String {
        match b {
            Bound::Trait(d, args) if args.is_empty() => self.res.def(*d).name.clone(),
            Bound::Trait(d, args) => {
                let args: Vec<String> = args.iter().map(|a| self.show(a)).collect();
                format!("{}<{}>", self.res.def(*d).name, args.join(", "))
            }
            Bound::Builtin(tr) => tr.name().to_string(),
        }
    }

    /// A call's view of `sig`: its parameters and result, with each type
    /// parameter replaced by a new variable that the arguments and the
    /// context decide. The variables are recorded for the call at `span`,
    /// so code generation builds the right instance.
    /// For a method, `owner` is the type it's called on: the type arguments
    /// of `Pair<Int32, Str>` are its `extend` block's.
    pub(super) fn instantiate(
        &mut self,
        span: Span,
        name: &str,
        sig: &FnSig,
        owner: Option<&Ty>,
    ) -> (Vec<(String, Ty)>, Ty) {
        if sig.generics.is_empty() {
            return (sig.params.clone(), sig.ret.clone());
        }
        let f = name.to_string();
        let vars: Vec<Ty> = sig
            .generics
            .iter()
            .enumerate()
            .map(|(i, g)| {
                let t = self.new_any(span);
                if let Ty::Var(v, _) = t {
                    let (what, help) = if sig.consts.get(i).copied().unwrap_or(false) {
                        (
                            "constant parameter",
                            format!("pass `{f}` an array whose length is `{g}`, or write the type wanted on the binding"),
                        )
                    } else {
                        (
                            "type parameter",
                            format!("pass `{f}` an argument whose type uses `{g}`, or write the type wanted on the binding"),
                        )
                    };
                    self.vars[v as usize].param = Some((what, g.clone(), f.clone(), help));
                }
                t
            })
            .collect();
        // A trait's method, through a bound or a default body: `Self` is
        // the receiver, and a generic trait's parameters are what its
        // `impl` or bound gives (SPEC F.14).
        if let Some(trait_) = sig.trait_ {
            if let Some(t) = owner {
                self.unify(&vars[0], t);
                let base = self.shallow(t);
                if let Some(args) = self.trait_args_of(&base, trait_) {
                    for (v, a) in vars[1..].iter().zip(&args) {
                        self.unify(v, a);
                    }
                }
            }
        } else if let Some(Ty::Adt(_, args)) = owner.map(|t| self.shallow(t))
            && args.len() == sig.outer
        {
            for (v, a) in vars.iter().zip(&args) {
                self.unify(v, a);
            }
        }
        // `S.Output`: decided by `S`'s `impl`, once `S` is known.
        let start = sig.generics.len() - sig.assoc.len();
        for (k, a) in sig.assoc.iter().enumerate() {
            self.projections.push(Projection {
                base: vars[a.param as usize].clone(),
                trait_: a.trait_,
                name: a.name.clone(),
                arg: None,
                out: vars[start + k].clone(),
            });
        }
        // `C: Convert<T>`: `T` is what `C`'s `impl` says, once `C` is known.
        let mut generic = false;
        for (i, bounds) in sig.bounds.iter().enumerate() {
            for b in bounds {
                let Bound::Trait(d, args) = b else { continue };
                for (k, a) in args.iter().enumerate() {
                    generic = true;
                    self.projections.push(Projection {
                        base: vars[i].clone(),
                        trait_: *d,
                        name: String::new(),
                        arg: Some(k),
                        out: a.subst(&vars),
                    });
                }
            }
        }
        if !sig.assoc.is_empty() || generic {
            self.settle();
        }
        if sig.bounds.iter().any(|b| !b.is_empty()) {
            self.bound_checks.push(BoundCheck {
                span,
                name: f.clone(),
                args: vars.clone(),
                params: sig.generics.clone(),
                bounds: sig.bounds.clone(),
            });
        }
        self.instances.push((key(self.file, span), vars.clone()));
        let params = sig
            .params
            .iter()
            .map(|(n, t)| (n.clone(), t.subst(&vars)))
            .collect();
        (params, sig.ret.subst(&vars))
    }

    // ---- functions and blocks -------------------------------------------------

    fn function(&mut self, decl: &FnDecl, sig: &FnSig, owner: Option<DefId>) {
        self.self_ty = owner.and_then(|o| {
            sig.self_param.map(|p| {
                // `Pair<A, B>` in `extend Pair<A, B>`.
                let args = (0..sig.outer)
                    .map(|i| Ty::Param {
                        index: i as u32,
                        name: sig.generics[i].clone(),
                    })
                    .collect();
                // In a trait's default body, the implementing type.
                let t = if self.res.def(o).kind == DefKind::Trait {
                    Ty::Param {
                        index: 0,
                        name: "Self".into(),
                    }
                } else {
                    Ty::Adt(o, args)
                };
                match p {
                    SelfParam::Value => t,
                    SelfParam::Ref | SelfParam::RefVar => Ty::Ref {
                        mutable: p == SelfParam::RefVar,
                        inner: Box::new(t),
                    },
                }
            })
        });
        self.in_async = sig.is_async;
        self.bounds = sig.bounds.clone();
        self.assoc = sig.assoc.clone();
        self.assoc_start = sig.generics.len() - sig.assoc.len();
        for (p, (_, t)) in decl.params.iter().zip(&sig.params) {
            if let Some(Res::Local(l)) = self.res.get(self.file, p.name.span) {
                self.locals.insert(l, t.clone());
            }
        }
        let ret = sig.ret.clone();
        // A unit function's final value is discarded; an unused value is
        // reported on its own (SPEC 6.1).
        if ret == Ty::unit() {
            self.block(&decl.body, None, false);
        } else {
            let t = self.block(&decl.body, Some(&ret), true);
            match tail(&decl.body) {
                Some(e) => self.coerce(e, &t, &ret),
                None if matches!(self.shallow(&t), Ty::Never | Ty::Error) => {}
                None => {
                    let shown = self.show(&ret);
                    let at = decl.ret.as_ref().map_or(decl.name.span, |r| r.span);
                    let i = self.error(
                        at,
                        "E0201",
                        format!(
                            "`{}` must return `{shown}`, but its body ends without a value",
                            decl.name.name
                        ),
                        "the return type",
                    );
                    if let Some(last) = decl.body.stmts.last() {
                        self.secondary(i, last.span, "the last statement doesn't give a value".into());
                    }
                }
            }
        }
        self.finish();
    }

    /// Checks a block. `used` says whether its value is used: a branch in
    /// statement position may have any type.
    fn block(&mut self, b: &Block, expected: Option<&Ty>, used: bool) -> Ty {
        let mut diverges = false;
        let n = b.stmts.len();
        for (i, s) in b.stmts.iter().enumerate() {
            match &s.kind {
                StmtKind::Let {
                    pat,
                    ty,
                    value,
                    else_,
                    ..
                } => self.let_stmt(pat, ty.as_ref(), value, else_.as_ref()),
                StmtKind::Assign { target, op, value } => self.assign(target, *op, value),
                StmtKind::Expr(e) if i + 1 == n => {
                    let t = self.expr_with(e, expected, used);
                    if !used {
                        self.unused(e, &t);
                    }
                    return t;
                }
                StmtKind::Expr(e) => {
                    let t = self.expr_with(e, None, false);
                    if t == Ty::Never {
                        diverges = true;
                    }
                    self.unused(e, &t);
                }
                StmtKind::Error => {}
            }
        }
        if diverges { Ty::Never } else { Ty::unit() }
    }

    /// `E0206`: an expression whose value isn't used must be `()` or `!`
    /// (SPEC 6.1). `if`, `match`, blocks and loops are skipped: their own
    /// branches and bodies are checked.
    fn unused(&mut self, e: &Expr, t: &Ty) {
        if matches!(
            strip(e).kind,
            ExprKind::If { .. }
                | ExprKind::Match { .. }
                | ExprKind::Block(_)
                | ExprKind::Loop(_)
                | ExprKind::While { .. }
                | ExprKind::For { .. }
                | ExprKind::Par(_)
        ) {
            return;
        }
        self.default_var(t);
        let t = self.resolve(t);
        if matches!(t, Ty::Error | Ty::Never) || t == Ty::unit() {
            return;
        }
        let shown = self.show(&t);
        let i = self.error(
            e.span,
            "E0206",
            format!("unused value of type `{shown}`"),
            "this value is never used",
        );
        let result = matches!(t, Ty::Result(..));
        self.add(i, |d| {
            let d = d.help("use it, or discard it explicitly with `let _ = ...`");
            if result {
                d.note("a `Result` can hold an error: handle it with `match`, `?` or `or_raise`")
            } else {
                d
            }
        });
    }

    fn let_stmt(&mut self, pat: &Pat, ty: Option<&Type>, value: &Expr, else_: Option<&Block>) {
        let declared = ty.and_then(|t| self.types.written.get(&key(self.file, t.span)).cloned());
        let t = self.expr(value, declared.as_ref());
        let t = match declared {
            Some(d) => {
                self.coerce(value, &t, &d);
                d
            }
            None => t,
        };
        let p = self.pat(pat, &t, None);
        match else_ {
            Some(b) => self.let_else(b),
            None => self.irrefutable(pat, p, &t, "let"),
        }
    }

    /// Gives a pattern's bindings their types. Bindings of a pattern that
    /// had an error are unknown.
    fn bind_unknown(&mut self, pat: &Pat) {
        struct Names<'a, 'b>(&'a mut Cx<'b>);
        impl aether_syntax::visit::Visitor for Names<'_, '_> {
            fn visit_pat(&mut self, p: &Pat) {
                let span = match &p.kind {
                    PatKind::Ident { name, .. } => Some(name.span),
                    _ => None,
                };
                if let PatKind::Struct { fields, .. } = &p.kind {
                    for f in fields.iter().filter(|f| f.pat.is_none()) {
                        if let Some(Res::Local(l)) = self.0.res.get(self.0.file, f.name.span) {
                            self.0.locals.insert(l, Ty::Error);
                        }
                    }
                }
                if let Some(span) = span
                    && let Some(Res::Local(l)) = self.0.res.get(self.0.file, span)
                {
                    self.0.locals.insert(l, Ty::Error);
                }
                aether_syntax::visit::walk_pat(self, p);
            }
            fn visit_expr(&mut self, _: &Expr) {}
        }
        aether_syntax::visit::Visitor::visit_pat(&mut Names(self), pat);
    }

    // ---- assignment and places ---------------------------------------------------

    fn assign(&mut self, target: &Expr, op: AssignOp, value: &Expr) {
        let tt = self.expr(target, None);
        if !matches!(self.shallow(&tt), Ty::Error) {
            self.mutable_place(target, "assign to");
        }
        let vt = self.expr(value, Some(&tt));
        let bop = match op {
            AssignOp::Set => {
                self.coerce(value, &vt, &tt);
                return;
            }
            AssignOp::Add => BinOp::Add,
            AssignOp::Sub => BinOp::Sub,
            AssignOp::Mul => BinOp::Mul,
            AssignOp::Div => BinOp::Div,
        };
        let rt = self.operate(bop, target, value, &tt, &vt, None);
        if !matches!(self.shallow(&rt), Ty::Error) && !self.unify(&rt, &ops::base(&self.shallow(&tt))) {
            let (r, t) = (self.show(&rt), self.show(&tt));
            let at = ops::op_span(&self.program.file(self.file).source, bop, target.span, value.span);
            let at = Span::new(at.lo as usize, at.hi as usize + 1);
            let i = self.error(
                at,
                "E0201",
                format!(
                    "`{}` gives `{r}`, but `{}` is `{t}`",
                    op.as_str(),
                    self.text(target.span)
                ),
                &format!("this gives `{r}`"),
            );
            self.add(i, |d| d.note("compound assignment must keep the target's type"));
        }
    }

    /// Checks that a place can be assigned to or borrowed with `&var`
    /// (SPEC 6.2, 9.2).
    fn mutable_place(&mut self, e: &Expr, verb: &str) {
        match &e.kind {
            ExprKind::Paren(x) => self.mutable_place(x, verb),
            ExprKind::Name(id) => match self.res.get(self.file, id.span) {
                Some(Res::Local(l)) => {
                    let local = self.res.local(l);
                    let kind = local.kind;
                    let decl = local.span;
                    let ok = matches!(
                        kind,
                        LocalKind::Binding { mutable: true } | LocalKind::Owns | LocalKind::State
                    );
                    if !ok {
                        let what = match kind {
                            LocalKind::Binding { .. } => "a `let` binding".to_string(),
                            k => format!("a {}", k.describe()),
                        };
                        let i = self.error(
                            e.span,
                            "E0305",
                            format!("cannot {verb} `{}`: it's {what}", id.name),
                            "not mutable",
                        );
                        self.secondary(i, decl, "declared here".into());
                        if matches!(kind, LocalKind::Binding { .. }) {
                            let name = id.name.clone();
                            self.add(i, |d| d.help(format!("declare it with `var {name}`")));
                        }
                    }
                }
                Some(Res::Def(_)) => {
                    self.error(
                        e.span,
                        "E0305",
                        format!("cannot {verb} `{}`: it isn't a variable", id.name),
                        "not a variable",
                    );
                }
                _ => {}
            },
            ExprKind::SelfValue => {
                let i = self.error(e.span, "E0305", format!("cannot {verb} `self`"), "not mutable");
                if verb != "assign to" || !matches!(self.self_ty, Some(Ty::Ref { mutable: true, .. })) {
                    self.add(i, |d| d.help("take `&var self` to change the receiver's fields"));
                }
            }
            ExprKind::Field { base, .. } | ExprKind::Index { base, .. } => {
                let bt = self
                    .exprs
                    .get(&key(self.file, base.span))
                    .map(|t| self.shallow(t))
                    .unwrap_or(Ty::Error);
                match bt {
                    Ty::Ref { mutable: true, .. } => {}
                    Ty::Ref { mutable: false, .. } => {
                        let shown = self.show(&bt);
                        let i = self.error(
                            e.span,
                            "E0305",
                            format!("cannot {verb} this: it's behind a `&` borrow"),
                            "behind `&`",
                        );
                        self.secondary(i, base.span, format!("this is `{shown}`"));
                        self.add(i, |d| d.help("borrow it with `&var` instead"));
                    }
                    Ty::Error => {}
                    _ => self.mutable_place(base, verb),
                }
            }
            ExprKind::Unary {
                op: UnOp::Deref,
                expr,
            } => {
                let t = self
                    .exprs
                    .get(&key(self.file, expr.span))
                    .map(|t| self.shallow(t))
                    .unwrap_or(Ty::Error);
                if let Ty::Ref { mutable: false, .. } = t {
                    self.error(
                        e.span,
                        "E0305",
                        format!("cannot {verb} this: it's behind a `&` borrow"),
                        "behind `&`",
                    );
                }
            }
            _ if verb == "assign to" => {
                self.error(
                    e.span,
                    "E0201",
                    "this can't be assigned to".into(),
                    "not a variable, field or element",
                );
            }
            // `&var` of a temporary is fine.
            _ => {}
        }
    }

    // ---- coercion ------------------------------------------------------------

    /// Checks that `e`, of type `found`, can be used where `expected` is
    /// wanted: the same type, `!`, a range type's value as its base, a
    /// value proven to fit a range type (SPEC 5.4), `&var T` as `&T`, or
    /// `&[T; N]` as `&[T]`.
    fn coerce(&mut self, e: &Expr, found: &Ty, expected: &Ty) {
        let (f, x) = (self.shallow(found), self.shallow(expected));
        if matches!(f, Ty::Error | Ty::Never) || x.is_error() {
            return;
        }
        match (&f, &x) {
            (
                _,
                Ty::Range {
                    base,
                    lo,
                    hi,
                    inclusive,
                },
            ) => {
                let fb = match &f {
                    Ty::Int(i) => Some(*i),
                    Ty::Range { base, .. } => Some(*base),
                    Ty::Var(v, VarKind::Int) => {
                        self.bind(*v, &Ty::Int(*base));
                        Some(*base)
                    }
                    _ => None,
                };
                if fb != Some(*base) {
                    return self.mismatch(e, &f, &x);
                }
                if f == x {
                    return;
                }
                let (Const::Value(l), Const::Value(h)) = (lo, hi) else {
                    return;
                };
                let last = if *inclusive { *h } else { h - 1 };
                match self.interval(e, &f) {
                    Some((a, b)) if a >= *l && b <= last => {}
                    iv => {
                        let shown = self.show(&x);
                        let found = self.show(&f);
                        let (message, label) = match iv {
                            Some((a, b)) if a == b => (
                                format!("{a} is outside `{shown}`"),
                                format!("must be from {l} to {last}"),
                            ),
                            Some((a, b)) => (
                                format!("this `{found}` might be outside `{shown}`"),
                                format!("can be from {a} to {b}"),
                            ),
                            None => (
                                format!("this `{found}` might be outside `{shown}`"),
                                String::new(),
                            ),
                        };
                        let i = self.error(e.span, "E0802", message, &label);
                        if !matches!(iv, Some((a, b)) if a == b) {
                            self.add(i, |d| {
                                d.help("convert it with a runtime check, using `try_from` or `clamp` on the range type")
                            });
                        }
                    }
                }
            }
            (Ty::Range { base, .. }, Ty::Int(i)) if base == i => {}
            // `Box<Square, in h>` where `Box<dyn Shape, in h>` is wanted
            // (SPEC F.13).
            (Ty::Box(a, h), Ty::Box(b, g)) if h == g && matches!(self.shallow(b), Ty::Dyn(_)) => {
                let Ty::Dyn(tr) = self.shallow(b) else {
                    unreachable!()
                };
                self.coerce_dyn(e, &f, &x, a, tr);
            }
            // A function, or a closure that captures nothing, is a closure
            // (SPEC F.9).
            (
                Ty::Fn { .. },
                Ty::Ref {
                    mutable: false,
                    inner,
                },
            ) if matches!(self.shallow(inner), Ty::Fn { .. }) => {
                if !self.unify(&f, inner) {
                    self.mismatch(e, &f, &x);
                }
            }
            (
                Ty::Ref {
                    mutable: m1,
                    inner: a,
                },
                Ty::Ref {
                    mutable: m2,
                    inner: b,
                },
            ) if *m1 || !*m2 => {
                // `&Square` where `&dyn Shape` is wanted (SPEC F.12).
                if let Ty::Dyn(tr) = self.shallow(b) {
                    return self.coerce_dyn(e, &f, &x, a, tr);
                }
                if self.unify(a, b) {
                    return;
                }
                if let (Ty::Array(a, _), Ty::Slice(b)) = (self.shallow(a), self.shallow(b))
                    && self.unify(&a, &b)
                {
                    return;
                }
                self.mismatch(e, &f, &x);
            }
            _ => {
                if !self.unify(&f, &x) {
                    self.mismatch(e, &f, &x);
                }
            }
        }
    }

    /// A value of type `a` made into a `dyn tr`, behind a reference or in a
    /// box: `a` must implement the trait.
    pub(super) fn coerce_dyn(&mut self, e: &Expr, f: &Ty, x: &Ty, a: &Ty, tr: DefId) {
        let a = self.shallow(a);
        if a == Ty::Dyn(tr) || a.is_error() || self.implements(&a, Bound::plain(tr)) {
            return;
        }
        self.mismatch(e, f, x);
        let (shown, trait_) = (self.show(&a), self.res.def(tr).name.clone());
        let help = match a {
            Ty::Adt(id, _) if self.res.def(id).module == self.module => {
                format!("implement it: `impl {trait_} for {shown} {{ ... }}`")
            }
            Ty::Param { name, .. } => add_bound(&name, &trait_),
            _ => format!("only a type that implements `{trait_}` can be a `dyn {trait_}`"),
        };
        if let Some(last) = self.diags.len().checked_sub(1) {
            self.add(last, |d| d.help(help));
        }
    }

    /// Whether `t` is the type `name` of the standard module in `file`.
    fn standard_type(&self, t: &Ty, file: &str, name: &str) -> bool {
        let Ty::Adt(id, _) = t else { return false };
        let def = self.res.def(*id);
        def.name == name
            && def
                .site
                .is_some_and(|(f, _)| self.program.file(f).source.name == file)
    }

    fn mismatch(&mut self, e: &Expr, found: &Ty, expected: &Ty) {
        // A write that isn't durable where one that is is needed (SPEC
        // E.15): `io.fs`'s `Pending` for its `Durable`.
        if self.standard_type(expected, "<std>/io/fs.ae", "Durable")
            && self.standard_type(found, "<std>/io/fs.ae", "Pending")
        {
            let i = self.error(
                e.span,
                "E1505",
                "cannot acknowledge a write that is not yet durable".into(),
                "`Pending`: written, but maybe only to the operating system's cache",
            );
            self.add(i, |d| {
                d.note("only a sync gives a `Durable`: until then a power cut can lose the write")
                    .help("call `.sync().await` on it first, or write the trade-off down with `fs.Durable.by_policy(pending, policy)`")
            });
            return;
        }
        let (want, got) = (self.show(expected), self.show(found));
        let i = self.error(
            e.span,
            "E0201",
            format!("expected `{want}`, found `{got}`"),
            &format!("this is `{got}`"),
        );
        if let (Ty::Quantity(k), ExprKind::Number(_)) = (expected, &strip(e).kind) {
            let example = format!("{} {}", self.text(strip(e).span), base_symbol(*k));
            self.add(i, |d| d.help(format!("write the unit, as in `{example}`")));
        }
        // A closure that borrows variables where a `fn` is wanted.
        if let (Ty::Ref { inner, .. }, Ty::Fn { .. }) = (self.shallow(found), self.shallow(expected))
            && matches!(self.shallow(&inner), Ty::Fn { .. })
            && let ExprKind::Closure(c) = &strip(e).kind
        {
            let names: Vec<String> = crate::closure_captures(self.res, self.file, strip(e).span, &c.body)
                .iter()
                .map(|c| match c {
                    crate::Capture::Local(l) => self.res.local(*l).name.clone(),
                    crate::Capture::SelfValue => "self".into(),
                })
                .collect();
            let l = list(&names);
            let them = if names.len() == 1 { "it" } else { "them" };
            self.add(i, |d| {
                d.note(format!("the closure uses {l} from around it, so it borrows {them}"))
                    .help("`fn(...)` is for functions and closures that use nothing from around them; a parameter that takes any closure is `&fn(...)`")
            });
        }
        // A function where its result was wanted.
        let f = match self.shallow(found) {
            Ty::Ref { inner, .. } => self.shallow(&inner),
            t => t,
        };
        if let Ty::Fn { ret, .. } = f
            && !matches!(self.shallow(expected), Ty::Fn { .. } | Ty::Ref { .. })
            && self.unify(&ret, expected)
        {
            let name = self.text(strip(e).span);
            self.add(i, |d| d.help(format!("call it: `{name}(...)`")));
        }
    }

    /// The known interval of an integer expression (SPEC 5.4): a literal or
    /// constant's value, arithmetic on known intervals, a cast's source, a
    /// range type's bounds, or an integer type's range.
    fn interval(&self, e: &Expr, t: &Ty) -> Option<(i128, i128)> {
        let within = |iv: (i128, i128)| match self.type_interval(t) {
            Some((lo, hi)) => {
                let (a, b) = (iv.0.max(lo), iv.1.min(hi));
                (a <= b).then_some((a, b))
            }
            None => Some(iv),
        };
        match &strip(e).kind {
            ExprKind::Binary { op, lhs, rhs } => {
                if let Some(iv) = self.arithmetic(*op, lhs, rhs).and_then(within) {
                    return Some(iv);
                }
            }
            ExprKind::Cast { expr, .. } => {
                let st = self
                    .exprs
                    .get(&key(self.file, expr.span))
                    .map(|t| self.shallow(t));
                if let Some(iv) = st.and_then(|st| self.interval(expr, &st)).and_then(within) {
                    return Some(iv);
                }
            }
            ExprKind::Number(Number::Int(v)) => return Some((*v as i128, *v as i128)),
            ExprKind::Unary { op: UnOp::Neg, expr } => {
                if let ExprKind::Number(Number::Int(v)) = strip(expr).kind {
                    return Some((-(v as i128), -(v as i128)));
                }
            }
            ExprKind::Name(id) => {
                if let Some(Res::Def(d)) = self.res.get(self.file, id.span)
                    && let Some((Value::Int(v), _)) = self.types.consts.consts.get(&d)
                {
                    return Some((*v, *v));
                }
            }
            _ => {}
        }
        self.type_interval(t)
    }

    /// The values a type holds: a range type's bounds or an integer type's
    /// range.
    fn type_interval(&self, t: &Ty) -> Option<(i128, i128)> {
        match self.shallow(t) {
            Ty::Range {
                lo: Const::Value(l),
                hi: Const::Value(h),
                inclusive,
                ..
            } => Some((l, if inclusive { h } else { h - 1 })),
            Ty::Range { base, .. } | Ty::Int(base) => Some(int_range(base)),
            _ => None,
        }
    }

    /// The interval of integer arithmetic, from its operands' intervals.
    /// `None` when it can't be bounded (a divisor that can be 0) or isn't
    /// arithmetic.
    fn arithmetic(&self, op: BinOp, lhs: &Expr, rhs: &Expr) -> Option<(i128, i128)> {
        let side = |e: &Expr| {
            let t = self.exprs.get(&key(self.file, e.span)).map(|t| self.shallow(t))?;
            self.interval(e, &t)
        };
        let ((a, b), (c, d)) = (side(lhs)?, side(rhs)?);
        let hull = |xs: [Option<i128>; 4]| {
            let xs: Option<Vec<i128>> = xs.into_iter().collect();
            let xs = xs?;
            Some((*xs.iter().min()?, *xs.iter().max()?))
        };
        match op {
            BinOp::Add => Some((a.checked_add(c)?, b.checked_add(d)?)),
            BinOp::Sub => Some((a.checked_sub(d)?, b.checked_sub(c)?)),
            BinOp::Mul => hull([
                a.checked_mul(c),
                a.checked_mul(d),
                b.checked_mul(c),
                b.checked_mul(d),
            ]),
            // Division truncates toward zero, so the extremes are at the
            // divisor's ends when it doesn't contain 0.
            BinOp::Div if c > 0 || d < 0 => hull([
                a.checked_div(c),
                a.checked_div(d),
                b.checked_div(c),
                b.checked_div(d),
            ]),
            // The remainder has the dividend's sign and is smaller than the
            // divisor.
            BinOp::Rem if c > 0 || d < 0 => {
                let m = c.unsigned_abs().max(d.unsigned_abs()) as i128 - 1;
                let lo = if a >= 0 { 0 } else { (-m).max(a) };
                let hi = if b <= 0 { 0 } else { m.min(b) };
                Some((lo, hi))
            }
            _ => None,
        }
    }

    /// Reports an integer literal that doesn't fit its type.
    fn fits(&mut self, span: Span, v: i128, t: IntTy) -> bool {
        let (lo, hi) = int_range(t);
        if v < lo || v > hi {
            self.error(
                span,
                "E0102",
                format!("{v} doesn't fit `{}`", t.name()),
                &format!("`{}` holds {lo} to {hi}", t.name()),
            );
            return false;
        }
        true
    }

    // ---- expressions -----------------------------------------------------------

    fn expr(&mut self, e: &Expr, expected: Option<&Ty>) -> Ty {
        self.expr_with(e, expected, true)
    }

    fn expr_with(&mut self, e: &Expr, expected: Option<&Ty>, used: bool) -> Ty {
        let iter_here = std::mem::take(&mut self.iter_here);
        let t = match &e.kind {
            // `(0..n).map(...)`: a range is an iterator.
            ExprKind::Range { .. } if iter_here => match self.for_iter(e) {
                Ty::Error => Ty::Error,
                t => Ty::Iter(Box::new(t)),
            },
            ExprKind::Paren(_) => {
                self.iter_here = iter_here;
                let t = self.expr_kind(e, expected, used);
                self.iter_here = false;
                t
            }
            _ => self.expr_kind(e, expected, used),
        };
        let t = if !iter_here && matches!(self.shallow(&t), Ty::Iter(_)) {
            let shown = self.show(&t);
            let i = self.error(
                e.span,
                "E0190",
                "an iterator can't be kept or passed on yet".into(),
                &format!("this is `{shown}`"),
            );
            self.add(i, |d| {
                d.note("an iterator is used where it's made")
                    .help("end the chain with a method that uses it up, such as `.count()`, `.sum()` or `.collect_bounded()`, or loop over it with `for`")
            });
            Ty::Error
        } else {
            t
        };
        // A call's arguments may have decided a type argument whose
        // associated types the result uses.
        if matches!(e.kind, ExprKind::Call { .. } | ExprKind::MethodCall { .. })
            && !self.projections.is_empty()
        {
            self.settle();
        }
        self.exprs.insert(key(self.file, e.span), t.clone());
        t
    }

    fn expr_kind(&mut self, e: &Expr, expected: Option<&Ty>, used: bool) -> Ty {
        let expected = expected.map(|t| self.shallow(t));
        let expected = expected.as_ref();
        match &e.kind {
            ExprKind::Number(n) => self.literal(e.span, *n, false, expected),
            ExprKind::Quantity(_, unit) => Ty::Quantity(unit.kind),
            ExprKind::Str(_) => Ty::Str,
            ExprKind::Bytes(b) => Ty::Array(Box::new(Ty::Int(IntTy::U8)), Const::Value(b.len() as i128)),
            ExprKind::Char(_) => Ty::Char,
            ExprKind::Bool(_) => Ty::Bool,
            ExprKind::Paren(x) => self.expr_with(x, expected, used),
            ExprKind::Closure(c) => self.closure(e.span, c, expected),
            ExprKind::Name(id) => self.name(id, expected),
            ExprKind::SelfValue => self.self_ty.clone().unwrap_or(Ty::Error),
            ExprKind::Field { base, name } => self.field(e.span, base, name, expected),
            ExprKind::Call { callee, args } => self.call(e.span, callee, args, expected),
            ExprKind::Await(inner) => self.await_(e.span, inner, expected),
            ExprKind::Struct { ty, fields } => self.struct_lit(ty, fields, expected),
            ExprKind::Index { base, index } => self.index(base, index),
            ExprKind::Range { .. } => {
                self.error(
                    e.span,
                    "E0201",
                    "a range can only be used in `for`, as an iterator `(lo..hi).map(...)`, in a slice `a[lo..hi]`, or in a pattern".into(),
                    "not allowed here",
                );
                Ty::Error
            }
            ExprKind::Unary { op, expr } => self.unary(e.span, *op, expr, expected),
            ExprKind::Borrow { mutable, expr } => {
                let inner = match expected {
                    Some(Ty::Ref { inner, .. }) => Some(inner.as_ref().clone()),
                    _ => None,
                };
                let t = self.expr(expr, inner.as_ref());
                if *mutable && !matches!(self.shallow(&t), Ty::Error) {
                    self.mutable_place(expr, "borrow as `&var`");
                }
                Ty::Ref {
                    mutable: *mutable,
                    inner: Box::new(t),
                }
            }
            ExprKind::Binary { op, lhs, rhs } => self.binary(*op, lhs, rhs, expected),
            ExprKind::Cast { expr, ty } => self.cast(e.span, expr, ty),
            ExprKind::Tuple(items) => {
                let want = match expected {
                    Some(Ty::Tuple(ts)) if ts.len() == items.len() => Some(ts.clone()),
                    _ => None,
                };
                Ty::Tuple(
                    items
                        .iter()
                        .enumerate()
                        .map(|(i, x)| self.expr(x, want.as_ref().map(|w| &w[i])))
                        .collect(),
                )
            }
            ExprKind::Array(items) => {
                let mut elem = match expected {
                    Some(Ty::Array(t, _)) => Some(t.as_ref().clone()),
                    _ => None,
                };
                for x in items {
                    let t = self.expr(x, elem.as_ref());
                    match &elem {
                        Some(want) => {
                            let want = want.clone();
                            self.coerce(x, &t, &want);
                        }
                        None => elem = Some(t),
                    }
                }
                match elem {
                    Some(t) => Ty::Array(Box::new(t), Const::Value(items.len() as i128)),
                    None => {
                        self.error(
                            e.span,
                            "E0201",
                            "the element type of an empty array isn't known".into(),
                            "write the type on the binding",
                        );
                        Ty::Error
                    }
                }
            }
            ExprKind::ArrayRepeat { value, count } => {
                let elem = match expected {
                    Some(Ty::Array(t, _)) => Some(t.as_ref().clone()),
                    _ => None,
                };
                let t = self.expr(value, elem.as_ref());
                if let Some(want) = &elem {
                    self.coerce(value, &t, want);
                }
                // `[0; N]` with a constant parameter has length `N`.
                if let ExprKind::Name(n) = &count.kind
                    && let Some(Res::Local(l)) = self.res.get(self.file, n.span)
                    && let LocalKind::ConstParam { index } = self.res.local(l).kind
                {
                    let len = Const::Param {
                        index,
                        name: n.name.clone(),
                    };
                    return Ty::Array(Box::new(elem.unwrap_or(t)), len);
                }
                match self.types.consts.exprs.get(&key(self.file, count.span)) {
                    Some(n) => Ty::Array(Box::new(elem.unwrap_or(t)), Const::Value(*n)),
                    None => Ty::Error,
                }
            }
            ExprKind::Block(b) => self.block(b, expected, used),
            ExprKind::If { cond, then, else_ } => self.if_expr(cond, then, else_.as_deref(), expected, used),
            ExprKind::While { cond, bound, body } => {
                self.cond(cond);
                self.loops.push(LoopCx {
                    kind: LoopKind::While,
                    value: None,
                    breaks: false,
                });
                self.block(body, None, false);
                self.loops.pop();
                if bound.is_some() { Ty::Bool } else { Ty::unit() }
            }
            ExprKind::Loop(body) => {
                self.loops.push(LoopCx {
                    kind: LoopKind::Loop,
                    value: None,
                    breaks: false,
                });
                self.block(body, None, false);
                let cx = self.loops.pop().expect("pushed above");
                match (cx.breaks, cx.value) {
                    (false, _) => Ty::Never,
                    (true, Some(t)) => t,
                    (true, None) => Ty::unit(),
                }
            }
            ExprKind::For { pat, iter, body, par } => {
                let elem = self.for_iter(iter);
                if *par {
                    self.par_iter(iter);
                    self.par_profile(e.span, "par");
                }
                let p = self.pat(pat, &elem, None);
                self.irrefutable(pat, p, &elem, "for");
                self.loops.push(LoopCx {
                    kind: if *par { LoopKind::Par } else { LoopKind::For },
                    value: None,
                    breaks: false,
                });
                self.par_depth += u32::from(*par);
                self.block(body, None, false);
                self.par_depth -= u32::from(*par);
                if *par {
                    self.par_shares(body, e.span.lo);
                }
                self.loops.pop();
                Ty::unit()
            }
            ExprKind::Par(body) => {
                self.par_profile(e.span, "par");
                for s in &body.stmts {
                    if let StmtKind::Let { pat, .. } = &s.kind {
                        let i = self.error(
                            pat.span,
                            "E1506",
                            "a `let` at the top of `par { }` would end with its thread".into(),
                            "bound here",
                        );
                        self.add(i, |d| {
                            d.note("each statement of `par { }` runs on a thread of its own")
                                .help("declare it with `var` before `par`, and assign it in the block")
                        });
                    }
                }
                self.loops.push(LoopCx {
                    kind: LoopKind::Par,
                    value: None,
                    breaks: false,
                });
                self.par_depth += 1;
                self.block(body, None, false);
                self.par_depth -= 1;
                self.par_shares(body, e.span.lo);
                self.loops.pop();
                Ty::unit()
            }
            ExprKind::Break(value) => {
                self.break_expr(e.span, value.as_deref());
                Ty::Never
            }
            ExprKind::Continue => {
                if self.loops.last().is_some_and(|l| l.kind == LoopKind::Par) {
                    self.left_par(e.span, "`continue`");
                } else if self.loops.is_empty() {
                    self.error(
                        e.span,
                        "E0201",
                        "`continue` outside a loop".into(),
                        "not in a loop",
                    );
                }
                Ty::Never
            }
            ExprKind::Return(value) => {
                if self.par_depth > 0 {
                    self.left_par(e.span, "`return`");
                }
                let ret = self.ret.clone();
                match value {
                    Some(x) => {
                        let t = self.expr(x, Some(&ret));
                        self.coerce(x, &t, &ret);
                    }
                    None if ret != Ty::unit() => {
                        let shown = self.show(&ret);
                        self.error(
                            e.span,
                            "E0201",
                            format!("`return` needs a value: this function returns `{shown}`"),
                            "no value",
                        );
                    }
                    None => {}
                }
                Ty::Never
            }
            ExprKind::Raise(x) => {
                let t = self.expr(x, None);
                self.fault_value(x, &t, "`raise`");
                Ty::Never
            }
            ExprKind::MethodCall { receiver, name, args } => {
                self.method_call(e.span, receiver, name, args, expected)
            }
            ExprKind::Try(x) => {
                if self.par_depth > 0 {
                    self.left_par(e.span, "`?`");
                }
                self.try_expr(e.span, x)
            }
            ExprKind::Match { scrutinee, arms } => self.match_expr(scrutinee, arms, expected, used),
            ExprKind::Variant(name) => self.dot_variant(e.span, name, None, expected),
            ExprKind::Error => Ty::Error,
        }
    }

    /// A number literal, negated when `negative` (so `-128` fits `Int8`).
    fn literal(&mut self, span: Span, n: Number, negative: bool, expected: Option<&Ty>) -> Ty {
        let int = |v: u64| if negative { -(v as i128) } else { v as i128 };
        match (n, expected) {
            (Number::Int(v), Some(Ty::Int(t))) => {
                self.fits(span, int(v), *t);
                Ty::Int(*t)
            }
            (Number::Int(v), Some(Ty::Range { base, .. })) => {
                self.fits(span, int(v), *base);
                Ty::Int(*base)
            }
            (_, Some(Ty::Float(f))) => Ty::Float(*f),
            (_, Some(Ty::Quantity(_))) => Ty::Float(FloatTy::F32),
            // A variable already decided: the literal has its type.
            (_, Some(t @ Ty::Var(..))) if !matches!(self.shallow(t), Ty::Var(..)) => {
                let t = self.shallow(t);
                self.literal(span, n, negative, Some(&t))
            }
            (Number::Int(v), Some(Ty::Var(x, _))) => {
                let r = self.root(*x);
                // A type parameter's variable becomes a number's.
                if self.vars[r as usize].kind == VarKind::Any {
                    self.vars[r as usize].kind = VarKind::Int;
                }
                self.literals.push((r, span, int(v)));
                Ty::Var(r, self.vars[r as usize].kind)
            }
            (Number::Float(_), Some(Ty::Var(x, _))) => {
                let r = self.root(*x);
                self.vars[r as usize].kind = VarKind::Float;
                Ty::Var(r, VarKind::Float)
            }
            (Number::Int(v), _) => {
                let t = self.new_var(VarKind::Int);
                if let Ty::Var(r, _) = t {
                    self.literals.push((r, span, int(v)));
                }
                t
            }
            (Number::Float(_), _) => self.new_var(VarKind::Float),
        }
    }

    fn name(&mut self, id: &Ident, expected: Option<&Ty>) -> Ty {
        match self.res.get(self.file, id.span) {
            Some(Res::Prelude(p)) if p.kind == PreludeKind::Value => {
                if p.name == "None" {
                    return match expected.map(|t| self.shallow(t)) {
                        Some(t @ Ty::Option(_)) => t,
                        _ => Ty::Option(Box::new(self.new_any(id.span))),
                    };
                }
                let n = p.name;
                let i = self.error(
                    id.span,
                    "E0202",
                    format!("`{n}` carries a value"),
                    "missing its value",
                );
                self.add(i, |d| d.help(format!("write `{n}(x)`")));
                Ty::Error
            }
            Some(Res::Local(l)) => self
                .locals
                .get(&l)
                .or_else(|| self.types.locals.get(&l))
                .cloned()
                .unwrap_or(Ty::Error),
            Some(Res::SelfValue) => self.self_ty.clone().unwrap_or(Ty::Error),
            Some(Res::Board) => self.board.clone().unwrap_or(Ty::Error),
            Some(Res::Def(d)) => match self.res.def(d).kind {
                DefKind::Const => match (self.types.consts.consts.get(&d), self.types.items.get(&d)) {
                    (Some((_, t)), _) => t.clone(),
                    (None, Some(ItemSig::Const(Some(t)))) => t.clone(),
                    _ => Ty::Error,
                },
                DefKind::Fn => self.fn_value(id.span, &id.name, d),
                DefKind::Trait => {
                    self.error(
                        id.span,
                        "E0201",
                        format!("`{}` is a trait, not a value", id.name),
                        "a trait",
                    );
                    Ty::Error
                }
                // A type used as a value. Its variants and associated
                // functions are handled where it's the base of `.`.
                DefKind::Struct | DefKind::Enum | DefKind::Packet | DefKind::TypeAlias => {
                    let i = self.error(
                        id.span,
                        "E0201",
                        format!("`{}` is a type, not a value", id.name),
                        "a type",
                    );
                    let name = id.name.clone();
                    self.add(i, |d| {
                        d.help(format!(
                            "build a value with `{name} {{ ... }}`, or name one of its variants or functions with `{name}.`"
                        ))
                    });
                    Ty::Error
                }
                // Not values, and nothing else will say so: without an
                // error here, the `Ty::Error` would hide every mistake that
                // uses it, and the program would reach code generation.
                kind @ (DefKind::System | DefKind::Device | DefKind::Board) => {
                    self.error(
                        id.span,
                        "E0201",
                        format!("`{}` is a {}, not a value", id.name, kind.describe()),
                        "not a value",
                    );
                    Ty::Error
                }
                _ => Ty::Error,
            },
            Some(Res::Module(_)) => {
                self.error(
                    id.span,
                    "E0201",
                    format!("`{}` is a module, not a value", id.name),
                    "a module",
                );
                Ty::Error
            }
            _ => Ty::Error,
        }
    }

    fn field(&mut self, span: Span, base: &Expr, name: &Ident, expected: Option<&Ty>) -> Ty {
        // `module.item` was resolved by the resolver.
        if self.res.get(self.file, name.span).is_some() {
            return self.name(name, None);
        }
        // `Mode.Nominal`, `Housekeeping.WIRE_SIZE`.
        if let Some(t) = self.named_type(self.target(base)) {
            let t = self.adopt(t, expected);
            if self.enum_variants(&t).is_some() {
                let prefix = self.text(base.span);
                return self.variant_value(span, &t, &prefix, name, None);
            }
            if let Ty::Adt(id, _) = t
                && self.res.def(id).kind == DefKind::Packet
                && matches!(name.name.as_str(), "WIRE_SIZE" | "DATA_SIZE")
            {
                return Ty::Int(IntTy::Size);
            }
            if t.is_error() {
                return Ty::Error;
            }
            let shown = self.show(&t);
            let i = self.error(
                name.span,
                "E0204",
                format!("`{shown}` has no constant `{}`", name.name),
                "unknown name",
            );
            let call = format!("{}.{}(...)", self.text(base.span), name.name);
            self.add(i, |d| d.help(format!("to call a function, write `{call}`")));
            return Ty::Error;
        }
        let bt = self.expr(base, None);
        let mut t = self.shallow(&bt);
        while let Ty::Ref { inner: x, .. } | Ty::Owned(x) | Ty::Box(x, _) | Ty::Slot(x, _) = t {
            t = self.shallow(&x);
        }
        let fields: Vec<(String, Ty, bool)> = match &t {
            Ty::Adt(id, args) => match self.types.items.get(id) {
                Some(ItemSig::Struct(fs)) => fs
                    .iter()
                    .map(|f| (f.name.clone(), f.ty.subst(args), f.is_pub))
                    .collect(),
                Some(ItemSig::Packet(fs)) => {
                    fs.iter().map(|f| (f.name.clone(), f.ty.clone(), true)).collect()
                }
                // Boards (`board.adc1`) come with systems.
                Some(ItemSig::Board(_)) => return Ty::Error,
                _ => {
                    let shown = self.show(&t);
                    self.error(
                        name.span,
                        "E0204",
                        format!("`{shown}` has no field `{}`", name.name),
                        "not a struct",
                    );
                    return Ty::Error;
                }
            },
            Ty::Tuple(ts) => {
                return match name.name.parse::<usize>().ok().and_then(|i| ts.get(i)) {
                    Some(t) => t.clone(),
                    None => {
                        let shown = self.show(&t);
                        self.error(
                            name.span,
                            "E0204",
                            format!("`{shown}` has no field `{}`", name.name),
                            "no such element",
                        );
                        Ty::Error
                    }
                };
            }
            Ty::Builtin(id) => return self.peripheral_field(*id, name),
            Ty::Channel { .. } => return self.endpoint(base, &t, name),
            Ty::Error => return Ty::Error,
            _ => {
                let shown = self.show(&t);
                let i = self.error(
                    name.span,
                    "E0204",
                    format!("`{shown}` has no field `{}`", name.name),
                    "no such field",
                );
                // In a trait's default body, only the trait's methods are
                // known.
                if matches!(&t, Ty::Param { name: p, .. } if p == "Self") {
                    let f = name.name.clone();
                    self.add(i, |d| {
                        d.help(format!(
                            "a default body can only call the trait's methods: declare one, such as `fn {f}(&self) -> ...`, and call `self.{f}()`"
                        ))
                    });
                }
                return Ty::Error;
            }
        };
        let Ty::Adt(owner, _) = t else { return Ty::Error };
        match fields.iter().find(|f| f.0 == name.name) {
            Some((_, ty, is_pub)) => {
                if !is_pub && self.res.def(owner).module != self.module {
                    let shown = self.res.def(owner).name.clone();
                    let i = self.error(
                        name.span,
                        "E0114",
                        format!("the field `{}` of `{shown}` is private", name.name),
                        "private field",
                    );
                    self.add(i, |d| {
                        d.note("fields without `pub` are only visible in their own module")
                    });
                }
                ty.clone()
            }
            None => {
                let shown = self.res.def(owner).name.clone();
                let names: Vec<String> = fields.iter().map(|f| f.0.clone()).collect();
                let i = self.error(
                    name.span,
                    "E0204",
                    format!("`{shown}` has no field `{}`", name.name),
                    "unknown field",
                );
                if !names.is_empty() {
                    let l = list(&names);
                    self.add(i, |d| d.note(format!("its fields are {l}")));
                }
                Ty::Error
            }
        }
    }

    /// What a callee or struct name refers to: `f`, or `module.f`.
    fn target(&self, e: &Expr) -> Option<Res> {
        match &strip(e).kind {
            ExprKind::Name(id) => self.res.get(self.file, id.span),
            ExprKind::Field { name, .. } => self.res.get(self.file, name.span),
            _ => None,
        }
    }

    /// `.Nominal` or `.Implausible(t)`: the enum comes from the context.
    fn dot_variant(&mut self, span: Span, name: &Ident, args: Option<&[Arg]>, expected: Option<&Ty>) -> Ty {
        let t = expected.map(|t| self.shallow(t));
        match t {
            Some(t) if self.enum_variants(&t).is_some() => self.variant_value(span, &t, "", name, args),
            Some(Ty::Error) => {
                for a in args.unwrap_or(&[]) {
                    self.expr(&a.value, None);
                }
                Ty::Error
            }
            _ => {
                let i = self.error(
                    span,
                    "E0201",
                    format!("the enum of `.{}` isn't known here", name.name),
                    "the type isn't known",
                );
                let n = name.name.clone();
                self.add(i, |d| d.help(format!("write the enum's name, as in `Mode.{n}`")));
                for a in args.unwrap_or(&[]) {
                    self.expr(&a.value, None);
                }
                Ty::Error
            }
        }
    }

    /// `e.await`: `e` is a call of an async function, `sleep(d)` or
    /// `ch.rx.recv()`, in an async function or task.
    fn await_(&mut self, span: Span, inner: &Expr, expected: Option<&Ty>) -> Ty {
        if self.par_depth > 0 {
            let i = self.error(span, "E1507", "a `par` body can't wait".into(), "waits here");
            self.add(i, |d| {
                d.note("the threads of a `par` run to the end without giving way")
                    .help("wait before or after `par`, and pass the threads what they need")
            });
        } else if !self.in_async {
            let i = self.error(
                span,
                "E0208",
                "`.await` can only be used in an async function or task".into(),
                "not in async code",
            );
            let help = if self.in_task {
                "declare the task with `async task`; an async task has no release and runs until its body ends"
            } else {
                "declare the function with `async fn`, and call it with `.await`"
            };
            self.add(i, |d| d.help(help));
        }
        let at = strip(inner).span;
        self.awaited = Some(at);
        let t = self.expr(inner, expected);
        if self.awaited.take() == Some(at) && !matches!(self.shallow(&t), Ty::Error) {
            let shown = self.show(&t);
            let i = self.error(
                at,
                "E0209",
                format!("a value of type `{shown}` can't be awaited"),
                "not an async call",
            );
            self.add(i, |d| {
                d.note("what can be awaited is a call of an `async fn`, `sleep(d)` and `ch.rx.recv()`")
            });
        }
        t
    }

    /// Whether the call at `span` is the operand of `.await`. A call that
    /// must be awaited and isn't is `E0209`.
    pub(super) fn awaited(&mut self, span: Span, what: &str) -> bool {
        if self.awaited == Some(span) {
            self.awaited = None;
            return true;
        }
        let i = self.error(span, "E0209", format!("{what} must be awaited"), "not awaited");
        self.add(i, |d| {
            d.help("write `.await` after the call, in an async function or task")
        });
        false
    }

    /// A call of user function `d` must be awaited if it's async.
    pub(super) fn async_call(&mut self, span: Span, d: DefId) {
        if matches!(self.types.items.get(&d), Some(ItemSig::Fn(s)) if s.is_async) {
            let name = self.res.def(d).name.clone();
            self.awaited(span, &format!("`{name}` is an async function, so a call of it"));
        }
    }

    fn call(&mut self, span: Span, callee: &Expr, args: &[Arg], expected: Option<&Ty>) -> Ty {
        // `(self.on_tick)(x)` calls a field's function, not a method.
        if matches!(callee.kind, ExprKind::Paren(_)) && !matches!(self.target(callee), Some(Res::Def(_))) {
            return self.call_value(span, callee, args);
        }
        match &strip(callee).kind {
            // `SensorFault.Implausible(t)`.
            ExprKind::Field { base, name } if self.res.get(self.file, name.span).is_none() => {
                if self.target(base).is_some() {
                    return self.method_call(span, base, name, args, expected);
                }
            }
            ExprKind::Variant(name) => return self.dot_variant(span, name, Some(args), expected),
            ExprKind::Name(id) => {
                if let Some(Res::Prelude(p)) = self.res.get(self.file, id.span)
                    && p.kind == PreludeKind::Value
                    && p.name != "None"
                {
                    return self.prelude_ctor(span, p.name, args, expected);
                }
            }
            _ => {}
        }
        match self.target(callee) {
            Some(Res::Def(d)) if self.res.def(d).kind == DefKind::Fn => {
                let Some(ItemSig::Fn(sig)) = self.types.items.get(&d) else {
                    return Ty::Error;
                };
                let name = self.res.def(d).name.clone();
                if sig.is_async {
                    self.awaited(span, &format!("`{name}` is an async function, so a call of it"));
                }
                let sig = sig.clone();
                let (params, ret) = self.instantiate(span, &name, &sig, None);
                self.arguments(span, &name, &params, args);
                ret
            }
            Some(Res::Prelude(p))
                if p.kind == PreludeKind::Fn && matches!(p.name, "js_event" | "io_event") =>
            {
                // `js_event(key)` and `io_event(key)`, in standard sources
                // (`web.dom`, `net.tcp`).
                self.awaited(span, &format!("`{}`", p.name));
                self.arguments(span, p.name, &[("key".into(), Ty::Int(IntTy::U32))], args);
                Ty::unit()
            }
            Some(Res::Prelude(p)) if p.kind == PreludeKind::Fn => {
                // `sleep(d)`.
                self.awaited(span, "`sleep`");
                self.arguments(
                    span,
                    p.name,
                    &[("d".into(), Ty::Quantity(units::QuantityKind::Duration))],
                    args,
                );
                Ty::unit()
            }
            Some(Res::Def(d)) if self.res.def(d).kind != DefKind::Enum => {
                let def = self.res.def(d);
                let (name, what) = (def.name.clone(), def.kind.describe());
                let i = self.error(
                    callee.span,
                    "E0201",
                    format!("`{name}` is not a function"),
                    &format!("this is a {what}"),
                );
                if matches!(def.kind, DefKind::Struct | DefKind::Packet) {
                    self.add(i, |d| {
                        d.help(format!("build it with `{name} {{ field: value, ... }}`"))
                    });
                }
                for a in args {
                    self.expr(&a.value, None);
                }
                Ty::Error
            }
            Some(Res::Local(l))
                if matches!(
                    self.locals
                        .get(&l)
                        .or_else(|| self.types.locals.get(&l))
                        .map(|t| self.shallow(t)),
                    Some(Ty::Fn { .. } | Ty::Ref { .. })
                ) =>
            {
                self.call_value(span, callee, args)
            }
            Some(Res::Local(l)) => {
                let name = self.res.local(l).name.clone();
                self.error(
                    callee.span,
                    "E0201",
                    format!("`{name}` is not a function"),
                    "this is a value",
                );
                for a in args {
                    self.expr(&a.value, None);
                }
                Ty::Error
            }
            // Variants (`Some(x)`, `Fault.X(y)`) and associated functions
            // come in later sittings.
            _ => {
                let t = self.expr(callee, None);
                if let Ty::Fn { .. } | Ty::Ref { .. } = self.shallow(&t) {
                    return self.call_with(span, callee, t, args);
                }
                for a in args {
                    self.expr(&a.value, None);
                }
                Ty::Error
            }
        }
    }

    /// Matches arguments to parameters: positional first, then named
    /// (SPEC 3.6).
    fn arguments(&mut self, span: Span, fname: &str, params: &[(String, Ty)], args: &[Arg]) {
        let mut slots: Vec<Option<&Expr>> = vec![None; params.len()];
        let mut next = 0;
        let names: Vec<String> = params.iter().map(|p| p.0.clone()).collect();
        for a in args {
            let slot = match &a.name {
                None => {
                    if next < params.len() {
                        next += 1;
                        Some(next - 1)
                    } else {
                        let n = params.len();
                        let i = self.error(
                            a.value.span,
                            "E0202",
                            format!(
                                "`{fname}` takes {n} argument{}, but more were given",
                                if n == 1 { "" } else { "s" }
                            ),
                            "unexpected argument",
                        );
                        if n > 0 {
                            let l = list(&names);
                            self.add(i, |d| d.note(format!("its parameters are {l}")));
                        }
                        None
                    }
                }
                Some(n) => match params.iter().position(|p| p.0 == n.name) {
                    None => {
                        let i = self.error(
                            n.span,
                            "E0202",
                            format!("`{fname}` has no parameter named `{}`", n.name),
                            "unknown parameter",
                        );
                        if !names.is_empty() {
                            let l = list(&names);
                            self.add(i, |d| d.note(format!("its parameters are {l}")));
                        }
                        None
                    }
                    Some(p) if slots[p].is_some() => {
                        self.error(
                            n.span,
                            "E0202",
                            format!("the argument `{}` is given twice", n.name),
                            "given again",
                        );
                        None
                    }
                    Some(p) => Some(p),
                },
            };
            match slot {
                Some(p) => slots[p] = Some(&a.value),
                None => {
                    self.expr(&a.value, None);
                }
            }
        }
        let mut missing = Vec::new();
        // Closures go last, so the other arguments can decide their
        // parameters' types first (`apply(|x| x + 1, 5)`).
        for closures in [false, true] {
            for (p, slot) in slots.iter().enumerate() {
                let want = &params[p].1;
                match slot {
                    Some(v) if matches!(strip(v).kind, ExprKind::Closure(_)) == closures => {
                        let t = self.expr(v, Some(want));
                        self.coerce(v, &t, want);
                    }
                    Some(_) => {}
                    None if !closures => missing.push(params[p].0.clone()),
                    None => {}
                }
            }
        }
        if !missing.is_empty() {
            let s = if missing.len() == 1 { "" } else { "s" };
            let l = list(&missing);
            self.error(
                span,
                "E0202",
                format!("missing argument{s} {l} in the call to `{fname}`"),
                &format!("needs {l}"),
            );
        }
    }

    /// A function named as a value: `apply(double, 3)` (SPEC F.9).
    fn fn_value(&mut self, span: Span, name: &str, d: DefId) -> Ty {
        let Some(ItemSig::Fn(sig)) = self.types.items.get(&d) else {
            return Ty::Error;
        };
        let why = if sig.is_async {
            Some("an async function")
        } else if !sig.generics.is_empty() {
            Some("a generic function")
        } else if sig.self_param.is_some() {
            Some("a method")
        } else {
            None
        };
        if let Some(why) = why {
            let i = self.error(
                span,
                "E0190",
                format!("`{name}` is {why}, so it can't be used as a value"),
                "used as a value",
            );
            let name = name.to_string();
            self.add(i, |d| d.help(format!("call it in a closure: `|x| {name}(x)`")));
            return Ty::Error;
        }
        Ty::Fn {
            params: sig.params.iter().map(|(_, t)| t.clone()).collect(),
            ret: Box::new(sig.ret.clone()),
        }
    }

    /// A call of a function value or a closure: `f(x)` with `f: &fn(T) -> U`.
    fn call_value(&mut self, span: Span, callee: &Expr, args: &[Arg]) -> Ty {
        let t = self.expr(callee, None);
        self.call_with(span, callee, t, args)
    }

    /// A call of `callee`, of type `t`.
    fn call_with(&mut self, span: Span, callee: &Expr, t: Ty, args: &[Arg]) -> Ty {
        let f = match self.shallow(&t) {
            Ty::Ref {
                mutable: false,
                inner,
            } => self.shallow(&inner),
            t => t,
        };
        let Ty::Fn { params, ret } = f else {
            if !t.is_error() {
                let shown = self.show(&t);
                self.error(
                    callee.span,
                    "E0201",
                    format!("`{}` is not a function", self.text(callee.span)),
                    &format!("this is a `{shown}`"),
                );
            }
            for a in args {
                self.expr(&a.value, None);
            }
            return Ty::Error;
        };
        if let Some(a) = args.iter().find_map(|a| a.name.as_ref()) {
            self.error(
                a.span,
                "E0202",
                "a function value takes its arguments by position".into(),
                "named argument",
            );
        }
        let name = self.text(callee.span);
        if params.len() != args.len() {
            let n = params.len();
            let shown = self.show(&t);
            self.error(
                span,
                "E0202",
                format!(
                    "`{name}` takes {n} argument{}, but {} {} given",
                    if n == 1 { "" } else { "s" },
                    args.len(),
                    if args.len() == 1 { "was" } else { "were" }
                ),
                &format!("`{name}` is `{shown}`"),
            );
            for a in args {
                self.expr(&a.value, None);
            }
            return *ret;
        }
        let params: Vec<(String, Ty)> = params
            .into_iter()
            .enumerate()
            .map(|(i, t)| (format!("{}", i + 1), t))
            .collect();
        self.arguments(span, &name, &params, args);
        *ret
    }

    /// `|a, b| body` (SPEC F.9). Parameters take their types from their
    /// annotations or from the expected function type; the body is checked
    /// like a function's. A closure that uses a variable from around it
    /// borrows it, and has type `&fn(...)`; one that doesn't is a `fn`.
    fn closure(&mut self, span: Span, c: &Closure, expected: Option<&Ty>) -> Ty {
        let want = match expected.map(|t| self.shallow(t)) {
            Some(Ty::Fn { params, ret }) => Some((params, *ret)),
            Some(Ty::Ref {
                mutable: false,
                inner,
            }) => match self.shallow(&inner) {
                Ty::Fn { params, ret } => Some((params, *ret)),
                _ => None,
            },
            _ => None,
        };
        let arity = matches!(&want, Some((ps, _)) if ps.len() != c.params.len());
        if let Some((ps, _)) = &want
            && ps.len() != c.params.len()
        {
            let shown = self.show(expected.unwrap_or(&Ty::Error));
            let n = ps.len();
            self.error(
                span,
                "E0202",
                format!(
                    "this closure takes {} parameter{}, but `{shown}` takes {n}",
                    c.params.len(),
                    if c.params.len() == 1 { "" } else { "s" }
                ),
                &format!("expected {n}"),
            );
        }
        let mut params = Vec::new();
        for (i, p) in c.params.iter().enumerate() {
            let written =
                p.ty.as_ref()
                    .and_then(|t| self.types.written.get(&key(self.file, t.span)).cloned());
            let from = want.as_ref().and_then(|(ps, _)| ps.get(i).cloned());
            let t = match (written, from) {
                (Some(w), Some(f)) => {
                    if !self.unify(&w, &f) {
                        let (ws, fs) = (self.show(&w), self.show(&f));
                        self.error(
                            p.ty.as_ref().map_or(p.name.span, |t| t.span),
                            "E0201",
                            format!("this parameter is `{ws}`, but the function type wants `{fs}`"),
                            &format!("expected `{fs}`"),
                        );
                    }
                    w
                }
                (Some(w), None) => w,
                (None, Some(f)) => f,
                (None, None) if want.is_some() => Ty::Error,
                (None, None) => {
                    let t = self.new_any(p.name.span);
                    if let Ty::Var(v, _) = t {
                        self.vars[v as usize].closure_param = Some(p.name.name.clone());
                    }
                    t
                }
            };
            if let Some(Res::Local(l)) = self.res.get(self.file, p.name.span) {
                self.locals.insert(l, t.clone());
            }
            params.push(t);
        }
        let written_ret = c
            .ret
            .as_ref()
            .and_then(|t| self.types.written.get(&key(self.file, t.span)).cloned());
        let ret = match (written_ret, want.map(|(_, r)| r)) {
            (Some(w), Some(r)) => {
                self.unify(&w, &r);
                w
            }
            (Some(w), None) => w,
            (None, Some(r)) => r,
            (None, None) => self.new_any(c.body.span),
        };
        // The body is a function of its own: `return` leaves it, and it
        // can't `break` out of a loop around it or `.await`.
        let old_ret = std::mem::replace(&mut self.ret, ret.clone());
        let old_loops = std::mem::take(&mut self.loops);
        let old_async = std::mem::replace(&mut self.in_async, false);
        let old_par = std::mem::replace(&mut self.par_depth, 0);
        if self.shallow(&ret) == Ty::unit() {
            self.expr_with(&c.body, None, false);
        } else {
            let t = self.expr(&c.body, Some(&ret));
            let body = match &c.body.kind {
                ExprKind::Block(b) => tail(b),
                _ => Some(&c.body),
            };
            match body {
                Some(e) => self.coerce(e, &t, &ret),
                None => {
                    if !matches!(self.shallow(&t), Ty::Never | Ty::Error) && !self.unify(&t, &ret) {
                        self.mismatch(&c.body, &t, &ret);
                    }
                }
            }
        }
        self.ret = old_ret;
        self.loops = old_loops;
        self.in_async = old_async;
        self.par_depth = old_par;
        if arity {
            return Ty::Error;
        }
        let f = Ty::Fn {
            params,
            ret: Box::new(ret),
        };
        if crate::closure_captures(self.res, self.file, span, &c.body).is_empty() {
            f
        } else {
            Ty::Ref {
                mutable: false,
                inner: Box::new(f),
            }
        }
    }

    fn struct_lit(&mut self, ty: &Expr, inits: &[FieldInit], expected: Option<&Ty>) -> Ty {
        let id = match self.target(ty) {
            Some(Res::Def(d) | Res::SelfType(d)) => Some(d),
            _ => None,
        };
        // A generic struct's type arguments come from its fields' values.
        let args = match id.map(|d| {
            let t = self.adopt(Ty::Adt(d, Vec::new()), expected);
            self.fresh_args(t, ty.span)
        }) {
            Some(Ty::Adt(_, args)) => args,
            _ => Vec::new(),
        };
        let fields: Option<Vec<(String, Ty, bool)>> = id.and_then(|d| match self.types.items.get(&d) {
            Some(ItemSig::Struct(fs)) => Some(
                fs.iter()
                    .map(|f| (f.name.clone(), f.ty.subst(&args), f.is_pub))
                    .collect(),
            ),
            Some(ItemSig::Packet(fs)) => {
                Some(fs.iter().map(|f| (f.name.clone(), f.ty.clone(), true)).collect())
            }
            _ => None,
        });
        let value = |f: &FieldInit| match &f.value {
            Some(v) => v.clone(),
            // `Reading { temp }` uses the local `temp`.
            None => Expr {
                kind: ExprKind::Name(f.name.clone()),
                span: f.name.span,
            },
        };
        let (Some(id), Some(fields)) = (id, fields) else {
            if let Some(d) = id {
                let def = self.res.def(d);
                let (name, what) = (def.name.clone(), def.kind.describe());
                self.error(
                    ty.span,
                    "E0201",
                    format!("`{name}` is not a struct"),
                    &format!("this is a {what}"),
                );
            }
            for f in inits {
                self.expr(&value(f), None);
            }
            return Ty::Error;
        };
        let sname = self.res.def(id).name.clone();
        let foreign = self.res.def(id).module != self.module;
        let mut given: HashMap<&str, Span> = HashMap::new();
        for f in inits {
            let v = value(f);
            let Some((_, fty, is_pub)) = fields.iter().find(|x| x.0 == f.name.name) else {
                let names: Vec<String> = fields.iter().map(|x| x.0.clone()).collect();
                let i = self.error(
                    f.name.span,
                    "E0202",
                    format!("`{sname}` has no field `{}`", f.name.name),
                    "unknown field",
                );
                let l = list(&names);
                self.add(i, |d| d.note(format!("its fields are {l}")));
                self.expr(&v, None);
                continue;
            };
            if let Some(&first) = given.get(f.name.name.as_str()) {
                let i = self.error(
                    f.name.span,
                    "E0202",
                    format!("the field `{}` is given twice", f.name.name),
                    "given again",
                );
                self.secondary(i, first, "first given here".into());
                self.expr(&v, None);
                continue;
            }
            given.insert(&f.name.name, f.name.span);
            if !is_pub && foreign {
                self.error(
                    f.name.span,
                    "E0114",
                    format!("the field `{}` of `{sname}` is private", f.name.name),
                    "private field",
                );
            }
            let t = self.expr(&v, Some(fty));
            self.coerce(&v, &t, fty);
        }
        let missing: Vec<String> = fields
            .iter()
            .filter(|x| !given.contains_key(x.0.as_str()))
            .map(|x| x.0.clone())
            .collect();
        if !missing.is_empty() {
            let s = if missing.len() == 1 { "" } else { "s" };
            let l = list(&missing);
            self.error(
                ty.span,
                "E0202",
                format!("missing field{s} {l} in `{sname}`"),
                &format!("needs {l}"),
            );
        }
        Ty::Adt(id, args)
    }

    fn index(&mut self, base: &Expr, index: &Expr) -> Ty {
        let bt = self.expr(base, None);
        let mut t = self.shallow(&bt);
        while let Ty::Ref { inner: x, .. } | Ty::Owned(x) | Ty::Box(x, _) | Ty::Slot(x, _) = t {
            t = self.shallow(&x);
        }
        let is_list = matches!(t, Ty::List(..));
        let elem = match t {
            Ty::Array(e, _) | Ty::Slice(e) | Ty::List(e, _) => Some(*e),
            Ty::Error => None,
            other => {
                let shown = self.show(&other);
                let i = self.error(
                    base.span,
                    "E0201",
                    format!("`{shown}` can't be indexed"),
                    &format!("this is `{shown}`"),
                );
                self.add(i, |d| d.note("indexing works on arrays, slices and lists"));
                None
            }
        };
        let size = Ty::Int(IntTy::Size);
        let slice = if let ExprKind::Range { lo, hi, .. } = &index.kind {
            for x in lo.iter().chain(hi) {
                let t = self.expr(x, Some(&size));
                self.coerce(x, &t, &size);
            }
            true
        } else {
            let t = self.expr(index, Some(&size));
            self.coerce(index, &t, &size);
            false
        };
        match elem {
            Some(_) if slice && is_list => {
                let i = self.error(
                    index.span,
                    "E0190",
                    "slicing a list is not supported yet".into(),
                    "a range",
                );
                self.add(i, |d| d.help("index one element at a time: `list[i]`"));
                Ty::Error
            }
            Some(e) if slice => Ty::Slice(Box::new(e)),
            Some(e) => e,
            None => Ty::Error,
        }
    }

    fn unary(&mut self, span: Span, op: UnOp, x: &Expr, expected: Option<&Ty>) -> Ty {
        if op == UnOp::Neg
            && let ExprKind::Number(n) = x.kind
        {
            let t = self.literal(x.span, n, true, expected);
            self.exprs.insert(key(self.file, x.span), t.clone());
            if let Ty::Int(i) = self.shallow(&t)
                && !i.signed()
            {
                self.error(
                    span,
                    "E0201",
                    format!("an unsigned `{}` can't be negative", i.name()),
                    "negative",
                );
            }
            return t;
        }
        let t = self.expr(x, if op == UnOp::Deref { None } else { expected });
        let s = ops::base(&self.shallow(&t));
        let bad = |this: &mut Self, what: &str| {
            let shown = this.show(&s);
            this.error(
                span,
                "E0201",
                format!("`{}` {what}, found `{shown}`", op.as_str()),
                &format!("this is `{shown}`"),
            );
            Ty::Error
        };
        match (op, &s) {
            (_, Ty::Error) => Ty::Error,
            (UnOp::Neg, Ty::Int(i)) if !i.signed() => {
                let shown = self.show(&s);
                self.error(
                    span,
                    "E0201",
                    format!("an unsigned `{shown}` can't be negated"),
                    "unsigned",
                );
                Ty::Error
            }
            (UnOp::Neg, Ty::Int(_) | Ty::Float(_) | Ty::Quantity(_) | Ty::Var(..)) => s,
            (UnOp::Neg, Ty::Param { .. }) => {
                bad(self, "needs a signed number or a quantity");
                let i = self.diags.len() - 1;
                self.add(i, |d| {
                    d.note("`Numeric` doesn't give `-x`: unsigned integers are `Numeric` too")
                });
                Ty::Error
            }
            (UnOp::Neg, _) => bad(self, "needs a signed number or a quantity"),
            (UnOp::Not, Ty::Bool) => Ty::Bool,
            (UnOp::Not, _) => bad(self, "needs a `Bool`"),
            (UnOp::BitNot, Ty::Int(_) | Ty::Var(_, VarKind::Int)) => s,
            (UnOp::BitNot, _) => bad(self, "needs an integer"),
            (
                UnOp::Deref,
                Ty::Ref { inner, .. } | Ty::Owned(inner) | Ty::Box(inner, _) | Ty::Slot(inner, _),
            ) => inner.as_ref().clone(),
            (UnOp::Deref, _) => bad(self, "needs a borrow"),
        }
    }

    fn binary(&mut self, op: BinOp, lhs: &Expr, rhs: &Expr, expected: Option<&Ty>) -> Ty {
        let halving = self.halving.take();
        if matches!(op, BinOp::And | BinOp::Or) {
            let l = self.expr(lhs, Some(&Ty::Bool));
            let r = self.expr(rhs, Some(&Ty::Bool));
            self.operate(op, lhs, rhs, &l, &r, None);
            return Ty::Bool;
        }
        let shift = matches!(op, BinOp::Shl | BinOp::Shr);
        let operand_expected = if op.is_comparison() { None } else { expected };
        if op == BinOp::Div
            && let ExprKind::Binary { op: BinOp::Add, .. } = strip(lhs).kind
        {
            self.halving = Some(self.text(rhs.span));
        }
        let (l, r) = if literal_like(lhs) && !literal_like(rhs) && !shift {
            let r = self.expr(rhs, operand_expected);
            let l = self.expr(lhs, Some(&r));
            (l, r)
        } else {
            let l = self.expr(lhs, operand_expected);
            self.halving = None;
            let r = self.expr(rhs, if shift { None } else { Some(&l) });
            (l, r)
        };
        self.halving = None;
        let t = self.operate(op, lhs, rhs, &l, &r, halving.as_deref());
        if matches!(op, BinOp::Eq | BinOp::Ne) && t == Ty::Bool {
            let at = ops::op_span(&self.program.file(self.file).source, op, lhs.span, rhs.span);
            let at = Span::new(at.lo as usize, at.lo as usize + op.as_str().len());
            self.require(at, &l, Trait::Eq, &format!("`{}` needs", op.as_str()));
        }
        t
    }

    /// Reports a type that doesn't support a derive a use needs (SPEC
    /// 5.6): `==` needs `Eq`, `{x:?}` needs `Debug`, `get` needs `Copy`.
    /// `what` starts the message, as in "`==` needs".
    fn require(&mut self, at: Span, t: &Ty, tr: Trait, what: &str) -> bool {
        let t = self.resolve(t);
        if self.supports(&t, tr) {
            return true;
        }
        let (shown, n) = (self.show(&t), tr.name());
        let i = self.error(
            at,
            "E0201",
            format!("{what} `{shown}` to be `{n}`"),
            &format!("`{shown}` is not `{n}`"),
        );
        match t {
            // `&dyn Shape`, `Box<dyn Shape, in h>` (SPEC F.12, F.13).
            Ty::Ref { ref inner, .. } | Ty::Box(ref inner, _) | Ty::Slot(ref inner, _)
                if matches!(**inner, Ty::Dyn(_)) =>
            {
                let Ty::Dyn(tr_) = **inner else { unreachable!() };
                let name = self.res.def(tr_).name.clone();
                self.add(i, |d| {
                    d.note(format!(
                        "a `dyn {name}` could hold any type that implements `{name}`, so it supports only `{name}`'s methods"
                    ))
                });
            }
            Ty::Adt(id, _) if tr == Trait::Default => {
                let name = self.res.def(id).name.clone();
                self.add(i, |d| {
                    d.help(format!(
                        "add `@derive(Default)` to `{name}`, or write `impl Default for {name} {{ fn default() -> {name} {{ ... }} }}`"
                    ))
                });
            }
            Ty::Adt(id, _) => {
                let name = self.res.def(id).name.clone();
                self.add(i, |d| d.help(format!("add `@derive({n})` to `{name}`")));
            }
            Ty::Tuple(_)
            | Ty::Array(..)
            | Ty::Slice(_)
            | Ty::Option(_)
            | Ty::Result(..)
            | Ty::Full(_)
            | Ty::OutOfMemory(_)
            | Ty::List(..)
            | Ty::Text(_)
            | Ty::Map(..)
            | Ty::Vec(..)
            | Ty::Ring(..)
            | Ty::Owned(_)
            | Ty::Box(..)
            | Ty::Ref { .. } => match self.unbounded(&t, tr) {
                Some(p) => self.add(i, |d| d.help(add_bound(&p, n))),
                None => self.add(i, |d| d.note(format!("every part of `{shown}` must be `{n}`"))),
            },
            Ty::Param { name, .. } => self.add(i, |d| d.help(add_bound(&name, n))),
            _ => self.add(i, |d| d.note(format!("`{shown}` is never `{n}`"))),
        }
        false
    }

    /// A type parameter in `t` whose bounds don't give `tr`, by name.
    fn unbounded(&self, t: &Ty, tr: Trait) -> Option<String> {
        match t {
            Ty::Param { name, .. } => (!self.supports(t, tr)).then(|| name.clone()),
            Ty::Tuple(ts) | Ty::Adt(_, ts) => ts.iter().find_map(|t| self.unbounded(t, tr)),
            Ty::Result(a, b) => self.unbounded(a, tr).or_else(|| self.unbounded(b, tr)),
            Ty::Array(t, _)
            | Ty::Slice(t)
            | Ty::Ref { inner: t, .. }
            | Ty::Option(t)
            | Ty::Full(t)
            | Ty::OutOfMemory(t)
            | Ty::Vec(t, _)
            | Ty::Ring(t, _)
            | Ty::Owned(t)
            | Ty::Box(t, _) => self.unbounded(t, tr),
            _ => None,
        }
    }

    /// Decides the associated types whose type argument is known: from its
    /// `impl`, or for one of this function's type parameters, its own
    /// hidden parameter.
    fn settle(&mut self) {
        loop {
            let mut progress = false;
            for p in std::mem::take(&mut self.projections) {
                let base = self.resolve(&p.base);
                let found = match &base {
                    Ty::Var(..) => {
                        self.projections.push(p);
                        continue;
                    }
                    _ if p.arg.is_some() => {
                        let k = p.arg.unwrap_or(0);
                        self.trait_args_of(&base, p.trait_)
                            .and_then(|a| a.get(k).cloned())
                    }
                    Ty::Adt(id, args) => {
                        crate::traits::project(self.res, self.types, *id, args, p.trait_, &p.name)
                    }
                    Ty::Param { index, name } => self
                        .assoc
                        .iter()
                        .position(|a| a.param == *index && a.trait_ == p.trait_ && a.name == p.name)
                        .map(|k| Ty::Param {
                            index: (self.assoc_start + k) as u32,
                            name: format!("{name}.{}", p.name),
                        }),
                    _ => None,
                };
                // A type without the `impl` is `E0212`, from its bound.
                if let Some(t) = found {
                    self.unify(&p.out, &t);
                    progress = true;
                }
            }
            if !progress {
                return;
            }
        }
    }

    /// [`supports_in`] with the bounds of the function being checked.
    pub(super) fn supports(&self, t: &Ty, tr: Trait) -> bool {
        supports_in(self.types, self.res, &self.bounds, t, tr)
    }

    /// The type of `l op r`, reporting operators that don't apply.
    fn operate(&mut self, op: BinOp, lhs: &Expr, rhs: &Expr, l: &Ty, r: &Ty, halving: Option<&str>) -> Ty {
        let (mut lt, mut rt) = (self.shallow(l), self.shallow(r));
        let compare = op.is_comparison();
        if matches!(lt, Ty::Error | Ty::Never) || matches!(rt, Ty::Error | Ty::Never) {
            return if compare { Ty::Bool } else { Ty::Error };
        }
        let shift = matches!(op, BinOp::Shl | BinOp::Shr);
        // Settle inference variables against the other side.
        match (&lt, &rt) {
            (Ty::Var(..), Ty::Var(..)) if !shift => {
                self.unify(&lt, &rt);
                return if compare { Ty::Bool } else { self.shallow(&lt) };
            }
            (Ty::Var(v, _), Ty::Quantity(_)) | (Ty::Quantity(_), Ty::Var(v, _))
                if matches!(op, BinOp::Mul | BinOp::Div) =>
            {
                self.bind(*v, &Ty::Float(FloatTy::F32));
            }
            (Ty::Var(..), Ty::Int(_) | Ty::Var(..)) if shift => return lt,
            (Ty::Var(..), other) | (other, Ty::Var(..)) if !shift => {
                let other = ops::base(other);
                let var = if matches!(lt, Ty::Var(..)) {
                    lt.clone()
                } else {
                    rt.clone()
                };
                self.unify(&var, &other);
            }
            _ => {}
        }
        self.default_var(&lt);
        self.default_var(&rt);
        // Generic types' arguments can be variables: `Cell { value: 3 }`
        // and a `Cell<UInt8>` are the same type once unified.
        if let (Ty::Adt(..), Ty::Adt(..)) = (&lt, &rt) {
            self.unify(&lt, &rt);
        }
        (lt, rt) = (self.resolve(&lt), self.resolve(&rt));
        // A type parameter's operators come from its bounds: `T: Ord`
        // compares, `T: Numeric` does arithmetic (SPEC F.7).
        if matches!(lt, Ty::Param { .. }) && lt == rt {
            let tr = match op {
                BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => Some(Trait::Ord),
                BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => Some(Trait::Numeric),
                _ => None,
            };
            if let Some(tr) = tr {
                let source = &self.program.file(self.file).source;
                let at = ops::op_span(source, op, lhs.span, rhs.span);
                let at = Span::new(at.lo as usize, at.lo as usize + op.as_str().len());
                let ok = self.require(at, &lt, tr, &format!("`{}` needs", op.as_str()));
                return if compare {
                    Ty::Bool
                } else if ok {
                    lt
                } else {
                    Ty::Error
                };
            }
        }
        match ops::binary(op, &lt, &rt) {
            Ok(t) => t,
            Err(err) => {
                let (ls, rs) = (self.show(&lt), self.show(&rt));
                let source = &self.program.file(self.file).source;
                let at = ops::op_span(source, op, lhs.span, rhs.span);
                let d = ops::report(
                    source,
                    op,
                    at,
                    Side {
                        span: lhs.span,
                        ty: &ls,
                    },
                    Side {
                        span: rhs.span,
                        ty: &rs,
                    },
                    &err,
                    halving,
                );
                // `x + 1` in generic code: a literal is a number, not a `T`.
                let param = [&lt, &rt].into_iter().find_map(|t| match t {
                    Ty::Param { name, .. } => Some(name.clone()),
                    _ => None,
                });
                let d = match param {
                    Some(p) if [&lt, &rt].iter().any(|t| matches!(t, Ty::Int(_) | Ty::Float(_))) => d.help(format!(
                        "a number written in the code isn't a `{p}`: pass the value in as a `{p}` parameter"
                    )),
                    _ => d,
                };
                self.diags.push(d);
                if compare { Ty::Bool } else { Ty::Error }
            }
        }
    }

    /// Settles a variable now, as its default, when nothing else will.
    fn default_var(&mut self, t: &Ty) {
        if let Ty::Var(v, kind) = self.shallow(t) {
            let d = match kind {
                VarKind::Int => Ty::Int(IntTy::I32),
                VarKind::Float => Ty::Float(FloatTy::F32),
                // Nothing to default to; `finish` reports it if it stays open.
                VarKind::Any => return,
            };
            self.bind(v, &d);
        }
    }

    fn cast(&mut self, span: Span, x: &Expr, ty: &Type) -> Ty {
        let Some(target) = self.types.written.get(&key(self.file, ty.span)).cloned() else {
            self.expr(x, None);
            return Ty::Error;
        };
        let st = self.expr(x, None);
        // `as` doesn't constrain its operand, so an open literal type takes
        // its default (`Int`, `Float`) now, as SPEC 5.1 says.
        self.default_var(&st);
        let s = self.shallow(&st);
        if matches!(s, Ty::Error | Ty::Never) || target.is_error() || s == target {
            return target;
        }
        let (from, to) = (self.show(&s), self.show(&target));
        let lossy = |this: &mut Self, help: Option<String>| {
            let i = this.error(
                span,
                "E0205",
                format!("`{from}` can't be converted to `{to}` with `as`"),
                "this conversion could lose the value",
            );
            if let Some(h) = help {
                this.add(i, |d| d.help(h));
            }
        };
        let int_source = matches!(s, Ty::Int(_) | Ty::Range { .. } | Ty::Var(_, VarKind::Int));
        match &target {
            // A character's code, which is at most `0x10FFFF`: every
            // integer type of 32 bits or more except `Int32`'s negatives
            // holds it.
            Ty::Int(t) if matches!(s, Ty::Char) => {
                let (lo, hi) = int_range(*t);
                if lo > 0 || hi < 0x10FFFF {
                    lossy(
                        self,
                        Some(format!(
                            "a `Char` is up to `0x10FFFF`; convert to `UInt32`, then use `{to}.try_from(x)`"
                        )),
                    );
                }
            }
            Ty::Int(t) if int_source => {
                let (lo, hi) = int_range(*t);
                match self.interval(x, &s) {
                    Some((a, b)) if a >= lo && b <= hi => {}
                    Some((a, b)) if matches!(s, Ty::Var(..)) && a == b => {
                        lossy(self, Some(format!("{a} doesn't fit `{to}`")));
                    }
                    _ => lossy(
                        self,
                        Some(format!("use `{to}.try_from(x)` to convert with a check")),
                    ),
                }
            }
            Ty::Range { .. } if int_source => self.coerce(x, &s, &target),
            Ty::Float(f) if int_source => {
                let limit: i128 = if *f == FloatTy::F32 { 1 << 24 } else { 1 << 53 };
                match self.interval(x, &s) {
                    Some((a, b)) if a.abs() <= limit && b.abs() <= limit => {}
                    _ => lossy(self, None),
                }
            }
            Ty::Float(f) if matches!(s, Ty::Float(_) | Ty::Var(_, VarKind::Float)) => {
                if s == Ty::Float(FloatTy::F64) && *f == FloatTy::F32 {
                    lossy(self, None);
                }
            }
            Ty::Int(t) if matches!(s, Ty::Float(_) | Ty::Var(_, VarKind::Float)) => {
                lossy(self, Some(ops::rounding_help(*t)));
                let last = self.diags.len() - 1;
                self.add(last, |d| d.note(ops::ROUNDING_SATURATES));
            }
            _ => lossy(self, None),
        }
        target
    }

    fn cond(&mut self, cond: &Cond) {
        match cond {
            Cond::Expr(c) => {
                let t = self.expr(c, Some(&Ty::Bool));
                self.coerce(c, &t, &Ty::Bool);
            }
            Cond::Let { pat, value } => {
                let t = self.expr(value, None);
                self.pat(pat, &t, None);
            }
        }
    }

    fn if_expr(
        &mut self,
        cond: &Cond,
        then: &Block,
        else_: Option<&Expr>,
        expected: Option<&Ty>,
        used: bool,
    ) -> Ty {
        self.cond(cond);
        let tt = self.block(then, expected, used);
        let Some(x) = else_ else {
            return Ty::unit();
        };
        let et = self.expr_with(x, expected, used);
        let (ts, es) = (self.shallow(&tt), self.shallow(&et));
        if ts == Ty::Never {
            return et;
        }
        if es == Ty::Never {
            return tt;
        }
        if !used {
            return Ty::unit();
        }
        if let Some(want) = expected {
            // Each branch is checked against the expected type where its
            // value is: the function body or `let` reports the rest.
            return if self.unify(&tt, &et) { tt } else { want.clone() };
        }
        if self.unify(&tt, &et) {
            return tt;
        }
        let (a, b) = (self.show(&tt), self.show(&et));
        let at = else_tail(x).map_or(x.span, |e| e.span);
        let i = self.error(
            at,
            "E0201",
            format!("`if` and `else` have different types: `{a}` and `{b}`"),
            &format!("this is `{b}`"),
        );
        if let Some(t) = tail(then) {
            self.secondary(i, t.span, format!("this is `{a}`"));
        }
        Ty::Error
    }

    /// `E1506`: `what` would leave a `par` body, whose threads must all end
    /// where it ends.
    fn left_par(&mut self, span: Span, what: &str) {
        let i = self.error(
            span,
            "E1506",
            format!("{what} can't leave a `par` body"),
            "would leave it here",
        );
        self.add(i, |d| {
            d.note("the threads of a `par` all run to the end of it, and it ends when they have")
                .help("set a variable the code after `par` looks at instead")
        });
    }

    /// What `par for` can go over (SPEC E.16): a range, or a borrowed
    /// array or slice.
    fn par_iter(&mut self, iter: &Expr) {
        if matches!(iter.kind, ExprKind::Range { .. }) {
            return;
        }
        let Some(t) = self.exprs.get(&key(self.file, iter.span)).cloned() else {
            return;
        };
        let ok = match self.shallow(&t) {
            Ty::Error => true,
            Ty::Ref { inner, .. } => matches!(self.shallow(&inner), Ty::Array(..) | Ty::Slice(_) | Ty::Error),
            _ => false,
        };
        if !ok {
            let shown = self.show(&t);
            let i = self.error(
                iter.span,
                "E0201",
                format!("`par for` can't go over `{shown}`"),
                "not a range, or a borrowed array or slice",
            );
            self.add(i, |d| {
                d.help("go over a range, or borrow an array or slice: `&xs` or `&var xs`")
            });
        }
    }

    /// `E1203`: `par` or `thread.scope` (`what`) outside a native program
    /// (SPEC E.16, F.11).
    fn par_profile(&mut self, span: Span, what: &str) {
        let Some(p) = crate::attrs::program_profile(self.program) else {
            return;
        };
        if p == crate::attrs::Profile::Native {
            return;
        }
        let span = Span::new(span.lo as usize, span.lo as usize + what.len());
        let i = self.error(
            span,
            "E1203",
            format!(
                "`{what}` is for native programs, but the program's profile is `{}`",
                p.name()
            ),
            "threads need an operating system",
        );
        self.add(i, |d| d.help("use `@profile(native)` on the system"));
    }

    /// `E1501`: a `par` body that uses a value declared outside it that
    /// several threads can't use at once (one that isn't `Share`).
    fn par_shares(&mut self, body: &Block, start: u32) {
        let mut names = Names(Vec::new());
        aether_syntax::visit::Visitor::visit_block(&mut names, body);
        self.shared_names(names.0, start, "the threads of `par`", "`par`");
    }

    /// `E1501` for a spawned thread's closure (SPEC F.11): `who` names the
    /// threads, and `start` is where what they copy is declared from.
    fn par_shares_in(&mut self, body: &Expr, start: u32, who: &str) {
        let mut names = Names(Vec::new());
        aether_syntax::visit::Visitor::visit_expr(&mut names, body);
        self.shared_names(names.0, start, who, "`thread.scope`");
    }

    fn shared_names(&mut self, names: Vec<Ident>, start: u32, who: &str, around: &str) {
        let mut said: Vec<LocalId> = Vec::new();
        for id in names {
            let Some(Res::Local(l)) = self.res.get(self.file, id.span) else {
                continue;
            };
            let local = self.res.local(l);
            // Channels, pools, heaps and peripherals are always outside.
            let inside =
                matches!(local.kind, LocalKind::Binding { .. } | LocalKind::Param) && local.span.lo >= start;
            if inside || said.contains(&l) {
                continue;
            }
            let what = match local.kind {
                LocalKind::Channel => Some("a channel"),
                LocalKind::Pool => Some("a pool"),
                LocalKind::Heap => Some("a heap"),
                LocalKind::Owns => Some("a peripheral the task owns"),
                _ => {
                    let t = self.locals.get(&l).or_else(|| self.types.locals.get(&l)).cloned();
                    t.and_then(|t| self.not_share(&t))
                }
            };
            let Some(what) = what else { continue };
            said.push(l);
            let i = self.error(
                id.span,
                "E1501",
                format!("`{}` can't be used from {who}", id.name),
                &format!("{what}, which isn't `Share`"),
            );
            let help = format!("use it before or after {around}");
            self.add(i, |d| {
                d.note("`Share` values can be used from several threads at once: numbers, arrays, structs and borrows of them")
                    .help(help)
            });
        }
    }

    /// What makes `t` not `Share`, if anything.
    fn not_share(&mut self, t: &Ty) -> Option<&'static str> {
        match self.shallow(t) {
            Ty::Channel { .. } | Ty::Endpoint { .. } | Ty::Drain(_) => Some("a channel"),
            Ty::Pool(..) => Some("a pool"),
            Ty::Heap { .. } => Some("a heap"),
            Ty::TaskGroup(_) => Some("a task group"),
            Ty::PerCore(_) | Ty::Replies(..) => Some("a channel"),
            Ty::Executor => Some("an executor"),
            Ty::Builtin(_) => Some("a peripheral"),
            Ty::Scope => Some("a thread scope"),
            Ty::Ref { inner, .. } | Ty::Option(inner) => self.not_share(&inner),
            Ty::Tuple(ts) => ts.iter().find_map(|t| self.not_share(t)),
            _ => None,
        }
    }

    fn break_expr(&mut self, span: Span, value: Option<&Expr>) {
        if self.loops.last().is_some_and(|l| l.kind == LoopKind::Par) {
            self.left_par(span, "`break`");
        }
        let Some(top) = self.loops.len().checked_sub(1) else {
            self.error(span, "E0201", "`break` outside a loop".into(), "not in a loop");
            if let Some(v) = value {
                self.expr(v, None);
            }
            return;
        };
        self.loops[top].breaks = true;
        let Some(v) = value else { return };
        if self.loops[top].kind != LoopKind::Loop {
            self.error(
                v.span,
                "E0201",
                "`break` with a value only works in `loop`".into(),
                "a value",
            );
            self.expr(v, None);
            return;
        }
        let want = self.loops[top].value.clone();
        let t = self.expr(v, want.as_ref());
        match want {
            Some(w) => self.coerce(v, &t, &w),
            None => self.loops[top].value = Some(t),
        }
    }

    fn for_iter(&mut self, iter: &Expr) -> Ty {
        if let ExprKind::Range { lo, hi, .. } = &iter.kind {
            let (Some(lo), Some(hi)) = (lo, hi) else {
                self.error(
                    iter.span,
                    "E0201",
                    "a `for` range needs both ends".into(),
                    "missing an end",
                );
                return Ty::Error;
            };
            let l = self.expr(lo, None);
            let h = self.expr(hi, Some(&l));
            if !self.unify(&ops::base(&self.shallow(&l)), &ops::base(&self.shallow(&h))) {
                let (a, b) = (self.show(&l), self.show(&h));
                self.error(
                    iter.span,
                    "E0201",
                    format!("the ends of a range must have the same type, found `{a}` and `{b}`"),
                    "mismatched ends",
                );
                return Ty::Error;
            }
            let t = ops::base(&self.shallow(&l));
            if !matches!(t, Ty::Int(_) | Ty::Var(_, VarKind::Int) | Ty::Error) {
                let shown = self.show(&t);
                self.error(
                    iter.span,
                    "E0201",
                    format!("a `for` range needs integers, found `{shown}`"),
                    "not integers",
                );
                return Ty::Error;
            }
            return t;
        }
        self.iter_here = true;
        let t = self.expr(iter, None);
        match self.shallow(&t) {
            Ty::Array(e, _) | Ty::Drain(e) | Ty::Iter(e) => *e,
            Ty::Ref { mutable, inner } => match self.shallow(&inner) {
                Ty::Array(e, _) | Ty::Slice(e) | Ty::Vec(e, _) | Ty::Ring(e, _) | Ty::List(e, _) => {
                    Ty::Ref { mutable, inner: e }
                }
                // A map's entries, in the order they were inserted.
                Ty::Map(k, v, _) => Ty::Ref {
                    mutable: false,
                    inner: Box::new(Ty::Tuple(vec![*k, *v])),
                },
                Ty::Error => Ty::Error,
                _ => self.not_iterable(iter, &t),
            },
            Ty::Error => Ty::Error,
            other => self.not_iterable(iter, &other),
        }
    }

    fn not_iterable(&mut self, iter: &Expr, t: &Ty) -> Ty {
        let shown = self.show(t);
        let i = self.error(
            iter.span,
            "E0201",
            format!("can't iterate over `{shown}`"),
            &format!("this is `{shown}`"),
        );
        let note = match self.shallow(t) {
            Ty::Vec(..) | Ty::Ring(..) | Ty::List(..) | Ty::Map(..) => {
                "iterate over a borrow of it: `for x in &c`"
            }
            _ => {
                "`for` works on integer ranges, arrays, and borrowed arrays, slices, `Vec`, `Ring` and `List`"
            }
        };
        self.add(i, |d| d.note(note));
        Ty::Error
    }
}

/// The value expression of an `else` branch.
fn else_tail(e: &Expr) -> Option<&Expr> {
    match &e.kind {
        ExprKind::Block(b) => tail(b),
        ExprKind::If { .. } => None,
        _ => Some(e),
    }
}

/// Whether `@derive` can give a type `tr`.
fn derivable(tr: Trait) -> bool {
    matches!(
        tr,
        Trait::Copy | Trait::Eq | Trait::Debug | Trait::Hash | Trait::Default
    )
}

/// The help for a type parameter missing a bound: `T: Ord` after it, or
/// for an associated type, `where T.Item: Ord`.
pub(crate) fn add_bound(param: &str, trait_: &str) -> String {
    if param.contains('.') {
        format!("add `where {param}: {trait_}` after the signature")
    } else {
        format!("add the bound to `{param}`: `{param}: {trait_}`")
    }
}

/// Collects the names an expression or block uses.
struct Names(Vec<Ident>);

impl aether_syntax::visit::Visitor for Names {
    fn visit_expr(&mut self, e: &Expr) {
        if let ExprKind::Name(id) = &e.kind {
            self.0.push(id.clone());
        }
        aether_syntax::visit::walk_expr(self, e);
    }
}
