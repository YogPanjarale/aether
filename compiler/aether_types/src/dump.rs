//! Every item's signature in source order, for tests and for
//! `aether debug types`.

use std::fmt::Write as _;

use aether_resolve::{FileId, LocalId, LocalKind, Program, Res, Resolution};
use aether_syntax::ast::{ItemKind, SelfParam, SystemMember};

use crate::lower::{ItemSig, Types};

pub fn dump(program: &Program, res: &Resolution, types: &Types) -> String {
    let mut out = String::new();
    for (f, file) in program.files.iter().enumerate() {
        let fid = FileId(f as u32);
        let _ = writeln!(out, "--- {}", file.source.name);
        for item in &file.ast.items {
            match &item.kind {
                ItemKind::Extend { ty, items, .. } => {
                    for m in items {
                        if let ItemKind::Fn(decl) = &m.kind {
                            let line = sig_of(
                                res,
                                types,
                                fid,
                                decl.name.span,
                                &format!("{}.{}", ty.name, decl.name.name),
                            );
                            out.push_str(&line);
                            out.push_str(&bindings(res, types, fid, decl.body.span));
                        }
                    }
                }
                ItemKind::System { name, members } => {
                    let budget = res
                        .def_at(fid, name.span)
                        .and_then(|id| types.consts.budgets.get(&id));
                    match budget {
                        Some(b) => {
                            let show = |v: Option<u64>| v.map_or("-".to_string(), |v| format!("{v} B"));
                            let _ = writeln!(
                                out,
                                "system {} budget stack {}, pool {}, static {}",
                                name.name,
                                show(b.stack),
                                show(b.pool),
                                show(b.static_)
                            );
                        }
                        None => {
                            let _ = writeln!(out, "system {}", name.name);
                        }
                    }
                    for m in members {
                        let local = |span| match res.get(fid, span) {
                            Some(Res::Local(l)) => types.locals.get(&l).map(|t| t.display(res)),
                            _ => None,
                        };
                        match m {
                            SystemMember::Channel { name, .. } => {
                                let t = local(name.span).unwrap_or_default();
                                let _ = writeln!(out, "    channel {}: {t}", name.name);
                            }
                            SystemMember::Pool { name, .. } => {
                                let t = local(name.span).unwrap_or_default();
                                let _ = writeln!(out, "    pool {}: {t}", name.name);
                            }
                            SystemMember::Heap { name, .. } => {
                                let t = local(name.span).unwrap_or_default();
                                let _ = writeln!(out, "    heap {}: {t}", name.name);
                            }
                            SystemMember::Executor { name, ty, .. } => {
                                let cores = match crate::attrs::executor_cores(ty) {
                                    Ok(crate::attrs::Cores::All) => "all".to_string(),
                                    Ok(crate::attrs::Cores::N(n)) => n.to_string(),
                                    Err(_) => "?".to_string(),
                                };
                                let _ = writeln!(
                                    out,
                                    "    executor {}: ThreadPerCore<cores = {cores}>",
                                    name.name
                                );
                            }
                            SystemMember::Task(task) => {
                                if let Some(c) = types.consts.tasks.get(&(fid, task.name.span.lo)) {
                                    let ns =
                                        |v: Option<i64>| v.map(|n| crate::consts::duration(n as f64 / 1e9));
                                    let mut parts = Vec::new();
                                    if let Some(p) = ns(c.period_ns) {
                                        parts.push(format!("every {p}"));
                                    }
                                    if let Some(p) = ns(c.min_interval_ns) {
                                        parts.push(format!("min_interval {p}"));
                                    }
                                    if let Some(p) = ns(c.deadline_ns) {
                                        parts.push(format!("deadline {p}"));
                                    }
                                    if let Some(p) = c.priority {
                                        parts.push(format!("priority {p}"));
                                    }
                                    if let Some(p) = ns(c.wcet_ns) {
                                        parts.push(format!("wcet {p}"));
                                    }
                                    let _ =
                                        writeln!(out, "    task {}: {}", task.name.name, parts.join(", "));
                                }
                                for s in &task.state {
                                    let t = local(s.name.span).unwrap_or_default();
                                    let _ = writeln!(
                                        out,
                                        "    task {} state {}: {t}",
                                        task.name.name, s.name.name
                                    );
                                }
                                for o in &task.owns {
                                    if let Some(t) = local(o.name.span) {
                                        let _ = writeln!(
                                            out,
                                            "    task {} owns {}: {t}",
                                            task.name.name, o.name.name
                                        );
                                    }
                                }
                                out.push_str(&bindings(res, types, fid, task.body.span));
                            }
                            SystemMember::Board { .. } => {}
                        }
                    }
                }
                kind => {
                    if let Some(name) = name_span(kind) {
                        out.push_str(&sig_of(res, types, fid, name.0, &name.1));
                    }
                    if let ItemKind::Fn(decl) = kind {
                        out.push_str(&bindings(res, types, fid, decl.body.span));
                    }
                }
            }
        }
    }
    out
}

