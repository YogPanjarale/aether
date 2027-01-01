//! Enum values, patterns, `match`, exhaustiveness and `?` (SPEC.md 6.4).

use aether_resolve::builtins::PreludeKind;
use aether_resolve::{DefKind, Res};
use aether_syntax::Span;
use aether_syntax::ast::*;

use super::{Cx, list, strip};
use crate::exhaust::{self, Ctor, CtorInfo, P, Show};
use crate::lower::ItemSig;
use crate::ops;
use crate::ty::{Ty, VarKind};

/// The variants of the SimSat error enums (SPEC Appendix B).
fn builtin_variants(name: &str) -> Option<&'static [&'static str]> {
    match name {
        "AdcError" => Some(&["Timeout"]),
        "UartError" => Some(&["Busy", "Disconnected"]),
        _ => None,
    }
}

/// How a variant was named, for messages: `Mode.Nominal` or `.Nominal`.
fn written(prefix: &str, name: &str) -> String {
    format!("{prefix}.{name}")
}

impl Cx<'_> {
    // ---- enums -------------------------------------------------------------

    /// The variants of an enum type, with their payload types.
    pub(super) fn enum_variants(&self, t: &Ty) -> Option<Vec<(String, Vec<Ty>)>> {
        match self.shallow(t) {
            Ty::Adt(id, args) => match self.types.items.get(&id) {
                Some(ItemSig::Enum(vs)) => Some(
                    vs.iter()
                        .map(|v| (v.name.clone(), v.payload.iter().map(|t| t.subst(&args)).collect()))
                        .collect(),
                ),
                _ => None,
            },
            Ty::Builtin(id) => builtin_variants(&self.res.def(id).name)
                .map(|vs| vs.iter().map(|v| (v.to_string(), Vec::new())).collect()),
            Ty::Std(e) => Some(e.variants().iter().map(|v| (v.to_string(), Vec::new())).collect()),
            _ => None,
        }
    }

    /// The type an expression or path names, if it names one: `Mode`,
    /// `types.Mode`, `SimSat.AdcError`, `Self`.
    pub(super) fn named_type(&self, res: Option<Res>) -> Option<Ty> {
        match res? {
            // In a trait's default body, the implementing type.
            Res::SelfType(d) if self.res.def(d).kind == DefKind::Trait => Some(Ty::Param {
                index: 0,
                name: "Self".into(),
            }),
            Res::SelfType(d) => Some(Ty::Adt(d, Vec::new())),
            // `T` in `T.make()`.
            Res::Local(l) => match self.res.local(l).kind {
                aether_resolve::LocalKind::TypeParam { index } => Some(Ty::Param {
                    index,
                    name: self.res.local(l).name.clone(),
                }),
                _ => None,
            },
            Res::Def(d) => match self.res.def(d).kind {
                DefKind::Struct | DefKind::Enum | DefKind::Packet | DefKind::Device | DefKind::Board => {
                    Some(Ty::Adt(d, Vec::new()))
                }
                DefKind::TypeAlias => match self.types.items.get(&d) {
                    Some(ItemSig::Alias(t)) => Some(t.clone()),
                    _ => None,
                },
                DefKind::Builtin(aether_resolve::builtins::BuiltinItemKind::Type) => Some(Ty::Builtin(d)),
                _ => None,
            },
            Res::Prelude(p) if p.kind == PreludeKind::Type => {
                crate::lower::scalar(p.name).or_else(|| crate::lower::quantity(p.name).map(Ty::Quantity))
            }
            _ => None,
        }
    }

    /// A variant used as a value: `Mode.Nominal`, `.Nominal`, or with
    /// payloads `SensorFault.Implausible(t)`. `args` is `None` without
    /// parentheses.
    pub(super) fn variant_value(
        &mut self,
        span: Span,
        enum_ty: &Ty,
        prefix: &str,
        name: &Ident,
        args: Option<&[Arg]>,
    ) -> Ty {
        let check_args = |this: &mut Self| {
            for a in args.unwrap_or(&[]) {
                this.expr(&a.value, None);
            }
        };
        // `Tree.Leaf(x)`: the type arguments come from the values.
        let enum_ty = &self.fresh_args(enum_ty.clone(), span);
        let Some(variants) = self.enum_variants(enum_ty) else {
            let shown = self.show(enum_ty);
            self.error(
                name.span,
                "E0204",
                format!("`{shown}` has no variant `{}`", name.name),
                "not an enum",
            );
            check_args(self);
            return Ty::Error;
        };
        let Some((_, payload)) = variants.iter().find(|v| v.0 == name.name) else {
            let shown = self.show(enum_ty);
            let names: Vec<String> = variants.iter().map(|v| v.0.clone()).collect();
            let i = self.error(
                name.span,
                "E0204",
                format!("`{shown}` has no variant `{}`", name.name),
                "unknown variant",
            );
            let l = list(&names);
            self.add(i, |d| d.note(format!("its variants are {l}")));
            check_args(self);
            return Ty::Error;
        };
        let full = written(prefix, &name.name);
        let n = payload.len();
        let values = |n: usize| {
            if n == 1 {
                "1 value".to_string()
            } else {
                format!("{n} values")
            }
        };
        match args {
            None if n == 0 => {}
            None => {
                let blanks = vec!["_"; n].join(", ");
                let i = self.error(
                    span,
                    "E0202",
                    format!("`{full}` carries {}", values(n)),
                    "missing its values",
                );
                self.add(i, |d| d.help(format!("write `{full}({blanks})` with the values")));
            }
            Some(args) => {
                if args.len() != n {
                    let i = self.error(
                        span,
                        "E0202",
                        format!("`{full}` carries {}, but {} given", values(n), args.len()),
                        &format!("needs {}", values(n)),
                    );
                    if n == 0 {
                        self.add(i, |d| d.help(format!("write `{full}` without parentheses")));
                    }
                }
                for (i, a) in args.iter().enumerate() {
                    if let Some(nm) = &a.name {
                        self.error(
                            nm.span,
                            "E0202",
                            "variant values are positional, not named".into(),
                            "remove the name",
                        );
                    }
                    match payload.get(i) {
                        Some(want) => {
                            let t = self.expr(&a.value, Some(want));
                            self.coerce(&a.value, &t, want);
                        }
                        None => {
                            self.expr(&a.value, None);
                        }
                    }
                }
            }
        }
        enum_ty.clone()
    }

    /// `Some(x)`, `Ok(x)`, `Err(e)`, `Full(x)`.
    pub(super) fn prelude_ctor(&mut self, span: Span, name: &str, args: &[Arg], expected: Option<&Ty>) -> Ty {
        let expected = expected.map(|t| self.shallow(t));
        // The part of the expected type the argument must have, and the
        // whole type, with an open variable for what's still unknown.
        let (want, whole): (Option<Ty>, Box<dyn Fn(Ty) -> Ty>) = match (name, &expected) {
            ("Some", Some(Ty::Option(t))) => (Some(*t.clone()), Box::new(|x| Ty::Option(Box::new(x)))),
            ("Full", Some(Ty::Full(t))) => (Some(*t.clone()), Box::new(|x| Ty::Full(Box::new(x)))),
            ("OutOfMemory", Some(Ty::OutOfMemory(t))) => {
                (Some(*t.clone()), Box::new(|x| Ty::OutOfMemory(Box::new(x))))
            }
            ("Ok", Some(Ty::Result(t, e))) => {
                let e = e.clone();
                (
                    Some(*t.clone()),
                    Box::new(move |x| Ty::Result(Box::new(x), e.clone())),
                )
            }
            ("Err", Some(Ty::Result(t, e))) => {
                let t = t.clone();
                (
                    Some(*e.clone()),
                    Box::new(move |x| Ty::Result(t.clone(), Box::new(x))),
                )
            }
            ("Some", _) => (None, Box::new(|x| Ty::Option(Box::new(x)))),
            ("Full", _) => (None, Box::new(|x| Ty::Full(Box::new(x)))),
            ("OutOfMemory", _) => (None, Box::new(|x| Ty::OutOfMemory(Box::new(x)))),
            ("Ok", _) => {
                let e = self.new_any(span);
                (
                    None,
                    Box::new(move |x| Ty::Result(Box::new(x), Box::new(e.clone()))),
                )
            }
            _ => {
                let t = self.new_any(span);
                (
                    None,
                    Box::new(move |x| Ty::Result(Box::new(t.clone()), Box::new(x))),
                )
            }
        };
        if args.len() != 1 || args[0].name.is_some() {
            self.error(
                span,
                "E0202",
                format!("`{name}` takes one value"),
                "needs one value",
            );
            for a in args {
                self.expr(&a.value, None);
            }
            return whole(want.unwrap_or(Ty::Error));
        }
        let v = &args[0].value;
        let t = self.expr(v, want.as_ref());
        match want {
            Some(w) => {
                self.coerce(v, &t, &w);
                whole(w)
            }
            None => whole(t),
        }
    }

    /// `e?` (SPEC 5.2).
    pub(super) fn try_expr(&mut self, span: Span, x: &Expr) -> Ty {
        let t = self.expr(x, None);
        let ret = self.shallow(&self.ret.clone());
        let at = Span::new(span.hi as usize - 1, span.hi as usize);
        let fname = self.fn_name.clone();
        match (self.shallow(&t), &ret) {
            (Ty::Error, _) => Ty::Error,
            (Ty::Result(v, e), Ty::Result(_, e2)) => {
                if !self.unify(&e, e2) {
                    let (a, b) = (self.show(&e), self.show(e2));
                    let i = self.error(
                        at,
                        "E0201",
                        format!(
                            "`?` passes on errors of type `{a}`, but `{fname}` returns errors of type `{b}`"
                        ),
                        &format!("the error here is `{a}`"),
                    );
                    self.add(i, |d| {
                        d.note("`?` doesn't convert errors; handle this one with `match`")
                    });
                }
                *v
            }
            (Ty::Option(v), Ty::Option(_)) => *v,
            (Ty::Result(v, _) | Ty::Option(v), Ty::Error) => *v,
            (Ty::Result(v, _), _) | (Ty::Option(v), _) => {
                let what = if matches!(self.shallow(&t), Ty::Result(..)) {
                    "a `Result`"
                } else {
                    "an option"
                };
                let shown = self.show(&ret);
                let i = self.error(
                    at,
                    "E0201",
                    format!("`?` on {what} needs a function that returns {what}"),
                    "can't pass this on",
                );
                self.add(i, |d| d.note(format!("`{fname}` returns `{shown}`")));
                *v
            }
            (other, _) => {
                let shown = self.show(&other);
                self.error(
                    at,
                    "E0201",
                    format!("`?` needs a `Result` or an option, found `{shown}`"),
                    &format!("this is `{shown}`"),
                );
                Ty::Error
            }
        }
    }

    // ---- patterns ------------------------------------------------------------

    fn pattern_mismatch(&mut self, p: &Pat, value: &Ty, pattern: &str) -> P {
        let shown = self.show(value);
        self.error(
            p.span,
            "E0201",
            format!("the value is `{shown}`, but this pattern is `{pattern}`"),
            &format!("a `{pattern}` pattern"),
        );
        self.bind_unknown(p);
        P::Wild
    }

    /// Checks a pattern against the type of the value it matches, gives
    /// its bindings their types, and simplifies it for exhaustiveness.
    /// `by_ref` is set when matching behind a borrow (`Some(mutable)`):
    /// bindings are then borrows (SPEC 6.4).
    pub(super) fn pat(&mut self, p: &Pat, ty: &Ty, by_ref: Option<bool>) -> P {
        let t = self.shallow(ty);
        // A binding takes the borrow itself; any other pattern (`None`
        // included, which is written like a name) looks through it.
        let binding = match &p.kind {
            PatKind::Ident { name, .. } => matches!(self.res.get(self.file, name.span), Some(Res::Local(_))),
            _ => false,
        };
        if let Ty::Ref { mutable, inner } = &t
            && !binding
            && !matches!(p.kind, PatKind::Wild | PatKind::Error | PatKind::Or(_))
        {
            let m = by_ref.map_or(*mutable, |outer| outer && *mutable);
            return self.pat(p, inner, Some(m));
        }
        if t.is_error() {
            self.bind_unknown(p);
            return P::Wild;
        }
        match &p.kind {
            PatKind::Wild | PatKind::Error => P::Wild,
            PatKind::Ident { name, .. } => match self.res.get(self.file, name.span) {
                Some(Res::Local(l)) => {
                    let bound = match by_ref {
                        Some(m) => Ty::Ref {
                            mutable: m,
                            inner: Box::new(t),
                        },
                        None => t,
                    };
                    self.locals.insert(l, bound);
                    P::Wild
                }
                Some(Res::Prelude(pr)) if pr.name == "None" => {
                    let open = Ty::Option(Box::new(self.new_var(VarKind::Any)));
                    if !self.unify(&open, &t) {
                        return self.pattern_mismatch(p, &t, "None");
                    }
                    P::Ctor(Ctor::Variant(0), vec![])
                }
                Some(Res::Prelude(pr)) => {
                    let n = pr.name;
                    self.error(
                        p.span,
                        "E0202",
                        format!("`{n}` carries a value; match it with `{n}(p)`"),
                        "missing its value",
                    );
                    P::Wild
                }
                Some(Res::Def(d)) if self.res.def(d).kind == DefKind::Const => {
                    let ct = self
                        .types
                        .consts
                        .consts
                        .get(&d)
                        .map(|c| c.1.clone())
                        .unwrap_or(Ty::Error);
                    if matches!(ct, Ty::Array(..)) {
                        self.error(
                            p.span,
                            "E0190",
                            "array constants can't be patterns yet".into(),
                            "an array constant",
                        );
                        return P::Wild;
                    }
                    if !self.unify(&ops::base(&ct), &ops::base(&t)) {
                        let shown = self.show(&ct);
                        return self.pattern_mismatch(p, &t, &shown);
                    }
                    P::Opaque
                }
                _ => P::Wild,
            },
            PatKind::Literal(e) => {
                if matches!(strip(e).kind, ExprKind::Quantity(..) | ExprKind::Str(_)) {
                    self.error(
                        p.span,
                        "E0190",
                        "quantity and string patterns are not supported yet".into(),
                        "not available yet",
                    );
                    return P::Wild;
                }
                let want = ops::base(&t);
                let lt = self.expr(e, Some(&want));
                if !self.unify(&ops::base(&lt), &want) {
                    let shown = self.show(&lt);
                    return self.pattern_mismatch(p, &t, &shown);
                }
                match strip(e).kind {
                    ExprKind::Bool(b) => P::Ctor(Ctor::Bool(b), vec![]),
                    _ => P::Opaque,
                }
            }
            PatKind::Range { lo, hi, .. } => {
                let want = ops::base(&t);
                if !matches!(want, Ty::Int(_) | Ty::Char | Ty::Var(_, VarKind::Int)) {
                    let shown = self.show(&t);
                    self.error(
                        p.span,
                        "E0201",
                        format!("range patterns match integers and characters, not `{shown}`"),
                        "not a range of this type",
                    );
                    return P::Wild;
                }
                for x in [lo, hi] {
                    let xt = self.expr(x, Some(&want));
                    if !self.unify(&ops::base(&xt), &want) {
                        let shown = self.show(&xt);
                        return self.pattern_mismatch(p, &t, &shown);
                    }
                }
                P::Opaque
            }
            PatKind::Tuple(ps) => match &t {
                Ty::Tuple(ts) if ts.len() == ps.len() => {
                    let ts = ts.clone();
                    let subs = ps.iter().zip(&ts).map(|(p, t)| self.pat(p, t, by_ref)).collect();
                    P::Ctor(Ctor::Single, subs)
                }
                _ => {
                    let shape = format!("({})", vec!["_"; ps.len()].join(", "));
                    self.pattern_mismatch(p, &t, &shape)
                }
            },
            PatKind::Or(ps) => P::Or(ps.iter().map(|x| self.pat(x, &t, by_ref)).collect()),
            PatKind::Variant {
                dot,
                path,
                name,
                args,
            } => self.variant_pat(p, &t, *dot, path, name, args.as_deref(), by_ref),
            PatKind::Struct { path, fields, rest } => self.struct_pat(p, &t, path, fields, *rest, by_ref),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn variant_pat(
        &mut self,
        p: &Pat,
        t: &Ty,
        dot: bool,
        path: &[Ident],
        name: &Ident,
        args: Option<&[Pat]>,
        by_ref: Option<bool>,
    ) -> P {
        // `Some(p)`, `Ok(p)`, `Err(p)`, `Full(p)`.
        if !dot && path.is_empty() {
            let (open, index, inner): (Ty, usize, Ty) = match name.name.as_str() {
                "Some" | "Full" | "OutOfMemory" => {
                    let x = self.new_var(VarKind::Any);
                    let open = match name.name.as_str() {
                        "Some" => Ty::Option(Box::new(x.clone())),
                        "Full" => Ty::Full(Box::new(x.clone())),
                        _ => Ty::OutOfMemory(Box::new(x.clone())),
                    };
                    (open, 1, x)
                }
                "Ok" | "Err" => {
                    let (a, b) = (self.new_var(VarKind::Any), self.new_var(VarKind::Any));
                    let open = Ty::Result(Box::new(a.clone()), Box::new(b.clone()));
                    if name.name == "Ok" {
                        (open, 0, a)
                    } else {
                        (open, 1, b)
                    }
                }
                "None" => {
                    let open = Ty::Option(Box::new(self.new_var(VarKind::Any)));
                    if !self.unify(&open, t) {
                        return self.pattern_mismatch(p, t, "None");
                    }
                    if args.is_some() {
                        self.error(p.span, "E0202", "`None` carries no value".into(), "no value");
                    }
                    return P::Ctor(Ctor::Variant(0), vec![]);
                }
                _ => {
                    // An unknown name was reported by the resolver; a known
                    // one that isn't a variant, such as a struct, is
                    // reported here.
                    if self
                        .res
                        .get(self.file, name.span)
                        .is_some_and(|r| r != Res::Error)
                    {
                        let i = self.error(
                            name.span,
                            "E0202",
                            format!("`{}` is not a variant", name.name),
                            "not a variant",
                        );
                        self.add(i, |d| {
                            d.help("name an enum's variant: `.Name(p)` or `Enum.Name(p)`")
                        });
                    }
                    self.bind_unknown(p);
                    return P::Wild;
                }
            };
            if !self.unify(&open, t) {
                return self.pattern_mismatch(p, t, &format!("{}(_)", name.name));
            }
            let sub = match args {
                Some([one]) => self.pat(one, &inner, by_ref),
                _ => {
                    self.error(
                        p.span,
                        "E0202",
                        format!("`{}` carries one value", name.name),
                        "match it with one pattern",
                    );
                    self.bind_unknown(p);
                    P::Wild
                }
            };
            let ctor = if matches!(name.name.as_str(), "Full" | "OutOfMemory") {
                Ctor::Single
            } else {
                Ctor::Variant(index)
            };
            return P::Ctor(ctor, vec![sub]);
        }
        // `.V(...)` or `Enum.V(...)`.
        let (enum_ty, prefix) = if dot {
            (t.clone(), String::new())
        } else {
            let res = path.iter().rev().find_map(|s| self.res.get(self.file, s.span));
            let Some(et) = self.named_type(res) else {
                self.bind_unknown(p);
                return P::Wild;
            };
            let et = self.fresh_args(et, p.span);
            if !self.unify(&et, t) {
                let shown = self.show(&et);
                return self.pattern_mismatch(p, t, &shown);
            }
            let prefix = path.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(".");
            (et, prefix)
        };
        let Some(variants) = self.enum_variants(&enum_ty) else {
            let shown = self.show(t);
            self.error(
                p.span,
                "E0201",
                format!("the value is `{shown}`, which has no variants"),
                "a variant pattern",
            );
            self.bind_unknown(p);
            return P::Wild;
        };
        let Some(index) = variants.iter().position(|v| v.0 == name.name) else {
            let shown = self.show(&enum_ty);
            let names: Vec<String> = variants.iter().map(|v| v.0.clone()).collect();
            let i = self.error(
                name.span,
                "E0204",
                format!("`{shown}` has no variant `{}`", name.name),
                "unknown variant",
            );
            let l = list(&names);
            self.add(i, |d| d.note(format!("its variants are {l}")));
            self.bind_unknown(p);
            return P::Wild;
        };
        let payload = variants[index].1.clone();
        let full = written(&prefix, &name.name);
        let given = args.map_or(0, |a| a.len());
        if given != payload.len() {
            let n = payload.len();
            let i = self.error(
                p.span,
                "E0202",
                format!(
                    "`{full}` carries {n} value{}, but the pattern has {given}",
                    if n == 1 { "" } else { "s" }
                ),
                &format!("needs {n}"),
            );
            if args.is_none() {
                let blanks = vec!["_"; n].join(", ");
                self.add(i, |d| d.help(format!("match it with `{full}({blanks})`")));
            }
            self.bind_unknown(p);
            return P::Ctor(Ctor::Variant(index), vec![P::Wild; n]);
        }
        let subs = args
            .unwrap_or(&[])
            .iter()
            .zip(&payload)
            .map(|(a, t)| self.pat(a, t, by_ref))
            .collect();
        P::Ctor(Ctor::Variant(index), subs)
    }

    fn struct_pat(
        &mut self,
        p: &Pat,
        t: &Ty,
        path: &[Ident],
        fields: &[FieldPat],
        rest: bool,
        by_ref: Option<bool>,
    ) -> P {
        let res = path.iter().rev().find_map(|s| self.res.get(self.file, s.span));
        let Some(st) = self.named_type(res) else {
            self.bind_unknown(p);
            return P::Wild;
        };
        let st = self.fresh_args(st, p.span);
        if !self.unify(&st, t) {
            let shown = self.show(&st);
            return self.pattern_mismatch(p, t, &shown);
        }
        let Ty::Adt(id, args) = st else {
            self.bind_unknown(p);
            return P::Wild;
        };
        let defs: Vec<(String, Ty)> = match self.types.items.get(&id) {
            Some(ItemSig::Struct(fs)) => fs.iter().map(|f| (f.name.clone(), f.ty.subst(&args))).collect(),
            Some(ItemSig::Packet(fs)) => fs.iter().map(|f| (f.name.clone(), f.ty.clone())).collect(),
            _ => {
                let shown = self.res.def(id).name.clone();
                self.error(
                    p.span,
                    "E0201",
                    format!("`{shown}` is not a struct"),
                    "a struct pattern",
                );
                self.bind_unknown(p);
                return P::Wild;
            }
        };
        let sname = self.res.def(id).name.clone();
        let mut subs = vec![P::Wild; defs.len()];
        let mut seen = vec![false; defs.len()];
        for f in fields {
            let Some(i) = defs.iter().position(|d| d.0 == f.name.name) else {
                let names: Vec<String> = defs.iter().map(|d| d.0.clone()).collect();
                let e = self.error(
                    f.name.span,
                    "E0204",
                    format!("`{sname}` has no field `{}`", f.name.name),
                    "unknown field",
                );
                let l = list(&names);
                self.add(e, |d| d.note(format!("its fields are {l}")));
                if let Some(sub) = &f.pat {
                    self.bind_unknown(sub);
                }
                continue;
            };
            seen[i] = true;
            let ft = defs[i].1.clone();
            subs[i] = match &f.pat {
                Some(sub) => self.pat(sub, &ft, by_ref),
                // `Reading { temp }` binds `temp`.
                None => {
                    if let Some(Res::Local(l)) = self.res.get(self.file, f.name.span) {
                        let bound = match by_ref {
                            Some(m) => Ty::Ref {
                                mutable: m,
                                inner: Box::new(ft),
                            },
                            None => ft,
                        };
                        self.locals.insert(l, bound);
                    }
                    P::Wild
                }
            };
        }
        let missing: Vec<String> = defs
            .iter()
            .zip(&seen)
            .filter(|(_, s)| !**s)
            .map(|(d, _)| d.0.clone())
            .collect();
        if !missing.is_empty() && !rest {
            let s = if missing.len() == 1 { "" } else { "s" };
            let l = list(&missing);
            let i = self.error(
                p.span,
                "E0202",
                format!("missing field{s} {l} in the `{sname}` pattern"),
                &format!("needs {l}"),
            );
            self.add(i, |d| d.help("add them, or write `..` to ignore the rest"));
        }
        P::Ctor(Ctor::Single, subs)
    }

    // ---- exhaustiveness --------------------------------------------------------

    /// A type's constructors, for exhaustiveness. Borrows are looked
    /// through, as patterns do.
    fn ctors_of(&self, t: &Ty) -> Option<Vec<CtorInfo<Ty>>> {
        let info = |ctor, fields, show| CtorInfo { ctor, fields, show };
        let name = |n: &str| Show::Name(n.to_string());
        Some(match self.shallow(t) {
            Ty::Ref { inner, .. } => return self.ctors_of(&inner),
            Ty::Bool => vec![
                info(Ctor::Bool(false), vec![], name("false")),
                info(Ctor::Bool(true), vec![], name("true")),
            ],
            Ty::Option(x) => vec![
                info(Ctor::Variant(0), vec![], name("None")),
                info(Ctor::Variant(1), vec![*x], name("Some")),
            ],
            Ty::Result(a, b) => vec![
                info(Ctor::Variant(0), vec![*a], name("Ok")),
                info(Ctor::Variant(1), vec![*b], name("Err")),
            ],
            Ty::Full(x) => vec![info(Ctor::Single, vec![*x], name("Full"))],
            Ty::OutOfMemory(x) => vec![info(Ctor::Single, vec![*x], name("OutOfMemory"))],
            Ty::Tuple(ts) => vec![info(Ctor::Single, ts, Show::Tuple)],
            t @ (Ty::Adt(..) | Ty::Builtin(_) | Ty::Std(_)) => {
                if let Some(vs) = self.enum_variants(&t) {
                    vs.into_iter()
                        .enumerate()
                        .map(|(i, (n, payload))| info(Ctor::Variant(i), payload, name(&format!(".{n}"))))
                        .collect()
                } else if let Ty::Adt(id, _) = t
                    && let Some(ItemSig::Struct(fs)) = self.types.items.get(&id)
                {
                    let show = Show::Struct(
                        self.res.def(id).name.clone(),
                        fs.iter().map(|f| f.name.clone()).collect(),
                    );
                    vec![info(
                        Ctor::Single,
                        fs.iter().map(|f| f.ty.clone()).collect(),
                        show,
                    )]
                } else {
                    return None;
                }
            }
            _ => return None,
        })
    }

    /// Does a type contain an error or an open variable? Exhaustiveness
    /// isn't checked then, so one mistake gives one diagnostic.
    fn uncertain(&self, t: &Ty) -> bool {
        match self.shallow(t) {
            Ty::Error | Ty::Var(..) => true,
            Ty::Tuple(ts) => ts.iter().any(|t| self.uncertain(t)),
            Ty::Ref { inner: x, .. } | Ty::Option(x) | Ty::Full(x) | Ty::OutOfMemory(x) => self.uncertain(&x),
            Ty::Result(a, b) => self.uncertain(&a) || self.uncertain(&b),
            _ => false,
        }
    }

    /// The patterns that `rows` miss, if any.
    fn missing(&self, rows: &[P], t: &Ty) -> Vec<String> {
        if self.uncertain(t) {
            return Vec::new();
        }
        exhaust::missing(rows, t, &|t| self.ctors_of(t))
    }

    /// "pattern `.Safe`", "patterns `.A`, `.B` and more".
    fn describe_missing(missing: &[String]) -> String {
        let quoted: Vec<String> = missing.iter().take(3).map(|m| format!("`{m}`")).collect();
        let more = missing.len() > 3;
        match (quoted.len(), more) {
            (1, _) => format!("pattern {} not covered", quoted[0]),
            (_, false) => {
                let (last, rest) = quoted.split_last().expect("not empty");
                format!("patterns {} and {last} not covered", rest.join(", "))
            }
            (_, true) => format!("patterns {} and more not covered", quoted.join(", ")),
        }
    }

    /// `let` without `else` and `for` need patterns that always match.
    pub(super) fn irrefutable(&mut self, pat: &Pat, p: P, t: &Ty, what: &str) {
        let missing = self.missing(&[p], t);
        if missing.is_empty() {
            return;
        }
        let shown = self.show(t);
        let i = self.error(
            pat.span,
            "E0207",
            format!("the pattern of `{what}` does not cover every value of `{shown}`"),
            &Self::describe_missing(&missing),
        );
        if what == "let" {
            self.add(i, |d| {
                d.help("use `let ... else { ... }` to leave when it doesn't match, or `if let`")
            });
        }
    }

    // ---- match ---------------------------------------------------------------

    pub(super) fn match_expr(
        &mut self,
        scrutinee: &Expr,
        arms: &[Arm],
        expected: Option<&Ty>,
        used: bool,
    ) -> Ty {
        let st = self.expr(scrutinee, None);
        let mut rows = Vec::new();
        let mut result: Option<(Ty, Span)> = None;
        let mut all_never = true;
        for arm in arms {
            let p = self.pat(&arm.pat, &st, None);
            match &arm.guard {
                Some(g) => {
                    let gt = self.expr(g, Some(&Ty::Bool));
                    self.coerce(g, &gt, &Ty::Bool);
                }
                // Arms with guards don't count for exhaustiveness.
                None => rows.push(p),
            }
            let t = self.expr_with(&arm.body, expected, used);
            if !used {
                self.unused(&arm.body, &t);
            }
            if self.shallow(&t) == Ty::Never {
                continue;
            }
            all_never = false;
            if !used {
                continue;
            }
            if let Some(want) = expected {
                self.coerce(&arm.body, &t, want);
                continue;
            }
            match &result {
                None => result = Some((t, arm.body.span)),
                Some((first, first_span)) => {
                    let (first, first_span) = (first.clone(), *first_span);
                    if !self.unify(&first, &t) {
                        let (a, b) = (self.show(&first), self.show(&t));
                        let i = self.error(
                            arm.body.span,
                            "E0201",
                            format!("`match` arms have different types: `{a}` and `{b}`"),
                            &format!("this is `{b}`"),
                        );
                        self.secondary(i, first_span, format!("this is `{a}`"));
                    }
                }
            }
        }
        let missing = self.missing(&rows, &st);
        if !missing.is_empty() {
            let shown = self.show(&st);
            let i = self.error(
                scrutinee.span,
                "E0207",
                format!("`match` does not cover every value of `{shown}`"),
                &Self::describe_missing(&missing),
            );
            let help = if missing.len() == 1 {
                format!("add an arm: `{} => ...`", missing[0])
            } else {
                "add arms for them, or a `_` arm".into()
            };
            self.add(i, |d| d.help(help));
        }
        if arms.is_empty() || all_never {
            return Ty::Never;
        }
        if !used {
            return Ty::unit();
        }
        match (expected, result) {
            (Some(want), _) => want.clone(),
            (None, Some((t, _))) => t,
            (None, None) => Ty::Never,
        }
    }

    /// `let p = e else { ... }`: the `else` block must leave (SPEC 6.2).
    pub(super) fn let_else(&mut self, block: &Block) {
        let t = self.block(block, None, false);
        if self.shallow(&t) != Ty::Never {
            let at = block.stmts.last().map_or(block.span, |s| s.span);
            let i = self.error(
                at,
                "E0201",
                "the `else` of `let ... else` must not finish normally".into(),
                "the block can finish here",
            );
            self.add(i, |d| {
                d.help("end it with `return`, `break`, `continue` or `raise`")
            });
        }
    }
}
