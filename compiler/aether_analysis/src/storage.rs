//! Where a borrow may be held in M1 (SPEC.md 9.2): in a parameter or a
//! local, by itself. Returning a borrow, or keeping one in a struct, enum,
//! tuple, array, `Option`, `Result`, collection, channel, pool or task
//! `state`, comes after M1 (`E0190`). Lowered types are checked, so an
//! alias can't hide a borrow.

use aether_diag::Diagnostic;
use aether_resolve::{DefKind, FileId, LocalKind, Program, Resolution};
use aether_syntax::Span;
use aether_syntax::ast::{ItemKind, Type};
use aether_types::{ItemSig, Ty, Types};

/// The thing holding a borrow inside `t`, if any. `inside` is what `t`
/// itself is kept in; `None` for a binding, where a borrow is allowed.
fn held(t: &Ty, inside: Option<&'static str>) -> Option<&'static str> {
    match t {
        Ty::Ref { inner, .. } => inside.or_else(|| held(inner, None)),
        Ty::Tuple(ts) => ts.iter().find_map(|t| held(t, Some("a tuple"))),
        Ty::Array(t, _) | Ty::Slice(t) => held(t, Some("an array")),
        Ty::Option(t) => held(t, Some("an `Option`")),
        Ty::Result(a, b) => held(a, Some("a `Result`")).or_else(|| held(b, Some("a `Result`"))),
        Ty::Full(t) | Ty::OutOfMemory(t) => held(t, Some("a `Result`")),
        Ty::List(t, _) => held(t, Some("a collection")),
        Ty::Box(t, _) => held(t, Some("a `Box`")),
        Ty::Slot(t, _) => held(t, Some("a `Slot`")),
        Ty::Map(k, v, _) => held(k, Some("a collection")).or_else(|| held(v, Some("a collection"))),
        Ty::Vec(t, _) | Ty::Ring(t, _) => held(t, Some("a collection")),
        Ty::Channel { elem, .. } => held(elem, Some("a channel")),
        Ty::PerCore(c) => held(c, inside),
        Ty::Pool(t, _) | Ty::Owned(t) => held(t, Some("a pool")),
        _ => None,
    }
}

/// Whether `t` holds a closure that borrows (`&fn(...)`, SPEC F.9).
fn closure(t: &Ty) -> bool {
    match t {
        Ty::Ref { inner, .. } => matches!(**inner, Ty::Fn { .. }) || closure(inner),
        Ty::Tuple(ts) | Ty::Adt(_, ts) => ts.iter().any(closure),
        Ty::Array(t, _)
        | Ty::Slice(t)
        | Ty::Option(t)
        | Ty::Full(t)
        | Ty::OutOfMemory(t)
        | Ty::List(t, _)
        | Ty::Vec(t, _)
        | Ty::Ring(t, _)
        | Ty::Channel { elem: t, .. }
        | Ty::Pool(t, _)
        | Ty::Owned(t)
        | Ty::Box(t, _) => closure(t),
        Ty::Result(a, b) | Ty::Map(a, b, _) => closure(a) || closure(b),
        _ => false,
    }
}

/// The help for a borrow kept where it can't be: for a closure, to keep a
/// function value instead.
fn help<'h>(t: &Ty, other: &'h str) -> &'h str {
    if closure(t) {
        "a closure that borrows can only be passed to a call or kept in a local; use `fn(...)` for a function, or a closure that uses nothing from around it"
    } else {
        other
    }
}

/// Whether a value of type `t` holds a function value (SPEC F.9),
/// looking into structs and enums.
fn holds_fn(types: &Types, t: &Ty, depth: u32) -> bool {
    if depth > 16 {
        return false;
    }
    let inner = |t: &Ty| holds_fn(types, t, depth + 1);
    match t {
        Ty::Fn { .. } => true,
        Ty::Tuple(ts) => ts.iter().any(inner),
        Ty::Array(t, _)
        | Ty::Option(t)
        | Ty::Full(t)
        | Ty::OutOfMemory(t)
        | Ty::Vec(t, _)
        | Ty::Ring(t, _)
        | Ty::List(t, _)
        | Ty::Channel { elem: t, .. }
        | Ty::Pool(t, _)
        | Ty::Owned(t)
        | Ty::Box(t, _) => inner(t),
        Ty::Result(a, b) | Ty::Map(a, b, _) => inner(a) || inner(b),
        Ty::Adt(d, args) => match types.items.get(d) {
            Some(ItemSig::Struct(fs)) => fs.iter().any(|f| inner(&f.ty.subst(args))),
            Some(ItemSig::Enum(vs)) => vs.iter().any(|v| v.payload.iter().any(|p| inner(&p.subst(args)))),
            _ => false,
        },
        _ => false,
    }
}

