//! `impl Trait for Type`: each block must give every method the trait
//! declares, except those with a default body, with the trait's signature,
//! and no more effects (SPEC F.5).

use std::collections::HashMap;

use aether_diag::Diagnostic;
use aether_resolve::{DefId, FileId, Impl, Program, Resolution};
use aether_syntax::Span;
use aether_syntax::ast::{FnDecl, Item, ItemKind, SelfParam};

use crate::lower::{self, FnSig, ItemSig, Types};
use crate::ty::Ty;

/// `T.Output` for a struct or enum `T` with type arguments `args`: the
/// type its `impl` of `trait_` names (SPEC F.8).
pub fn project(
    res: &Resolution,
    types: &Types,
    owner: DefId,
    args: &[Ty],
    trait_: DefId,
    name: &str,
) -> Option<Ty> {
    let alias = res
        .impl_types
        .get(&(trait_, owner))
        .into_iter()
        .flatten()
        .copied()
        .find(|&d| res.def(d).name == name);
    match alias.and_then(|a| types.items.get(&a)) {
        Some(ItemSig::Alias(t)) => Some(t.subst(args)),
        Some(_) => None,
        // The trait's default, with the type for `Self` and the `impl`'s
        // arguments for the trait's parameters.
        None => {
            if !res.impls.iter().any(|i| i.trait_ == trait_ && i.owner == owner) {
                return None;
            }
            let default = types.assoc.get(&(trait_, name.to_string()))?.default.as_ref()?;
            let mut with = vec![Ty::Adt(owner, args.to_vec())];
            with.extend(
                types
                    .impl_args
                    .get(&(trait_, owner))
                    .into_iter()
                    .flatten()
                    .map(|a| a.subst(args)),
            );
            Some(default.subst(&with))
        }
    }
}

/// Whether `t` meets `bound` where the type parameters promise `params`:
/// an `impl` with the same arguments, a bound, or a built-in trait.
pub fn meets(
    types: &Types,
    res: &Resolution,
    params: &[Vec<lower::Bound>],
    t: &Ty,
    bound: &lower::Bound,
) -> bool {
    use lower::Bound;
    match bound {
        Bound::Builtin(tr) => crate::attrs::supports_in(types, res, params, t, *tr),
        Bound::Trait(d, args) => match t {
            Ty::Adt(id, targs) => {
                res.impls.iter().any(|i| i.trait_ == *d && i.owner == *id)
                    && types.impl_args.get(&(*d, *id)).map_or(args.is_empty(), |have| {
                        have.len() == args.len()
                            && have
                                .iter()
                                .zip(args)
                                .all(|(h, a)| h.subst(targs) == *a || a.is_error())
                    })
            }
            Ty::Param { index, .. } => params
                .get(*index as usize)
                .is_some_and(|b| b.iter().any(|b| b == bound)),
            Ty::Error => true,
            _ => false,
        },
    }
}

/// Whether a trait's method can be called through `&dyn Trait` (SPEC
/// F.12): it takes `&self` or `&var self`, isn't async, and has no type
/// parameters of its own and no `Self` (or associated type) elsewhere in
/// its signature, since the type behind the reference isn't known.
pub fn dispatchable(sig: &FnSig) -> bool {
    matches!(
        sig.self_param,
        Some(aether_syntax::ast::SelfParam::Ref | aether_syntax::ast::SelfParam::RefVar)
    ) && !sig.is_async
        && sig.generics.len() == 1
        && !sig.ret.has_params()
        && sig.params.iter().all(|(_, t)| !t.has_params())
}

/// Checks every `impl` block against its trait. Runs after constant
/// evaluation, so lengths in the signatures are values and compare exactly.
pub fn check_impls(program: &Program, res: &Resolution, types: &Types) -> Vec<Diagnostic> {
    let mut cx = Check {
        program,
        res,
        types,
        diags: Vec::new(),
    };
    for imp in &res.impls {
        cx.impl_(imp);
    }
    let mut defaults: Vec<_> = res.default_impls.iter().collect();
    defaults.sort_by_key(|(_, at)| **at);
    for (&owner, &(file, index)) in defaults {
        cx.default_impl(owner, file, index);
    }
    cx.diags
}

struct Check<'a> {
    program: &'a Program,
    res: &'a Resolution,
    types: &'a Types,
    diags: Vec<Diagnostic>,
}

/// A method's declaration and lowered signature.
struct Method<'a> {
    file: FileId,
    item: &'a Item,
    decl: &'a FnDecl,
    sig: &'a FnSig,
}

