//! `aether query complete`: what could be typed at a position (SPEC 12.5).
//!
//! After `.`, the members of what's before it: a value's fields and
//! methods, an enum's variants, a type's functions, a module's items.
//! Anywhere else, the names in scope: locals, the module's items and
//! imports, built-in names and keywords. The editor filters them by what's
//! been typed.
//!
//! Half-typed code often doesn't parse (`reading.` has no field name), so a
//! placeholder name is put at the cursor first when nothing has been typed
//! there yet.

use std::collections::HashMap;

use aether_resolve::builtins::{self, PreludeKind};
use aether_resolve::{DefId, DefKind, FileId, LocalId, LocalKind, ModuleId, Res};
use aether_syntax::ast::{Block, Expr, ExprKind, Item, ItemKind, Stmt, StmtKind, SystemMember};
use aether_syntax::token::{Keyword, TokenKind};
use aether_syntax::visit::{self, Visitor};
use aether_syntax::{SourceFile, Span};
use aether_types::{ItemSig, Ty};

use super::{
    Analysis, Member, analyse, docs, json_str, keyword_doc, member_at, prelude_doc, signature, value_type,
};

/// Put where nothing has been typed yet, so the line parses.
const PLACEHOLDER: &str = "__aether_complete";

/// One suggestion.
struct Completion {
    label: String,
    /// The editor's kind: `field`, `method`, `function`, `variable`, ...
    kind: &'static str,
    /// A line shown beside it: a type or a signature.
    detail: String,
    /// Markdown shown when it's selected: the `///` lines.
    docs: String,
    /// Which group it sorts in: locals first, keywords last.
    group: u8,
}

impl Completion {
    fn new(label: &str, kind: &'static str, detail: String, group: u8) -> Completion {
        Completion {
            label: label.to_string(),
            kind,
            detail,
            docs: String::new(),
            group,
        }
    }