/// The first part of `t` that points into one process's memory, which a
/// channel between cores can't carry (SPEC E.21): a reference, a heap
/// value, a pool slot or a function value.
fn process_local(types: &Types, t: &Ty, depth: u32) -> Option<&'static str> {
    if depth > 16 {
        return None;
    }
    let inner = |t: &Ty| process_local(types, t, depth + 1);
    match t {
        Ty::Ref { .. } | Ty::Slice(_) => Some("a reference"),
        Ty::List(..) => Some("a `List`"),
        Ty::Text(_) => Some("a `Text`"),
        Ty::Map(..) => Some("a `HashMap`"),
        Ty::Box(..) => Some("a `Box`"),
        Ty::Owned(_) => Some("a pool slot"),
        Ty::Fn { .. } | Ty::Dyn(_) | Ty::Slot(..) => Some("a function value or trait object"),
        Ty::Tuple(ts) => ts.iter().find_map(inner),
        Ty::Array(t, _)
        | Ty::Option(t)
        | Ty::Full(t)
        | Ty::OutOfMemory(t)
        | Ty::Vec(t, _)
        | Ty::Ring(t, _) => inner(t),
        Ty::Result(a, b) => inner(a).or_else(|| inner(b)),
        Ty::Adt(d, args) => match types.items.get(d) {
            Some(ItemSig::Struct(fs)) => fs.iter().find_map(|f| inner(&f.ty.subst(args))),
            Some(ItemSig::Enum(vs)) => vs
                .iter()
                .find_map(|v| v.payload.iter().find_map(|p| inner(&p.subst(args)))),
            _ => None,
        },
        _ => None,
    }
}

struct Storage<'a> {
    program: &'a Program,
    res: &'a Resolution,
    diags: Vec<Diagnostic>,
}

impl Storage<'_> {
    fn error(&mut self, file: FileId, span: Span, message: String, label: String, help: &str) {
        let d = Diagnostic::error(message).with_code("E0190");
        let d = self.program.file(file).source.primary(d, span, label);
        self.diags.push(
            d.note("returning borrows, and keeping them in structs, enums, tuples and collections, are not supported yet")
                .help(help),
        );
    }

    fn field(&mut self, file: FileId, written: &Type, t: &Ty, owner: &'static str) {
        if let Some(in_) = held(t, Some(owner)) {
            let shown = t.display(self.res);
            self.error(
                file,
                written.span,
                format!("{in_} can't hold a borrow yet"),
                format!("`{shown}` holds a borrow"),
                help(t, "store the value itself, or an index or key to find it"),
            );
        }
    }
}

