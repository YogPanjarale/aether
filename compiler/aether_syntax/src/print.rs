//! A compact S-expression printer for the AST, for tests and debugging.
//!
//! `a + b * c` prints as `(+ a (* b c))`. Spans are left out.

use std::fmt::Write;

use crate::ast::*;
use crate::token::Number;

pub fn number(n: Number) -> String {
    match n {
        Number::Int(i) => i.to_string(),
        Number::Float(f) => format!("{f:?}"),
    }
}

pub fn stmts(stmts: &[Stmt]) -> String {
    stmts.iter().map(stmt).collect::<Vec<_>>().join("\n")
}

pub fn stmt(s: &Stmt) -> String {
    match &s.kind {
        StmtKind::Let {
            mutable,
            pat: p,
            ty,
            value,
            else_,
        } => {
            let mut out = format!("({} {}", if *mutable { "var" } else { "let" }, pat(p));
            if let Some(t) = ty {
                write!(out, " : {}", type_(t)).unwrap();
            }
            write!(out, " {}", expr(value)).unwrap();
            if let Some(b) = else_ {
                write!(out, " else {}", block(b)).unwrap();
            }
            out + ")"
        }
        StmtKind::Assign { target, op, value } => {
            format!("({} {} {})", op.as_str(), expr(target), expr(value))
        }
        StmtKind::Expr(e) => expr(e),
        StmtKind::Error => "<error>".into(),
    }
}

pub fn block(b: &Block) -> String {
    let inner: Vec<String> = b.stmts.iter().map(stmt).collect();
    format!("{{{}}}", inner.join("; "))
}

fn args(args: &[Arg]) -> String {
    args.iter()
        .map(|a| match &a.name {
            Some(n) => format!(" {}: {}", n.name, expr(&a.value)),
            None => format!(" {}", expr(&a.value)),
        })
        .collect()
}

fn cond(c: &Cond) -> String {
    match c {
        Cond::Expr(e) => expr(e),
        Cond::Let { pat: p, value } => format!("(let {} {})", pat(p), expr(value)),
    }
}

fn opt(e: &Option<Box<Expr>>) -> String {
    e.as_ref().map_or("_".into(), |e| expr(e))
}