/// The local bindings declared inside a body, with their checked types.
fn bindings(res: &Resolution, types: &Types, file: FileId, body: aether_syntax::Span) -> String {
    let mut out = String::new();
    for (i, local) in res.locals.iter().enumerate() {
        let LocalKind::Binding { mutable } = local.kind else {
            continue;
        };
        if local.file != file || local.span.lo < body.lo || local.span.hi > body.hi {
            continue;
        }
        if let Some(t) = types.locals.get(&LocalId(i as u32)) {
            let kw = if mutable { "var" } else { "let" };
            // Expressions typed in later sittings leave their bindings
            // unknown for now.
            let shown = if t.is_error() {
                "{unknown}".to_string()
            } else {
                t.display(res)
            };
            let _ = writeln!(out, "    {kw} {}: {shown}", local.name);
        }
    }
    out
}

fn name_span(kind: &ItemKind) -> Option<(aether_syntax::Span, String)> {
    let n = match kind {
        ItemKind::Const { name, .. }
        | ItemKind::TypeAlias { name, .. }
        | ItemKind::Struct { name, .. }
        | ItemKind::Enum { name, .. }
        | ItemKind::Device { name, .. }
        | ItemKind::Board { name, .. }
        | ItemKind::Packet { name, .. } => name,
        ItemKind::Fn(decl) => &decl.name,
        _ => return None,
    };
    Some((n.span, n.name.clone()))
}

fn sig_of(res: &Resolution, types: &Types, file: FileId, span: aether_syntax::Span, name: &str) -> String {
    let id = res.def_at(file, span);
    let Some(sig) = id.and_then(|id| types.items.get(&id)) else {
        return String::new();
    };
    let t = |ty: &crate::Ty| ty.display(res);
    match sig {
        ItemSig::Const(Some(ty)) => match id.and_then(|id| types.consts.consts.get(&id)) {
            Some((v, _)) => format!("const {name}: {} = {}\n", t(ty), v.display()),
            None => format!("const {name}: {}\n", t(ty)),
        },
        ItemSig::Const(None) => format!("const {name}: (inferred)\n"),
        ItemSig::Alias(ty) => format!("type {name} = {}\n", t(ty)),
        ItemSig::Struct(fields) => {
            let fs: Vec<String> = fields
                .iter()
                .map(|f| format!("{}{}: {}", if f.is_pub { "pub " } else { "" }, f.name, t(&f.ty)))
                .collect();
            format!("struct {name} {{ {} }}\n", fs.join(", "))
        }
        ItemSig::Enum(vs) => {
            let discs = id.and_then(|id| types.consts.discriminants.get(&id));
            let vs: Vec<String> = vs
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    let mut s = v.name.clone();
                    if !v.payload.is_empty() {
                        let p: Vec<String> = v.payload.iter().map(t).collect();
                        s = format!("{s}({})", p.join(", "));
                    }
                    if let Some(d) = discs.and_then(|d| d.get(i)) {
                        s = format!("{s} = {d}");
                    }
                    s
                })
                .collect();
            let repr = match id.and_then(|id| types.consts.reprs.get(&id)) {
                Some(r) => format!(" repr {}", r.name()),
                None => String::new(),
            };
            format!("enum {name}{repr} {{ {} }}\n", vs.join(", "))
        }
        ItemSig::Fn(f) => {
            let mut ps: Vec<String> = Vec::new();
            match f.self_param {
                Some(SelfParam::Value) => ps.push("self".into()),
                Some(SelfParam::Ref) => ps.push("&self".into()),
                Some(SelfParam::RefVar) => ps.push("&var self".into()),
                None => {}
            }
            ps.extend(f.params.iter().map(|(n, ty)| format!("{n}: {}", t(ty))));
            format!("fn {name}({}) -> {}\n", ps.join(", "), t(&f.ret))
        }
        ItemSig::Packet(fields) => {
            let fs: Vec<String> = fields
                .iter()
                .map(|f| match &f.wire {
                    Some(w) => format!("{}: {} as {}", f.name, t(&f.ty), t(w)),
                    None => format!("{}: {}", f.name, t(&f.ty)),
                })
                .collect();
            let mut extra = String::new();
            if let Some(id) = id {
                if let Some(a) = types.consts.apids.get(&id) {
                    extra.push_str(&format!(" apid {a:#05x}"));
                }
                if let Some((data, wire)) = types.consts.packet_sizes.get(&id) {
                    extra.push_str(&format!(" data {data} B, wire {wire} B"));
                }
            }
            format!("packet {name}{extra} {{ {} }}\n", fs.join(", "))
        }
        ItemSig::Device(regs) => {
            let rs: Vec<String> = regs
                .iter()
                .map(|r| {
                    let fs: Vec<String> = r.fields.iter().map(|(n, ty)| format!("{n}: {}", t(ty))).collect();
                    if fs.is_empty() {
                        format!("{}: {}", r.name, t(&r.ty))
                    } else {
                        format!("{}: {} {{ {} }}", r.name, t(&r.ty), fs.join(", "))
                    }
                })
                .collect();
            format!("device {name} {{ {} }}\n", rs.join(", "))
        }
        ItemSig::Board(ps) => {
            let ps: Vec<String> = ps.iter().map(|(n, ty)| format!("{n}: {}", t(ty))).collect();
            format!("board {name} {{ {} }}\n", ps.join(", "))
        }
        ItemSig::System => String::new(),
    }
}
