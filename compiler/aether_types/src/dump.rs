//! Every item's signature in source order, for tests and for
//! `aether debug types`.

use std::fmt::Write as _;

use aether_resolve::{FileId, Program, Res, Resolution};
use aether_syntax::ast::{ItemKind, SelfParam, SystemMember};

use crate::lower::{ItemSig, Types};

pub fn dump(program: &Program, res: &Resolution, types: &Types) -> String {
    let mut out = String::new();
    for (f, file) in program.files.iter().enumerate() {
        let fid = FileId(f as u32);
        let _ = writeln!(out, "--- {}", file.source.name);
        for item in &file.ast.items {
            match &item.kind {
                ItemKind::Extend { ty, items } => {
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
                        }
                    }
                }
                ItemKind::System { name, members } => {
                    let _ = writeln!(out, "system {}", name.name);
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
                            SystemMember::Task(task) => {
                                for s in &task.state {
                                    let t = local(s.name.span).unwrap_or_default();
                                    let _ = writeln!(
                                        out,
                                        "    task {} state {}: {t}",
                                        task.name.name, s.name.name
                                    );
                                }
                            }
                            SystemMember::Board { .. } => {}
                        }
                    }
                }
                kind => {
                    if let Some(name) = name_span(kind) {
                        out.push_str(&sig_of(res, types, fid, name.0, &name.1));
                    }
                }
            }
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
    let id = match res.get(file, span) {
        Some(Res::Def(id)) => Some(id),
        // Methods aren't in the name table; find them by their site.
        _ => res
            .defs
            .iter()
            .position(|d| d.site == Some((file, span)))
            .map(|i| aether_resolve::DefId(i as u32)),
    };
    let Some(sig) = id.and_then(|id| types.items.get(&id)) else {
        return String::new();
    };
    let t = |ty: &crate::Ty| ty.display(res);
    match sig {
        ItemSig::Const(Some(ty)) => format!("const {name}: {}\n", t(ty)),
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
            let vs: Vec<String> = vs
                .iter()
                .map(|v| {
                    if v.payload.is_empty() {
                        v.name.clone()
                    } else {
                        let p: Vec<String> = v.payload.iter().map(t).collect();
                        format!("{}({})", v.name, p.join(", "))
                    }
                })
                .collect();
            format!("enum {name} {{ {} }}\n", vs.join(", "))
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
            format!("packet {name} {{ {} }}\n", fs.join(", "))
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