    fn json(&self) -> String {
        format!(
            "{{\"label\": {}, \"kind\": \"{}\", \"detail\": {}, \"docs\": {}, \"group\": {}}}",
            json_str(&self.label),
            self.kind,
            json_str(&self.detail),
            json_str(&self.docs),
            self.group
        )
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

pub fn complete(name: &str, text: String, offset: u32) -> String {
    let offset = (offset as usize).min(text.len());
    if !text.is_char_boundary(offset) {
        return "[]".into();
    }
    // Where the word being typed starts.
    let start = text[..offset].trim_end_matches(is_word).len();
    let before = SourceFile::new(name.to_string(), text.clone());
    if in_comment_or_literal(&before, offset as u32) {
        return "[]".into();
    }
    let file = FileId(0);
    let after_dot = text[..start].ends_with('.');
    let analysed = |call: bool| {
        let mut patched = text.clone();
        // The end of the word being typed, which may go on past `offset`.
        let end = offset + patched[offset..].len() - patched[offset..].trim_start_matches(is_word).len();
        if call && !patched[end..].starts_with('(') {
            patched.insert_str(end, "()");
        }
        if start == offset && end == offset {
            patched.insert_str(offset, PLACEHOLDER);
        }
        analyse(SourceFile::new(name.to_string(), patched))
    };
    let items = if after_dot {
        let found = members(&analysed(false), file, start as u32);
        // Written as a field, a name after an iterator leaves it untyped
        // (it can't be kept); as a method call, it's typed.
        if found.is_empty() {
            members(&analysed(true), file, start as u32)
        } else {
            found
        }
    } else {
        scope(&analysed(false), file, start as u32)
    };
    let mut seen = std::collections::HashSet::new();
    let list: Vec<String> = items
        .into_iter()
        .filter(|c| c.label != PLACEHOLDER && seen.insert(c.label.clone()))
        .map(|c| c.json())
        .collect();
    format!("[{}]", list.join(", "))
}

/// Whether `offset` is in a `//` comment or inside a string or character
/// literal, where nothing should be suggested.
fn in_comment_or_literal(source: &SourceFile, offset: u32) -> bool {
    let (tokens, _) = aether_syntax::lexer::lex(source);
    if tokens.iter().any(|t| {
        t.span.lo < offset
            && offset < t.span.hi
            && matches!(
                t.kind,
                TokenKind::Str(_) | TokenKind::Char(_) | TokenKind::Bytes(_)
            )
    }) {
        return true;
    }
    // A comment isn't a token: look for `//` after the last token before
    // `offset` on its line.
    let line = source.text[..offset as usize].rfind('\n').map_or(0, |i| i + 1) as u32;
    let from = tokens
        .iter()
        .filter(|t| t.span.hi <= offset && t.span.hi >= line)
        .map(|t| t.span.hi)
        .max()
        .unwrap_or(line);
    source.text[from as usize..offset as usize].contains("//")
}

// ---- after `.` --------------------------------------------------------------

fn members(a: &Analysis, file: FileId, start: u32) -> Vec<Completion> {
    let (Some(res), Some(types)) = (a.res.as_ref(), a.types.as_ref()) else {
        return Vec::new();
    };
    let base = match member_at(a, file, start) {
        Some(Member::Field(base, _) | Member::Method(base, _)) => base,
        _ => return Vec::new(),
    };
    // Another module's private fields and methods aren't offered.
    let here = a.program.file(file).module;
    let visible = |d: DefId, is_pub: bool| is_pub || res.def(d).module == here;
    // A path before the dot: a type, an enum or a module.
    if let Some((span, r)) = res.name_at(file, base.hi.saturating_sub(1))
        && span == base
    {
        match r {
            Res::Def(d) | Res::SelfType(d) if !matches!(res.def(d).kind, DefKind::Const) => {
                return statics(a, d, here);
            }
            // `owns adc = board.`
            Res::Board => {
                let b = aether_types::check::Builtins { types, res };
                let t = b.board().unwrap_or(Ty::Error);
                return b
                    .peripherals(&t)
                    .into_iter()
                    .map(|(n, ty)| Completion::new(&n, "field", ty.to_string(), 0))
                    .collect();
            }
            // `log.`, `clock.`; `Vec.`, `UInt8.`
            Res::Prelude(p) => {
                let service = aether_types::check::SERVICE_FUNCTIONS
                    .iter()
                    .find(|(s, _)| *s == p.name);
                let fs = match service {
                    Some((_, fs)) => *fs,
                    None => aether_types::check::type_functions(p.name),
                };
                return fs
                    .iter()
                    .map(|(n, sig)| Completion::new(n, "function", sig.to_string(), 1))
                    .collect();
            }
            Res::Module(m) => {
                let own = here == m;
                let mut out: Vec<Completion> = res.items[m.0 as usize]
                    .values()
                    .filter(|d| own || res.def(**d).is_pub)
                    .map(|d| item(a, *d, 1))
                    .collect();
                out.sort_by(|x, y| x.label.cmp(&y.label));
                return out;
            }
            _ => {}
        }
    }
    // The expression's type, or failing that a local's own: a system's
    // channels and an `owns` clause aren't always recorded as expressions.
    let local = match res.name_at(file, base.hi.saturating_sub(1)) {
        Some((span, Res::Local(l))) if span == base => types.locals.get(&l).cloned(),
        _ => None,
    };
    let Some(mut t) = value_type(a, file, base).or(local) else {
        return Vec::new();
    };
    while let Ty::Slot(inner, _) | Ty::Ref { inner, .. } | Ty::Owned(inner) | Ty::Box(inner, _) = t {
        t = *inner;
    }
    let mut out = Vec::new();
    match &t {
        Ty::Adt(id, args) => {
            match types.items.get(id) {
                Some(ItemSig::Struct(fields)) => {
                    for f in fields.iter().filter(|f| visible(*id, f.is_pub)) {
                        let mut c = Completion::new(&f.name, "field", f.ty.subst(args).display(res), 0);
                        c.docs = field_docs(a, *id, &f.name);
                        out.push(c);
                    }
                }
                Some(ItemSig::Packet(fields)) => {
                    for f in fields {
                        out.push(Completion::new(&f.name, "field", String::new(), 0));
                    }
                }
                Some(ItemSig::Board(fields)) => {
                    for (n, ty) in fields {
                        out.push(Completion::new(n, "field", ty.display(res), 0));
                    }
                }
                _ => {}
            }
            out.extend(methods(a, *id, true, here));
            // A trait's methods the `impl` doesn't write: its defaults.
            for imp in res.impls.iter().filter(|i| i.owner == *id) {
                out.extend(methods(a, imp.trait_, true, here));
            }
        }
        Ty::Dyn(trait_) => out.extend(methods(a, *trait_, true, here)),
        // `t.` where `T: Shape`: the bounds' methods.
        Ty::Param { index, .. } => {
            for b in param_bounds(a, file, start, *index as usize) {
                out.extend(methods(a, b, true, here));
            }
        }
        // `readings.`: its two ends.
        Ty::Channel { .. } => {
            out.push(Completion::new("tx", "field", "the sending end".into(), 0));
            out.push(Completion::new("rx", "field", "the receiving end".into(), 0));
        }
        Ty::Builtin(_) => {
            let b = aether_types::check::Builtins { types, res };
            for (n, ty) in b.peripherals(&t) {
                out.push(Completion::new(&n, "field", ty.to_string(), 0));
            }
        }
        _ => {}
    }
    let b = aether_types::check::Builtins { types, res };
    for name in b.names(&t) {
        let detail = b.signature(&t, name).unwrap_or_default();
        out.push(Completion::new(name, "method", detail, 1));
    }
    out
}

/// An enum's variants and a type's functions that take no `self`:
/// `Answer.Line`, `Reading.new`.
fn statics(a: &Analysis, d: DefId, here: ModuleId) -> Vec<Completion> {
    let (Some(res), Some(types)) = (a.res.as_ref(), a.types.as_ref()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(ItemSig::Enum(variants)) = types.items.get(&d) {
        for v in variants {
            let payload: Vec<String> = v.payload.iter().map(|t| t.display(res)).collect();
            let detail = if payload.is_empty() {
                res.def(d).name.clone()
            } else {
                format!("{}({})", res.def(d).name, payload.join(", "))
            };
            out.push(Completion::new(&v.name, "enumMember", detail, 0));
        }
    }
    out.extend(methods(a, d, false, here));
    for imp in res.impls.iter().filter(|i| i.owner == d) {
        out.extend(methods(a, imp.trait_, false, here));
    }
    if has_default(a, d) {
        out.push(Completion::new(
            "default",
            "function",
            "fn default() -> Self".into(),
            1,
        ));
    }
    out
}

/// Whether a type has `default()`: `@derive(Default)` or `impl Default`.
fn has_default(a: &Analysis, d: DefId) -> bool {
    let Some(res) = a.res.as_ref() else { return false };
    if res.default_impls.contains_key(&d) {
        return true;
    }
    let Some(path) = res.def(d).item else { return false };
    a.program.file(path.file).ast.items[path.index]
        .attrs
        .iter()
        .any(|at| {
            at.name.name == "derive"
                && at
                    .args
                    .iter()
                    .any(|arg| matches!(&arg.value.kind, ExprKind::Name(i) if i.name == "Default"))
        })
}

/// The traits bounding the `index`th type parameter of the function
/// around `offset`.
fn param_bounds(a: &Analysis, file: FileId, offset: u32, index: usize) -> Vec<DefId> {
    let (Some(res), Some(types)) = (a.res.as_ref(), a.types.as_ref()) else {
        return Vec::new();
    };
    let f = a.program.file(file);
    let around = res
        .defs
        .iter()
        .enumerate()
        .filter(|(_, d)| {
            matches!(
                d.kind,
                DefKind::Fn | DefKind::Method { .. } | DefKind::TraitMethod { .. }
            )
        })
        .filter_map(|(i, d)| {
            let path = d.item?;
            if path.file != file {
                return None;
            }
            let mut it = &f.ast.items[path.index];
            if let (ItemKind::Extend { items, .. } | ItemKind::Trait { items, .. }, Some(m)) =
                (&it.kind, path.member)
            {
                it = &items[m];
            }
            (it.span.lo <= offset && offset <= it.span.hi)
                .then_some((it.span.hi - it.span.lo, DefId(i as u32)))
        })
        .min_by_key(|(len, _)| *len)
        .map(|(_, d)| d);
    let Some(Some(ItemSig::Fn(sig))) = around.map(|d| types.items.get(&d)) else {
        return Vec::new();
    };
    sig.bounds
        .get(index)
        .into_iter()
        .flatten()
        .filter_map(|b| match b {
            aether_types::Bound::Trait(t, _) => Some(*t),
            _ => None,
        })
        .collect()
}

/// A type's or trait's methods, those taking `self` or those not, that
/// module `here` can call: an `extend` block's from another module only if
/// they're `pub`. A trait's methods are as visible as the trait.
fn methods(a: &Analysis, d: DefId, with_self: bool, here: ModuleId) -> Vec<Completion> {
    let (Some(res), Some(types)) = (a.res.as_ref(), a.types.as_ref()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for m in res.methods.get(&d).into_iter().flatten() {
        let Some(ItemSig::Fn(sig)) = types.items.get(m) else {
            continue;
        };
        let def = res.def(*m);
        let callable = def.is_pub || def.module == here || !matches!(def.kind, DefKind::Method { .. });
        if sig.self_param.is_some() == with_self && callable {
            let kind = if with_self { "method" } else { "function" };
            out.push(item_with(a, *m, kind, 1));
        }
    }
    out
}

/// A struct field's own `///` lines.
fn field_docs(a: &Analysis, d: DefId, name: &str) -> String {
    let Some(res) = a.res.as_ref() else {
        return String::new();
    };
    let Some(path) = res.def(d).item else {
        return String::new();
    };
    let f = a.program.file(path.file);
    let ItemKind::Struct { fields, .. } = &f.ast.items[path.index].kind else {
        return String::new();
    };
    let Some(field) = fields.iter().find(|x| x.name.name == name) else {
        return String::new();
    };
    let lo = field.name.span.lo as usize;
    let start = f.source.text[..lo].rfind('\n').map_or(0, |i| i + 1);
    if f.source.text[start..lo].trim().is_empty() {
        docs(&f.source, start)
    } else {
        String::new()
    }
}

// ---- names in scope ---------------------------------------------------------

fn scope(a: &Analysis, file: FileId, start: u32) -> Vec<Completion> {
    // A field's name in a struct literal: the fields not written yet.
    if let Some(fields) = literal_fields(a, file, start) {
        return fields;
    }
    let mut out = Vec::new();
    if let Some(res) = a.res.as_ref() {
        out.extend(locals(a, file, start));
        let module = a.program.file(file).module;
        let mut names: Vec<(&String, Res)> = res.scopes[module.0 as usize]
            .iter()
            .map(|(n, b)| (n, b.res))
            .collect();
        names.sort_by(|x, y| x.0.cmp(y.0));
        for (name, r) in names {
            match r {
                Res::Def(d) => {
                    let mut c = item(a, d, 1);
                    c.label = name.clone();
                    out.push(c);
                }
                Res::Module(m) => {
                    let full = &a.program.module(m).name;
                    out.push(Completion::new(name, "module", format!("module {full}"), 1));
                }
                _ => {}
            }
        }
    }
    for name in builtins::prelude_names() {
        let kind = match builtins::prelude(name)
            .or_else(|| builtins::prelude_value(name))
            .map(|p| p.kind)
        {
            Some(PreludeKind::Type) => "struct",
            Some(PreludeKind::Value) => "enumMember",
            Some(PreludeKind::Service) => "module",
            Some(PreludeKind::Fn) => "function",
            None => "value",
        };
        let mut c = Completion::new(name, kind, "built-in".into(), 2);
        c.docs = prelude_doc(name).unwrap_or_default().to_string();
        out.push(c);
    }
    for k in Keyword::ALL {
        let word = k.as_str();
        let mut c = Completion::new(word, "keyword", String::new(), 3);
        c.docs = keyword_doc(word).unwrap_or_default().to_string();
        out.push(c);
    }
    out
}

/// The parts of a program that limit where a local can be seen: items,
/// tasks, blocks, and the expressions that bind names for their bodies.
/// And `lets`: a `let` statement's names, which its own value can't see.
struct Regions(Vec<Span>, Vec<(Span, Span)>);

impl Visitor for Regions {
    fn visit_stmt(&mut self, s: &Stmt) {
        if let StmtKind::Let { pat, .. } = &s.kind {
            self.1.push((pat.span, s.span));
        }
        visit::walk_stmt(self, s);
    }

    fn visit_block(&mut self, b: &Block) {
        self.0.push(b.span);
        visit::walk_block(self, b);
    }

    fn visit_expr(&mut self, e: &Expr) {
        if let ExprKind::For { .. }
        | ExprKind::Match { .. }
        | ExprKind::If { .. }
        | ExprKind::While { .. }
        | ExprKind::Closure(_) = &e.kind
        {
            self.0.push(e.span);
        }
        visit::walk_expr(self, e);
    }
}

fn regions_in(v: &mut Regions, items: &[Item]) {
    for item in items {
        match &item.kind {
            ItemKind::Fn(decl) => {
                v.0.push(item.span);
                v.visit_block(&decl.body);
            }
            ItemKind::Extend { items, .. } | ItemKind::Trait { items, .. } => regions_in(v, items),
            ItemKind::System { members, .. } => {
                v.0.push(item.span);
                for m in members {
                    if let SystemMember::Task(t) = m {
                        v.0.push(t.span);
                        for o in &t.owns {
                            v.visit_expr(&o.value);
                        }
                        for s in &t.state {
                            v.visit_expr(&s.value);
                        }
                        v.visit_block(&t.body);
                    }
                }
            }
            _ => v.0.push(item.span),
        }
    }
}

/// The locals that can be seen at `start`: declared before it, in every
/// region that holds their declaration. A later one shadows an earlier one
/// with the same name.
fn locals(a: &Analysis, file: FileId, start: u32) -> Vec<Completion> {
    let Some(res) = a.res.as_ref() else {
        return Vec::new();
    };
    let mut regions = Regions(Vec::new(), Vec::new());
    regions_in(&mut regions, &a.program.file(file).ast.items);
    let holds = |s: &Span, at: u32| s.lo <= at && at <= s.hi;
    let mut seen: HashMap<&str, (u32, usize)> = HashMap::new();
    for (i, l) in res.locals.iter().enumerate() {
        if l.file != file || l.span.hi > start || l.name == PLACEHOLDER {
            continue;
        }
        let visible = regions.0.iter().all(|r| !holds(r, l.span.lo) || holds(r, start))
            && !regions
                .1
                .iter()
                .any(|(pat, stmt)| holds(pat, l.span.lo) && holds(stmt, start));
        if visible && seen.get(l.name.as_str()).is_none_or(|(lo, _)| *lo < l.span.lo) {
            seen.insert(&l.name, (l.span.lo, i));
        }
    }
    let mut found: Vec<(u32, usize)> = seen.into_values().collect();
    // Nearest first.
    found.sort_by_key(|x| std::cmp::Reverse(x.0));
    found
        .into_iter()
        .map(|(_, i)| {
            let l = &res.locals[i];
            let ty = a
                .types
                .as_ref()
                .and_then(|t| t.locals.get(&LocalId(i as u32)))
                .map(|t| t.display(res));
            let kind = match l.kind {
                LocalKind::TypeParam { .. } | LocalKind::ConstParam { .. } => "typeParameter",
                _ => "variable",
            };
            let detail = match ty {
                Some(t) => format!("{} {}: {t}", l.kind.describe(), l.name),
                None => format!("{} {}", l.kind.describe(), l.name),
            };
            Completion::new(&l.name, kind, detail, 0)
        })
        .collect()
}

/// An item, with its kind, a short description and its docs.
fn item(a: &Analysis, d: DefId, group: u8) -> Completion {
    let kind = match a.res.as_ref().map(|r| r.def(d).kind) {
        Some(DefKind::Fn) => "function",
        Some(DefKind::Method { .. } | DefKind::TraitMethod { .. }) => "method",
        Some(DefKind::Const) => "constant",
        Some(DefKind::Struct | DefKind::Packet | DefKind::Device | DefKind::Board | DefKind::TypeAlias) => {
            "struct"
        }
        Some(DefKind::Enum) => "enum",
        Some(DefKind::Trait) => "interface",
        Some(DefKind::System) => "module",
        _ => "value",
    };
    item_with(a, d, kind, group)
}

fn item_with(a: &Analysis, d: DefId, kind: &'static str, group: u8) -> Completion {
    let res = a.res.as_ref().expect("resolved");
    let def = res.def(d);
    let Some(path) = def.item else {
        return Completion::new(&def.name, kind, def.kind.describe().into(), group);
    };
    let f = a.program.file(path.file);
    let mut it = &f.ast.items[path.index];
    if let (ItemKind::Extend { items, .. } | ItemKind::Trait { items, .. }, Some(m)) = (&it.kind, path.member)
    {
        it = &items[m];
    }
    let text = f.source.slice(it.span);
    let detail = match def.kind {
        DefKind::Fn | DefKind::Method { .. } | DefKind::TraitMethod { .. } | DefKind::Const => {
            signature(text).split_whitespace().collect::<Vec<_>>().join(" ")
        }
        k => format!("{} {}", k.describe(), def.name),
    };
    let mut c = Completion::new(&def.name, kind, detail, group);
    c.docs = docs(&f.source, it.span.lo as usize);
    c
}

/// Finds the struct literal whose field name is at `offset`.
struct LiteralFinder {
    offset: u32,
    /// The literal's type expression, and the fields written elsewhere in it.
    found: Option<(Span, Vec<String>)>,
}

impl Visitor for LiteralFinder {
    fn visit_expr(&mut self, e: &Expr) {
        if let ExprKind::Struct { ty, fields } = &e.kind
            && fields
                .iter()
                .any(|f| f.name.span.lo <= self.offset && self.offset <= f.name.span.hi)
        {
            let others = fields
                .iter()
                .filter(|f| !(f.name.span.lo <= self.offset && self.offset <= f.name.span.hi))
                .map(|f| f.name.name.clone())
                .collect();
            self.found = Some((ty.span, others));
        }
        visit::walk_expr(self, e);
    }
}

fn literal_fields(a: &Analysis, file: FileId, offset: u32) -> Option<Vec<Completion>> {
    let (res, types) = (a.res.as_ref()?, a.types.as_ref()?);
    let mut f = LiteralFinder { offset, found: None };
    for item in &a.program.file(file).ast.items {
        literal_items(&mut f, item);
    }
    let (ty, written) = f.found?;
    let (span, r) = res.name_at(file, ty.hi.saturating_sub(1))?;
    let (Res::Def(d) | Res::SelfType(d)) = r else {
        return None;
    };
    if span.hi != ty.hi {
        return None;
    }
    let Some(ItemSig::Struct(fields)) = types.items.get(&d) else {
        return None;
    };
    let here = a.program.file(file).module;
    Some(
        fields
            .iter()
            .filter(|x| !written.contains(&x.name) && (x.is_pub || res.def(d).module == here))
            .map(|x| {
                let mut c = Completion::new(&x.name, "field", x.ty.display(res), 0);
                c.docs = field_docs(a, d, &x.name);
                c
            })
            .collect(),
    )
}

fn literal_items(v: &mut LiteralFinder, item: &Item) {
    match &item.kind {
        ItemKind::Fn(decl) => v.visit_block(&decl.body),
        ItemKind::Extend { items, .. } | ItemKind::Trait { items, .. } => {
            for i in items {
                literal_items(v, i);
            }
        }
        ItemKind::Const { value, .. } => v.visit_expr(value),
        ItemKind::System { members, .. } => {
            for m in members {
                if let SystemMember::Task(t) = m {
                    for s in &t.state {
                        v.visit_expr(&s.value);
                    }
                    v.visit_block(&t.body);
                }
            }
        }
        _ => {}
    }
}