impl<'a> Check<'a> {
    fn error(&mut self, file: FileId, span: Span, message: String, label: &str) -> usize {
        let diag = Diagnostic::error(message).with_code("E0211");
        self.diags
            .push(self.program.file(file).source.primary(diag, span, label));
        self.diags.len() - 1
    }

    fn secondary(&mut self, index: usize, file: FileId, span: Span, label: &str) {
        // Labels only point into the error's own file.
        let Some(first) = self.diags[index].file.clone() else {
            return;
        };
        if first != self.program.file(file).source.name {
            return;
        }
        let d = std::mem::replace(&mut self.diags[index], Diagnostic::error(""));
        self.diags[index] = self.program.file(file).source.secondary(d, span, label);
    }

    fn help(&mut self, index: usize, text: String) {
        let d = std::mem::replace(&mut self.diags[index], Diagnostic::error(""));
        self.diags[index] = d.help(text);
    }

    fn text(&self, file: FileId, span: Span) -> &'a str {
        self.program.file(file).source.slice(span)
    }

    fn method(&self, id: DefId) -> Option<Method<'a>> {
        let path = self.res.def(id).item?;
        let top = &self.program.file(path.file).ast.items[path.index];
        let item = match (&top.kind, path.member) {
            (ItemKind::Extend { items, .. } | ItemKind::Trait { items, .. }, Some(m)) => &items[m],
            _ => return None,
        };
        let ItemKind::Fn(decl) = &item.kind else {
            return None;
        };
        let Some(ItemSig::Fn(sig)) = self.types.items.get(&id) else {
            return None;
        };
        Some(Method {
            file: path.file,
            item,
            decl,
            sig,
        })
    }

    /// `impl Default for T` (SPEC F.7): just `fn default() -> Self`, with
    /// no effects, since `T.default()` in generic code can't declare any.
    fn default_impl(&mut self, owner: DefId, file: FileId, index: usize) {
        let top = &self.program.file(file).ast.items[index];
        let ItemKind::Extend {
            ty,
            items,
            trait_: Some(trait_name),
            ..
        } = &top.kind
        else {
            return;
        };
        let name = &ty.name;
        let want = format!("fn default() -> {name}");
        let self_ty = Ty::Adt(owner, lower::self_args(self.program, file, top.span));
        let mut found = false;
        for m in items {
            let ItemKind::Fn(decl) = &m.kind else {
                let i = self.error(
                    file,
                    m.span,
                    "`Default` has no associated types".into(),
                    "not in `Default`",
                );
                self.help(i, format!("write just `{want} {{ ... }}`"));
                continue;
            };
            if decl.name.name != "default" {
                let i = self.error(
                    file,
                    decl.name.span,
                    format!("`{}` is not a method of `Default`", decl.name.name),
                    "not in `Default`",
                );
                self.help(i, format!("move it to `extend {name} {{ ... }}`"));
                continue;
            }
            found = true;
            let Some(id) = self.res.def_at(file, decl.name.span) else {
                continue;
            };
            let Some(ItemSig::Fn(sig)) = self.types.items.get(&id) else {
                continue;
            };
            let right = decl.self_param.is_none()
                && decl.params.is_empty()
                && decl.generics.is_empty()
                && !decl.is_async
                && (sig.ret == self_ty || sig.ret.is_error());
            if !right {
                let i = self.error(
                    file,
                    decl.name.span,
                    "`default` doesn't have the signature `Default` declares".into(),
                    "a different signature",
                );
                self.help(i, format!("write `{want} {{ ... }}`"));
            } else if !decl.effects.is_empty() {
                let at = decl.effects.first().map_or(decl.name.span, |e| e.name.span);
                let i = self.error(file, at, "`default` can't have effects".into(), "an effect");
                self.help(
                    i,
                    "`T.default()` is called in generic code that can't declare them".into(),
                );
            }
        }
        if !found {
            let i = self.error(
                file,
                trait_name.span,
                format!("`{name}` doesn't implement all of `Default`: the method `default`"),
                "missing `default`",
            );
            self.help(i, format!("add `{want} {{ ... }}`"));
        }
    }

    fn impl_(&mut self, imp: &Impl) {
        let top = &self.program.file(imp.file).ast.items[imp.index];
        let ItemKind::Extend {
            ty,
            items,
            trait_: Some(trait_name),
            ..
        } = &top.kind
        else {
            return;
        };
        let trait_ = self.res.def(imp.trait_).name.clone();
        let ty_name = &ty.name;
        let declared: Vec<DefId> = self.res.methods.get(&imp.trait_).cloned().unwrap_or_default();
        let mut wanted: HashMap<&str, DefId> = HashMap::new();
        for &d in &declared {
            wanted.insert(self.res.def(d).name.as_str(), d);
        }
        // `Self` inside the block: the type with the block's parameters.
        let self_ty = Ty::Adt(imp.owner, lower::self_args(self.program, imp.file, top.span));
        // `Celsius` in `impl Convert<Celsius> for Reading` (SPEC F.14).
        let n = lower::trait_params(self.program, self.res, imp.trait_).len();
        let trait_args = self
            .types
            .impl_args
            .get(&(imp.trait_, imp.owner))
            .cloned()
            .unwrap_or_else(|| vec![Ty::Error; n]);
        // The block's associated types against the trait's.
        let declared_types = self.res.trait_types.get(&imp.trait_).cloned().unwrap_or_default();
        let mut assoc: HashMap<String, Ty> = HashMap::new();
        for &d in self
            .res
            .impl_types
            .get(&(imp.trait_, imp.owner))
            .into_iter()
            .flatten()
        {
            let def = self.res.def(d);
            if !declared_types.contains(&def.name) {
                if let Some((file, span)) = def.site {
                    let i = self.error(
                        file,
                        span,
                        format!("`{}` is not an associated type of `{trait_}`", def.name),
                        "not in the trait",
                    );
                    self.help(
                        i,
                        format!("declare it in `trait {trait_}` as `type {}`", def.name),
                    );
                }
                continue;
            }
            if let Some(ItemSig::Alias(t)) = self.types.items.get(&d) {
                assoc.insert(def.name.clone(), t.clone());
            }
        }
        // A type the block leaves out is the trait's default (SPEC F.8).
        let mut with = vec![self_ty.clone()];
        with.extend(trait_args.iter().cloned());
        for n in &declared_types {
            if !assoc.contains_key(n)
                && let Some(t) = self
                    .types
                    .assoc
                    .get(&(imp.trait_, n.clone()))
                    .and_then(|d| d.default.as_ref())
            {
                assoc.insert(n.clone(), t.subst(&with));
            }
        }
        // Each meets the trait's bounds on it, where the block's own
        // parameters promise their bounds.
        let params: Vec<Vec<lower::Bound>> = items
            .iter()
            .find_map(|m| {
                let ItemKind::Fn(decl) = &m.kind else { return None };
                let id = self.res.def_at(imp.file, decl.name.span)?;
                match self.types.items.get(&id)? {
                    ItemSig::Fn(sig) => Some(sig.bounds[..sig.outer.min(sig.bounds.len())].to_vec()),
                    _ => None,
                }
            })
            .unwrap_or_default();
        for n in &declared_types {
            let (Some(t), Some(decl)) = (assoc.get(n), self.types.assoc.get(&(imp.trait_, n.clone()))) else {
                continue;
            };
            for b in &decl.bounds {
                let b = b.subst(&with);
                if meets(self.types, self.res, &params, t, &b) {
                    continue;
                }
                // At the block's `type Output = ...`, or its trait's name
                // for a default.
                let named = self
                    .res
                    .impl_types
                    .get(&(imp.trait_, imp.owner))
                    .into_iter()
                    .flatten()
                    .find(|&&d| self.res.def(d).name == *n)
                    .and_then(|&d| self.res.def(d).site);
                let site = named.unwrap_or((imp.file, trait_name.span));
                let shown = t.display(self.res);
                let bound = match &b {
                    lower::Bound::Trait(d, args) if args.is_empty() => self.res.def(*d).name.clone(),
                    lower::Bound::Trait(d, args) => {
                        let a: Vec<String> = args.iter().map(|a| a.display(self.res)).collect();
                        format!("{}<{}>", self.res.def(*d).name, a.join(", "))
                    }
                    lower::Bound::Builtin(tr) => tr.name().to_string(),
                };
                let i = self.error(
                    site.0,
                    site.1,
                    format!("`{shown}` doesn't implement `{bound}`, which `{trait_}` needs of `{n}`"),
                    "doesn't meet the bound",
                );
                self.diags[i].code = Some("E0212");
                let help = if named.is_some() {
                    format!(
                        "`trait {trait_}` declares `type {n}: {bound}`; implement it for `{shown}`, or name another type"
                    )
                } else {
                    format!(
                        "`{shown}` is the trait's default for `{n}`; name another in the block: `type {n} = ...`"
                    )
                };
                self.help(i, help);
            }
        }
        let missing_types: Vec<String> = declared_types
            .iter()
            .filter(|n| !assoc.contains_key(*n))
            .map(|n| format!("`type {n} = ...`"))
            .collect();
        if !missing_types.is_empty() {
            let i = self.error(
                imp.file,
                trait_name.span,
                format!(
                    "`{ty_name}` doesn't name the associated type{} of `{trait_}`",
                    if missing_types.len() == 1 { "" } else { "s" }
                ),
                "missing an associated type",
            );
            self.help(i, format!("add {}", missing_types.join(", ")));
        }
        let mut given: Vec<&str> = Vec::new();
        for m in items {
            let ItemKind::Fn(decl) = &m.kind else { continue };
            let name = decl.name.name.as_str();
            given.push(name);
            let Some(&t) = wanted.get(name) else {
                let i = self.error(
                    imp.file,
                    decl.name.span,
                    format!("`{name}` is not a method of `{trait_}`"),
                    "not in the trait",
                );
                self.help(
                    i,
                    format!("declare it in `trait {trait_}`, or move it to `extend {ty_name} {{ ... }}`"),
                );
                continue;
            };
            let Some(id) = self.res.def_at(imp.file, decl.name.span) else {
                continue;
            };
            if let (Some(want), Some(have)) = (self.method(t), self.method(id)) {
                self.compare(&trait_, &self_ty, &trait_args, &assoc, &want, &have);
            }
        }
        let missing: Vec<DefId> = declared
            .iter()
            .copied()
            .filter(|&d| !given.contains(&self.res.def(d).name.as_str()))
            // A method with a default body may be left out.
            .filter(|&d| !self.method(d).is_some_and(|m| m.decl.has_body))
            .collect();
        if missing.is_empty() {
            return;
        }
        let names: Vec<String> = missing
            .iter()
            .map(|&d| format!("`{}`", self.res.def(d).name))
            .collect();
        let s = if missing.len() == 1 { "" } else { "s" };
        let i = self.error(
            imp.file,
            trait_name.span,
            format!(
                "`{ty_name}` doesn't implement {} of `{trait_}`: the method{s} {}",
                if missing.len() == 1 {
                    "all"
                } else {
                    "all the methods"
                },
                names.join(", ")
            ),
            &format!("missing {}", names.join(", ")),
        );
        let sigs: Vec<String> = missing
            .iter()
            .filter_map(|&d| self.method(d))
            .map(|m| format!("`{} {{ ... }}`", self.text(m.file, m.item.span).trim()))
            .collect();
        self.help(i, format!("add {}", sigs.join(", ")));
        if let Some(&d) = missing.first()
            && let Some((file, span)) = self.res.def(d).site
        {
            self.secondary(i, file, span, "declared here");
        }
    }

    /// The implementation `have` against the trait's `want`, whose `Self`
    /// is `self_ty`.
    fn compare(
        &mut self,
        trait_: &str,
        self_ty: &Ty,
        trait_args: &[Ty],
        assoc: &HashMap<String, Ty>,
        want: &Method<'a>,
        have: &Method<'a>,
    ) {
        let name = have.decl.name.name.clone();
        let span = have.decl.name.span;
        let file = have.file;
        // What the trait's signature says, in the block's terms: `Self` is
        // the type, and the method's own parameters are the block's.
        let own = have.sig.generics.len() - have.sig.outer - have.sig.assoc.len();
        let want_own = want.sig.generics.len() - want.sig.outer - want.sig.assoc.len();
        if own != want_own
            || have.sig.consts[have.sig.outer..have.sig.outer + own]
                != want.sig.consts[want.sig.outer..want.sig.outer + want_own]
        {
            let i = self.error(
                file,
                span,
                format!("`{name}` has different parameters from `{trait_}`'s"),
                "parameters differ",
            );
            self.declared(i, want);
            return;
        }
        let mut args = vec![self_ty.clone()];
        args.extend(trait_args.iter().cloned());
        args.extend((0..own).map(|k| {
            let index = have.sig.outer + k;
            let name = have.sig.generics[index].clone();
            if have.sig.consts[index] {
                Ty::Value(crate::ty::Const::Param {
                    index: index as u32,
                    name,
                })
            } else {
                Ty::Param {
                    index: index as u32,
                    name,
                }
            }
        }));
        // `Self.Output` is the block's `type Output = ...`.
        args.extend(
            want.sig
                .assoc
                .iter()
                .map(|a| assoc.get(&a.name).cloned().unwrap_or(Ty::Error)),
        );
        let show = |t: &Ty| t.display(self.res);
        if have.sig.self_param != want.sig.self_param {
            let i = self.error(
                file,
                span,
                format!(
                    "`{name}` takes {} here, but {} in `{trait_}`",
                    self_text(have.sig.self_param),
                    self_text(want.sig.self_param)
                ),
                "a different `self`",
            );
            self.declared(i, want);
            return;
        }
        if have.sig.is_async != want.sig.is_async {
            let (a, b) = if have.sig.is_async {
                ("async", "not")
            } else {
                ("not async", "async")
            };
            let i = self.error(
                file,
                span,
                format!("`{name}` is {a} here, but {b} in `{trait_}`"),
                "async differs",
            );
            self.declared(i, want);
            return;
        }
        if have.sig.params.len() != want.sig.params.len() {
            let n = want.sig.params.len();
            let i = self.error(
                file,
                span,
                format!(
                    "`{name}` takes {} parameter{} here, but {n} in `{trait_}`",
                    have.sig.params.len(),
                    if have.sig.params.len() == 1 { "" } else { "s" }
                ),
                "parameters differ",
            );
            self.declared(i, want);
            return;
        }
        for (k, ((p, have_t), (_, want_t))) in have.sig.params.iter().zip(&want.sig.params).enumerate() {
            let want_t = want_t.subst(&args);
            if *have_t != want_t && !have_t.is_error() && !want_t.is_error() {
                let at = have.decl.params.get(k).map_or(span, |p| p.ty.span);
                let i = self.error(
                    file,
                    at,
                    format!(
                        "`{p}` of `{name}` is `{}` here, but `{}` in `{trait_}`",
                        show(have_t),
                        show(&want_t)
                    ),
                    "a different type",
                );
                self.declared(i, want);
                return;
            }
        }
        let want_ret = want.sig.ret.subst(&args);
        if have.sig.ret != want_ret && !have.sig.ret.is_error() && !want_ret.is_error() {
            let at = have.decl.ret.as_ref().map_or(span, |t| t.span);
            let i = self.error(
                file,
                at,
                format!(
                    "`{name}` returns `{}` here, but `{}` in `{trait_}`",
                    show(&have.sig.ret),
                    show(&want_ret)
                ),
                "a different return type",
            );
            self.declared(i, want);
            return;
        }
        self.effects(trait_, want, have);
    }

    /// An implementation may use fewer effects than the trait declares,
    /// never more: callers rely on the trait's `uses`.
    fn effects(&mut self, trait_: &str, want: &Method<'a>, have: &Method<'a>) {
        let name = &have.decl.name.name;
        for e in &have.decl.effects {
            let effect = e.name.name.as_str();
            let declared = want.decl.effects.iter().find(|w| w.name.name == effect);
            let extra = match declared {
                None => Some(self.text(have.file, effect_span(e)).to_string()),
                // `raise(F)`: each fault type must be the trait's.
                Some(w) if effect == "raise" => {
                    let allowed: Vec<&str> = w
                        .args
                        .iter()
                        .flatten()
                        .map(|a| self.text(want.file, a.span))
                        .collect();
                    e.args
                        .iter()
                        .flatten()
                        .map(|a| self.text(have.file, a.span))
                        .find(|a| !allowed.contains(a))
                        .map(|a| format!("raise({a})"))
                }
                Some(_) => None,
            };
            let Some(extra) = extra else { continue };
            let declared: Vec<&str> = want
                .decl
                .effects
                .iter()
                .map(|w| self.text(want.file, effect_span(w)))
                .collect();
            let allows = if declared.is_empty() {
                "declares no effects".to_string()
            } else {
                format!("declares only `uses {}`", declared.join(", "))
            };
            let i = self.error(
                have.file,
                effect_span(e),
                format!("`{name}` uses `{extra}`, but `{trait_}` {allows} for it"),
                "more than the trait allows",
            );
            self.help(
                i,
                format!("an implementation can use fewer effects than its trait, never more: add `{extra}` to the trait's `{name}`, or remove it here"),
            );
            self.declared(i, want);
        }
    }

    /// Points at the trait's declaration of a method, when it's in the
    /// same file.
    fn declared(&mut self, i: usize, want: &Method<'a>) {
        self.secondary(i, want.file, want.item.span, "the trait's declaration");
    }
}

fn effect_span(e: &aether_syntax::ast::Effect) -> Span {
    match e.args.as_ref().and_then(|a| a.last()) {
        Some(last) => e.name.span.to(last.span),
        None => e.name.span,
    }
}

fn self_text(s: Option<SelfParam>) -> &'static str {
    match s {
        Some(SelfParam::Value) => "`self`",
        Some(SelfParam::Ref) => "`&self`",
        Some(SelfParam::RefVar) => "`&var self`",
        None => "no `self`",
    }
}
