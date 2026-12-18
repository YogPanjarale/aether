//! `aether query symbols <file>`: the file's outline, for an editor's
//! Outline view, breadcrumbs and "Go to Symbol" (SPEC 12.5).
//!
//! It prints a list of `{"name", "kind", "detail", "range", "selection",
//! "children"}`. `range` covers the whole declaration and `selection` its
//! name. `kind` is one of `function`, `method`, `struct`, `field`, `enum`,
//! `variant`, `constant`, `type`, `trait`, `extend`, `system`, `task`,
//! `channel`, `pool`, `heap`, `executor`, `device`, `register`, `board`,
//! `peripheral` and `packet`. `detail` is a short description: a field's
//! type, a function's parameters, a task's release.
//!
//! It only parses the file, so it works on a file with type errors, and on
//! one the parser had to skip parts of.

use aether_diag::json_str;
use aether_syntax::ast::{BoardMember, FnDecl, Ident, Item, ItemKind, Release, SelfParam, SystemMember};
use aether_syntax::{SourceFile, Span, lex, parse_file};

use super::range;

struct Symbol {
    name: String,
    kind: &'static str,
    detail: String,
    range: Span,
    selection: Span,
    children: Vec<Symbol>,
}

/// The outline of `text`, as JSON.
pub fn symbols(name: &str, text: String) -> String {
    let source = SourceFile::new(name, text);
    let (tokens, _) = lex(&source);
    let (file, _) = parse_file(&source, &tokens);
    let list: Vec<Symbol> = file
        .items
        .iter()
        .filter_map(|i| item(&source, i, false))
        .collect();
    json(&source, &list)
}