pub fn expr(e: &Expr) -> String {
    match &e.kind {
        ExprKind::Number(n) => number(*n),
        ExprKind::Quantity(n, u) => format!("{}{}", number(*n), u.symbol),
        ExprKind::Str(s) => format!("{s:?}"),
        ExprKind::Bytes(b) => format!("b{:?}", String::from_utf8_lossy(b)),
        ExprKind::Char(c) => format!("{c:?}"),
        ExprKind::Bool(b) => b.to_string(),
        ExprKind::Name(i) => i.name.clone(),
        ExprKind::SelfValue => "self".into(),
        ExprKind::Variant(i) => format!(".{}", i.name),
        ExprKind::Field { base, name } => format!("(. {} {})", expr(base), name.name),
        ExprKind::Call { callee, args: a } => format!("(call {}{})", expr(callee), args(a)),
        ExprKind::MethodCall {
            receiver,
            name,
            args: a,
        } => {
            format!("(method {} {}{})", expr(receiver), name.name, args(a))
        }
        ExprKind::Await(e) => format!("(await {})", expr(e)),
        ExprKind::Index { base, index } => format!("(index {} {})", expr(base), expr(index)),
        ExprKind::Range { lo, hi, inclusive } => {
            format!(
                "({} {} {})",
                if *inclusive { "..=" } else { ".." },
                opt(lo),
                opt(hi)
            )
        }
        ExprKind::Unary { op, expr: inner } => format!("({} {})", op.as_str(), expr(inner)),
        ExprKind::Borrow { mutable, expr: inner } => {
            format!("({} {})", if *mutable { "&var" } else { "&" }, expr(inner))
        }
        ExprKind::Binary { op, lhs, rhs } => format!("({} {} {})", op.as_str(), expr(lhs), expr(rhs)),
        ExprKind::Cast { expr: inner, ty } => format!("(as {} {})", expr(inner), type_(ty)),
        ExprKind::Try(inner) => format!("(? {})", expr(inner)),
        ExprKind::Struct { ty, fields } => {
            let mut out = format!("(struct {}", expr(ty));
            for f in fields {
                match &f.value {
                    Some(v) => write!(out, " {}: {}", f.name.name, expr(v)).unwrap(),
                    None => write!(out, " {}", f.name.name).unwrap(),
                }
            }
            out + ")"
        }
        ExprKind::Array(items) => format!("[{}]", items.iter().map(expr).collect::<Vec<_>>().join(", ")),
        ExprKind::ArrayRepeat { value, count } => format!("[{}; {}]", expr(value), expr(count)),
        ExprKind::Tuple(items) => format!(
            "(tuple{})",
            items.iter().map(|i| format!(" {}", expr(i))).collect::<String>()
        ),
        ExprKind::Paren(inner) => format!("(paren {})", expr(inner)),
        ExprKind::Block(b) => block(b),
        ExprKind::If { cond: c, then, else_ } => {
            let mut out = format!("(if {} {}", cond(c), block(then));
            if let Some(e) = else_ {
                write!(out, " else {}", expr(e)).unwrap();
            }
            out + ")"
        }
        ExprKind::Match { scrutinee, arms } => {
            let mut out = format!("(match {}", expr(scrutinee));
            for a in arms {
                write!(out, " [{}", pat(&a.pat)).unwrap();
                if let Some(g) = &a.guard {
                    write!(out, " if {}", expr(g)).unwrap();
                }
                write!(out, " => {}]", expr(&a.body)).unwrap();
            }
            out + ")"
        }
        ExprKind::For {
            pat: p,
            iter,
            body,
            par,
        } => format!(
            "({} {} {} {})",
            if *par { "par-for" } else { "for" },
            pat(p),
            expr(iter),
            block(body)
        ),
        ExprKind::Par(b) => format!("(par {})", block(b)),
        ExprKind::Closure(c) => {
            let ps: Vec<String> = c
                .params
                .iter()
                .map(|p| match &p.ty {
                    Some(t) => format!("{}: {}", p.name.name, type_(t)),
                    None => p.name.name.clone(),
                })
                .collect();
            match &c.ret {
                Some(t) => format!("(closure ({}) -> {} {})", ps.join(" "), type_(t), expr(&c.body)),
                None => format!("(closure ({}) {})", ps.join(" "), expr(&c.body)),
            }
        }
        ExprKind::While { cond: c, bound, body } => match bound {
            Some(n) => format!("(while {} bound {} {})", cond(c), expr(n), block(body)),
            None => format!("(while {} {})", cond(c), block(body)),
        },
        ExprKind::Loop(b) => format!("(loop {})", block(b)),
        ExprKind::Break(v) => v
            .as_ref()
            .map_or("(break)".into(), |v| format!("(break {})", expr(v))),
        ExprKind::Continue => "(continue)".into(),
        ExprKind::Return(v) => v
            .as_ref()
            .map_or("(return)".into(), |v| format!("(return {})", expr(v))),
        ExprKind::Raise(v) => format!("(raise {})", expr(v)),
        ExprKind::Error => "<error>".into(),
    }
}

fn path(segments: &[Ident]) -> String {
    segments
        .iter()
        .map(|s| s.name.as_str())
        .collect::<Vec<_>>()
        .join(".")
}

pub fn pat(p: &Pat) -> String {
    match &p.kind {
        PatKind::Wild => "_".into(),
        PatKind::Ident { name, mutable } => {
            if *mutable {
                format!("(var {})", name.name)
            } else {
                name.name.clone()
            }
        }
        PatKind::Literal(e) => expr(e),
        PatKind::Range { lo, hi, inclusive } => {
            format!(
                "({} {} {})",
                if *inclusive { "..=" } else { ".." },
                expr(lo),
                expr(hi)
            )
        }
        PatKind::Variant {
            dot,
            path: segs,
            name,
            args,
        } => {
            let head = if *dot {
                format!(".{}", name.name)
            } else if segs.is_empty() {
                name.name.clone()
            } else {
                format!("{}.{}", path(segs), name.name)
            };
            match args {
                Some(a) => format!(
                    "({head}{})",
                    a.iter().map(|p| format!(" {}", pat(p))).collect::<String>()
                ),
                None => head,
            }
        }
        PatKind::Struct {
            path: segs,
            fields,
            rest,
        } => {
            let mut out = format!("({{}} {}", path(segs));
            for f in fields {
                match &f.pat {
                    Some(p) => write!(out, " {}: {}", f.name.name, pat(p)).unwrap(),
                    None => write!(out, " {}", f.name.name).unwrap(),
                }
            }
            if *rest {
                out += " ..";
            }
            out + ")"
        }
        PatKind::Tuple(items) => format!(
            "(tuple{})",
            items.iter().map(|p| format!(" {}", pat(p))).collect::<String>()
        ),
        PatKind::Or(alts) => format!("(| {})", alts.iter().map(pat).collect::<Vec<_>>().join(" ")),
        PatKind::Error => "<error>".into(),
    }
}