pub(crate) fn check(program: &Program, res: &Resolution, types: &Types) -> Vec<Diagnostic> {
    let mut st = Storage {
        program,
        res,
        diags: Vec::new(),
    };
    for (id, def) in res.defs.iter().enumerate() {
        let Some(path) = def.item else { continue };
        let Some(sig) = types.items.get(&aether_resolve::DefId(id as u32)) else {
            continue;
        };
        let item = &program.file(path.file).ast.items[path.index];
        let item = match (&item.kind, path.member) {
            (ItemKind::Extend { items, .. }, Some(m)) => &items[m],
            _ => item,
        };
        match (&item.kind, sig) {
            (ItemKind::Struct { fields, .. }, ItemSig::Struct(sigs)) => {
                for (f, s) in fields.iter().zip(sigs) {
                    st.field(path.file, &f.ty, &s.ty, "a struct");
                }
            }
            (ItemKind::Enum { variants, .. }, ItemSig::Enum(sigs)) => {
                for (v, s) in variants.iter().zip(sigs) {
                    for (w, t) in v.payload.iter().zip(&s.payload) {
                        st.field(path.file, w, t, "an enum");
                    }
                }
            }
            (ItemKind::Packet { fields, .. }, ItemSig::Packet(sigs)) => {
                for (f, s) in fields.iter().zip(sigs) {
                    st.field(path.file, &f.ty, &s.ty, "a packet");
                }
            }
            (ItemKind::Fn(decl), ItemSig::Fn(sig))
                if matches!(def.kind, DefKind::Fn | DefKind::Method { .. }) =>
            {
                if let (Some(w), Some(_)) = (&decl.ret, held(&sig.ret, Some("a return value"))) {
                    let shown = sig.ret.display(res);
                    st.error(
                        path.file,
                        w.span,
                        format!("`{}` can't return a borrow yet", decl.name.name),
                        format!("`{shown}` holds a borrow"),
                        help(
                            &sig.ret,
                            "return the value itself, or take a `&var` parameter and write the result into it",
                        ),
                    );
                }
            }
            _ => {}
        }
    }
    // Every binding, parameter and system name, with its checked type.
    let mut locals: Vec<_> = types.locals.iter().collect();
    locals.sort_by_key(|(l, _)| l.0);
    for (&l, t) in locals {
        let local = res.local(l);
        let inside = match local.kind {
            LocalKind::Binding { .. } | LocalKind::Param => None,
            LocalKind::Channel | LocalKind::Pool | LocalKind::Heap | LocalKind::Executor => Some("a system"),
            LocalKind::Owns => Some("a task's `owns`"),
            LocalKind::State => Some("a task's `state`"),
            LocalKind::TypeParam { .. } | LocalKind::ConstParam { .. } => None,
        };
        if let Some(in_) = held(t, inside) {
            let shown = t.display(res);
            st.error(
                local.file,
                local.span,
                format!("{in_} can't hold a borrow yet"),
                format!("`{}` has type `{shown}`", local.name),
                help(t, "keep each borrow in its own binding"),
            );
        } else if let Ty::PerCore(c) = t
            && let Ty::Channel {
                overflow: aether_types::Overflow::Block,
                ..
            } = &**c
        {
            let d =
                Diagnostic::error("a channel between cores can't have `overflow = block` yet".to_string())
                    .with_code("E0407");
            let d = program
                .file(local.file)
                .source
                .primary(d, local.span, "a `PerCore` channel");
            st.diags.push(
                d.note("a send would have to wait for another core to make room, which isn't modelled yet")
                    .help("use `overflow = reject`, and try again later when `send` gives the item back, or `overflow = drop_oldest`"),
            );
        } else if let Ty::PerCore(c) = t
            && let Ty::Channel { elem, .. } | Ty::Replies(elem, _) = &**c
            && let Some(what) = process_local(types, elem, 0)
        {
            let shown = elem.display(res);
            let d = Diagnostic::error(if matches!(**c, Ty::Replies(..)) {
                format!("a reply between cores can't carry {what}, and its answers are `{shown}`")
            } else {
                format!("a channel between cores can't carry {what}, and its items are `{shown}`")
            })
            .with_code("E0407");
            let d = program
                .file(local.file)
                .source
                .primary(d, local.span, "a `PerCore` channel");
            st.diags.push(
                d.note("each core is a process of its own: an item is copied to the other core, where an address in it would mean nothing")
                    .help("send plain data: numbers, `Bool`s, arrays, and structs and enums of them"),
            );
        } else if matches!(
            local.kind,
            LocalKind::Channel | LocalKind::Pool | LocalKind::State | LocalKind::Owns
        ) && holds_fn(types, t, 0)
        {
            // A task's effects are counted where a function value is made:
            // in its body. One passed to another task would run there, and
            // one made for its `state` would run in a body that didn't make it.
            let what = match local.kind {
                LocalKind::Channel => "a channel",
                LocalKind::Pool => "a pool",
                LocalKind::State => "a task's `state`",
                _ => "a task's `owns`",
            };
            let shown = t.display(res);
            let d = Diagnostic::error(format!("{what} can't hold function values yet")).with_code("E0190");
            let d = program.file(local.file).source.primary(
                d,
                local.span,
                format!(
                    "`{}` has type `{shown}`, which holds a function value",
                    local.name
                ),
            );
            st.diags.push(
                d.note("a function value's effects are counted in the task body that makes it")
                    .help("keep data instead, and choose what to call in the task body, for example with a `match` on an enum"),
            );
        }
    }
    st.diags
}