/// The source of `span` on one line: runs of spaces and line breaks become
/// one space.
fn text(source: &SourceFile, span: Span) -> String {
    source
        .slice(span)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn leaf(name: &Ident, kind: &'static str, detail: String, range: Span) -> Symbol {
    Symbol {
        name: name.name.clone(),
        kind,
        detail,
        range,
        selection: name.span,
        children: Vec::new(),
    }
}

/// `(a: Int32, b: Bool) -> Size`, with `&self` first for a method.
fn signature(source: &SourceFile, f: &FnDecl) -> String {
    let mut params: Vec<String> = Vec::new();
    match f.self_param {
        Some(SelfParam::Value) => params.push("self".into()),
        Some(SelfParam::Ref) => params.push("&self".into()),
        Some(SelfParam::RefVar) => params.push("&var self".into()),
        None => {}
    }
    for p in &f.params {
        params.push(format!("{}: {}", p.name.name, text(source, p.ty.span)));
    }
    let mut s = format!("({})", params.join(", "));
    if let Some(r) = &f.ret {
        s.push_str(&format!(" -> {}", text(source, r.span)));
    }
    if f.is_async {
        s = format!("async {s}");
    }
    s
}

fn item(source: &SourceFile, it: &Item, in_extend: bool) -> Option<Symbol> {
    let span = it.span;
    Some(match &it.kind {
        ItemKind::Fn(f) => {
            let kind = if in_extend { "method" } else { "function" };
            leaf(&f.name, kind, signature(source, f), span)
        }
        ItemKind::Const { name, ty, .. } => {
            let detail = ty.as_ref().map(|t| text(source, t.span)).unwrap_or_default();
            leaf(name, "constant", detail, span)
        }
        ItemKind::TypeAlias { name, ty } => leaf(name, "type", text(source, ty.span), span),
        ItemKind::AssocType { name, .. } => leaf(name, "type", String::new(), span),
        ItemKind::Struct { name, fields, .. } => {
            let mut s = leaf(name, "struct", String::new(), span);
            s.children = fields
                .iter()
                .map(|f| {
                    let range = Span::new(f.name.span.lo as usize, f.ty.span.hi as usize);
                    leaf(&f.name, "field", text(source, f.ty.span), range)
                })
                .collect();
            s
        }
        ItemKind::Enum { name, variants, .. } => {
            let mut s = leaf(name, "enum", String::new(), span);
            s.children = variants
                .iter()
                .map(|v| {
                    let payload: Vec<String> = v.payload.iter().map(|t| text(source, t.span)).collect();
                    let detail = if payload.is_empty() {
                        String::new()
                    } else {
                        format!("({})", payload.join(", "))
                    };
                    let hi = v.payload.last().map_or(v.name.span.hi, |t| t.span.hi);
                    leaf(
                        &v.name,
                        "variant",
                        detail,
                        Span::new(v.name.span.lo as usize, hi as usize),
                    )
                })
                .collect();
            s
        }
        ItemKind::Trait { name, items, .. } => {
            let mut s = leaf(name, "trait", String::new(), span);
            s.children = items.iter().filter_map(|i| item(source, i, true)).collect();
            s
        }
        ItemKind::Extend {
            ty, items, trait_, ..
        } => {
            // Named as written: `extend Reading` or `impl Shape for Square`.
            let name = match trait_ {
                Some(t) => format!("impl {} for {}", t.name, ty.name),
                None => format!("extend {}", ty.name),
            };
            Symbol {
                name,
                kind: "extend",
                detail: String::new(),
                range: span,
                selection: ty.span,
                children: items.iter().filter_map(|i| item(source, i, true)).collect(),
            }
        }
        ItemKind::System { name, members } => {
            let mut s = leaf(name, "system", String::new(), span);
            s.children = members.iter().filter_map(|m| member(source, m)).collect();
            s
        }
        ItemKind::Device { name, regs } => {
            let mut s = leaf(name, "device", String::new(), span);
            s.children = regs
                .iter()
                .map(|r| {
                    let mut reg = leaf(&r.name, "register", text(source, r.ty.span), r.span);
                    reg.children = r
                        .fields
                        .iter()
                        .map(|f| leaf(&f.name, "field", text(source, f.ty.span), f.span))
                        .collect();
                    reg
                })
                .collect();
            s
        }
        ItemKind::Board { name, members } => {
            let mut s = leaf(name, "board", String::new(), span);
            s.children = members
                .iter()
                .map(|m| match m {
                    BoardMember::Peripheral { name, ty, .. } => {
                        let range = Span::new(name.span.lo as usize, ty.span.hi as usize);
                        leaf(name, "peripheral", text(source, ty.span), range)
                    }
                    BoardMember::Setting { name, value } => {
                        let range = Span::new(name.span.lo as usize, value.span.hi as usize);
                        leaf(name, "constant", text(source, value.span), range)
                    }
                })
                .collect();
            s
        }
        ItemKind::Packet { name, fields } => {
            let mut s = leaf(name, "packet", String::new(), span);
            s.children = fields
                .iter()
                .map(|f| {
                    let range = Span::new(f.name.span.lo as usize, f.ty.span.hi as usize);
                    leaf(&f.name, "field", text(source, f.ty.span), range)
                })
                .collect();
            s
        }
        ItemKind::ComptimeAssert(_) | ItemKind::Error => return None,
    })
}

fn member(source: &SourceFile, m: &SystemMember) -> Option<Symbol> {
    Some(match m {
        SystemMember::Board { .. } => return None,
        SystemMember::Channel { name, ty, span } => leaf(name, "channel", text(source, ty.span), *span),
        SystemMember::Pool { name, ty, span } => leaf(name, "pool", text(source, ty.span), *span),
        SystemMember::Heap { name, ty, span } => leaf(name, "heap", text(source, ty.span), *span),
        SystemMember::Executor { name, ty, span } => leaf(name, "executor", text(source, ty.span), *span),
        SystemMember::Task(t) => {
            let detail = match &t.release {
                Release::Every(e) => format!("every {}", text(source, e.span)),
                Release::On { source: names, .. } => {
                    let names: Vec<&str> = names.iter().map(|n| n.name.as_str()).collect();
                    format!("on {}", names.join("."))
                }
                Release::Async => "async".into(),
            };
            leaf(&t.name, "task", detail, t.span)
        }
    })
}

fn json(source: &SourceFile, list: &[Symbol]) -> String {
    let items: Vec<String> = list
        .iter()
        .map(|s| {
            format!(
                "{{\"name\": {}, \"kind\": \"{}\", \"detail\": {}, \"range\": {}, \"selection\": {}, \"children\": {}}}",
                json_str(&s.name),
                s.kind,
                json_str(&s.detail),
                range(source, s.range),
                range(source, s.selection),
                json(source, &s.children)
            )
        })
        .collect();
    format!("[{}]", items.join(", "))
}