pub fn type_(t: &Type) -> String {
    match &t.kind {
        TypeKind::Path { segments, args } => {
            if args.is_empty() {
                return path(segments);
            }
            let args: Vec<String> = args
                .iter()
                .map(|a| match a {
                    GenericArg::Type(t) => type_(t),
                    GenericArg::Const(e) => expr(e),
                    GenericArg::Named { name, value } => format!("{} = {}", name.name, expr(value)),
                    GenericArg::In(heap) => format!("in {}", heap.name),
                })
                .collect();
            format!("{}<{}>", path(segments), args.join(", "))
        }
        TypeKind::Array { elem, len } => format!("[{}; {}]", type_(elem), expr(len)),
        TypeKind::Slice(elem) => format!("[{}]", type_(elem)),
        TypeKind::Dyn(name) => format!("dyn {}", name.name),
        TypeKind::Ref { mutable, inner } => {
            format!("{}{}", if *mutable { "&var " } else { "&" }, type_(inner))
        }
        TypeKind::Fn { params, ret } => {
            let ps: Vec<String> = params.iter().map(type_).collect();
            match ret {
                Some(r) => format!("fn({}) -> {}", ps.join(", "), type_(r)),
                None => format!("fn({})", ps.join(", ")),
            }
        }
        TypeKind::Tuple(items) => format!("({})", items.iter().map(type_).collect::<Vec<_>>().join(", ")),
        TypeKind::Option(inner) => format!("{}?", type_(inner)),
        TypeKind::Range {
            base,
            lo,
            hi,
            inclusive,
        } => {
            format!(
                "({} range {} {} {})",
                type_(base),
                expr(lo),
                if *inclusive { "..=" } else { ".." },
                expr(hi)
            )
        }
        TypeKind::Error => "<error>".into(),
    }
}

pub fn file(f: &File) -> String {
    let mut lines: Vec<String> = f
        .imports
        .iter()
        .map(|i| {
            let mut out = format!("(import {}", path(&i.path));
            if !i.names.is_empty() {
                write!(
                    out,
                    " {{{}}}",
                    i.names
                        .iter()
                        .map(|n| n.name.as_str())
                        .collect::<Vec<_>>()
                        .join(" ")
                )
                .unwrap();
            }
            out + ")"
        })
        .collect();
    lines.extend(f.items.iter().map(item));
    lines.join("\n")
}

/// Attributes, each followed by a space.
fn attrs(list: &[Attribute]) -> String {
    let mut out = String::new();
    for a in list {
        write!(out, "@{}", a.name.name).unwrap();
        if !a.args.is_empty() {
            let inner: Vec<String> = a
                .args
                .iter()
                .map(|arg| match &arg.name {
                    Some(n) => format!("{} = {}", n.name, expr(&arg.value)),
                    None => expr(&arg.value),
                })
                .collect();
            write!(out, "({})", inner.join(", ")).unwrap();
        }
        out.push(' ');
    }
    out
}

fn task(t: &TaskDecl) -> String {
    let mut s = format!("({}task {}", attrs(&t.attrs), t.name.name);
    match &t.release {
        Release::Every(e) => write!(s, " every {}", expr(e)).unwrap(),
        Release::On { source, min_interval } => {
            write!(s, " on {} min_interval {}", path(source), expr(min_interval)).unwrap()
        }
        Release::Async => s.push_str(" async"),
    }
    if let Some(d) = &t.deadline {
        write!(s, " deadline {}", expr(d)).unwrap();
    }
    if let Some(p) = &t.priority {
        write!(s, " priority {}", expr(p)).unwrap();
    }
    for o in &t.owns {
        write!(s, " (owns {} {})", o.name.name, expr(&o.value)).unwrap();
    }
    for st in &t.state {
        write!(
            s,
            " (state {} {} {})",
            st.name.name,
            type_(&st.ty),
            expr(&st.value)
        )
        .unwrap();
    }
    match t.on_fault {
        Some(FaultPolicy::Restart) => s.push_str(" on fault restart"),
        Some(FaultPolicy::Ignore) => s.push_str(" on fault ignore"),
        None => {}
    }
    write!(s, " {})", block(&t.body)).unwrap();
    s
}

pub fn item(it: &Item) -> String {
    let mut out = String::new();
    out.push_str(&attrs(&it.attrs));
    if it.is_pub {
        out.push_str("pub ");
    }
    let body = match &it.kind {
        ItemKind::Const { name, ty, value } => match ty {
            Some(t) => format!("(const {} : {} {})", name.name, type_(t), expr(value)),
            None => format!("(const {} {})", name.name, expr(value)),
        },
        ItemKind::ComptimeAssert(e) => format!("(comptime-assert {})", expr(e)),
        ItemKind::TypeAlias { name, ty } => format!("(type {} {})", name.name, type_(ty)),
        ItemKind::Struct {
            name,
            generics,
            fields,
        } => {
            let mut s = format!("(struct {}{}", name.name, generics_(generics));
            for f in fields {
                write!(
                    s,
                    " ({}{} {})",
                    if f.is_pub { "pub " } else { "" },
                    f.name.name,
                    type_(&f.ty)
                )
                .unwrap();
            }
            s + ")"
        }
        ItemKind::Enum {
            name,
            generics,
            variants,
        } => {
            let mut s = format!("(enum {}{}", name.name, generics_(generics));
            for v in variants {
                write!(s, " ({}", v.name.name).unwrap();
                for t in &v.payload {
                    write!(s, " {}", type_(t)).unwrap();
                }
                if let Some(e) = &v.value {
                    write!(s, " = {}", expr(e)).unwrap();
                }
                s.push(')');
            }
            s + ")"
        }
        ItemKind::Fn(f) => {
            let kind = match (f.is_async, f.extern_js, f.extern_rt) {
                (true, ..) => "async fn",
                (_, true, _) => "extern-js fn",
                (.., true) => "extern-rt fn",
                _ => "fn",
            };
            let mut s = format!("({kind} {}", f.name.name);
            s.push_str(&generics_(&f.generics));
            match f.self_param {
                Some(SelfParam::Value) => s.push_str(" self"),
                Some(SelfParam::Ref) => s.push_str(" &self"),
                Some(SelfParam::RefVar) => s.push_str(" &var self"),
                None => {}
            }
            for p in &f.params {
                write!(s, " ({} {})", p.name.name, type_(&p.ty)).unwrap();
            }
            if let Some(r) = &f.ret {
                write!(s, " -> {}", type_(r)).unwrap();
            }
            if !f.effects.is_empty() {
                let effects: Vec<String> = f
                    .effects
                    .iter()
                    .map(|e| match &e.args {
                        Some(a) => format!(
                            "{}({})",
                            e.name.name,
                            a.iter().map(expr).collect::<Vec<_>>().join(", ")
                        ),
                        None => e.name.name.clone(),
                    })
                    .collect();
                write!(s, " uses {}", effects.join(", ")).unwrap();
            }
            for w in &f.where_ {
                let b: Vec<String> = w.bounds.iter().map(trait_ref).collect();
                let assoc = w
                    .assoc
                    .as_ref()
                    .map(|a| format!(".{}", a.name))
                    .unwrap_or_default();
                write!(s, " (where {}{assoc} {})", w.param.name, b.join(" + ")).unwrap();
            }
            write!(s, " {})", block(&f.body)).unwrap();
            s
        }
        ItemKind::Extend {
            ty,
            generics,
            items,
            trait_,
            trait_args,
        } => {
            let mut s = match trait_ {
                Some(t) => format!(
                    "(impl {} for {}{}",
                    trait_ref(&TraitRef {
                        name: t.clone(),
                        args: trait_args.clone()
                    }),
                    ty.name,
                    generics_(generics)
                ),
                None => format!("(extend {}{}", ty.name, generics_(generics)),
            };
            for i in items {
                write!(s, " {}", item(i)).unwrap();
            }
            s + ")"
        }
        ItemKind::AssocType {
            name,
            bounds,
            default,
        } => {
            let mut s = format!("(type {}", name.name);
            for b in bounds {
                write!(s, " (: {})", trait_ref(b)).unwrap();
            }
            if let Some(t) = default {
                write!(s, " (= {})", type_(t)).unwrap();
            }
            s + ")"
        }
        ItemKind::Trait {
            name,
            generics,
            items,
        } => {
            let mut s = format!("(trait {}{}", name.name, generics_(generics));
            for i in items {
                write!(s, " {}", item(i)).unwrap();
            }
            s + ")"
        }
        ItemKind::Device { name, regs } => {
            let mut s = format!("(device {}", name.name);
            for r in regs {
                write!(
                    s,
                    " (reg {} @{} {} {}",
                    r.name.name,
                    expr(&r.offset),
                    type_(&r.ty),
                    r.access.as_str()
                )
                .unwrap();
                for f in &r.fields {
                    write!(s, " (field {} {} @{}", f.name.name, type_(&f.ty), expr(&f.bits)).unwrap();
                    if let Some(a) = f.access {
                        write!(s, " {}", a.as_str()).unwrap();
                    }
                    s.push(')');
                }
                s.push(')');
            }
            s + ")"
        }
        ItemKind::Board { name, members } => {
            let mut s = format!("(board {}", name.name);
            for m in members {
                match m {
                    BoardMember::Setting { name, value } => {
                        write!(s, " ({} = {})", name.name, expr(value)).unwrap()
                    }
                    BoardMember::Peripheral { name, ty, address } => match address {
                        Some(a) => write!(s, " ({} {} @{})", name.name, type_(ty), expr(a)).unwrap(),
                        None => write!(s, " ({} {})", name.name, type_(ty)).unwrap(),
                    },
                }
            }
            s + ")"
        }
        ItemKind::Packet { name, fields } => {
            let mut s = format!("(packet {}", name.name);
            for f in fields {
                write!(s, " ({} {}", f.name.name, type_(&f.ty)).unwrap();
                if let Some(w) = &f.wire {
                    write!(s, " as {}", type_(w)).unwrap();
                }
                if let Some(per) = &f.per {
                    write!(s, " per {}", expr(per)).unwrap();
                }
                s.push(')');
            }
            s + ")"
        }
        ItemKind::System { name, members } => {
            let mut s = format!("(system {}", name.name);
            for m in members {
                s.push(' ');
                match m {
                    SystemMember::Board { value, .. } => write!(s, "(board = {})", expr(value)).unwrap(),
                    SystemMember::Channel { name, ty, .. } => {
                        write!(s, "(channel {} {})", name.name, type_(ty)).unwrap()
                    }
                    SystemMember::Pool { name, ty, .. } => {
                        write!(s, "(pool {} {})", name.name, type_(ty)).unwrap()
                    }
                    SystemMember::Heap { name, ty, .. } => {
                        write!(s, "(heap {} {})", name.name, type_(ty)).unwrap()
                    }
                    SystemMember::Executor { name, ty, .. } => {
                        write!(s, "(executor {} {})", name.name, type_(ty)).unwrap()
                    }
                    SystemMember::Task(t) => s.push_str(&task(t)),
                }
            }
            s + ")"
        }
        ItemKind::Error => "<error>".into(),
    };
    out + &body
}

/// ` <T U>` for type parameters, or nothing.
fn generics_(generics: &[GenericParam]) -> String {
    if generics.is_empty() {
        return String::new();
    }
    let names: Vec<String> = generics
        .iter()
        .map(|g| match &g.ty {
            Some(t) => format!("(const {} {})", g.name.name, type_(t)),
            None if g.bounds.is_empty() => g.name.name.clone(),
            None => {
                let b: Vec<String> = g.bounds.iter().map(trait_ref).collect();
                format!("({}: {})", g.name.name, b.join(" + "))
            }
        })
        .collect();
    format!(" <{}>", names.join(" "))
}

/// `Shape`, or `Convert<Celsius>` as `(Convert Celsius)`.
fn trait_ref(t: &TraitRef) -> String {
    if t.args.is_empty() {
        return t.name.name.clone();
    }
    let args: Vec<String> = t.args.iter().map(type_).collect();
    format!("({} {})", t.name.name, args.join(" "))
}
