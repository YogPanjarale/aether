//! AIR as text, for `aether debug air` and tests.
//!
//! The format follows rustc's MIR dumps: each function lists its locals,
//! then its blocks. Data types and systems come first.

use std::fmt::Write;

use crate::*;

/// The whole module as text.
pub fn module(m: &Module) -> String {
    let mut out = String::new();
    for adt in &m.adts {
        out.push_str(&self::adt(m, adt));
        out.push('\n');
    }
    for (i, s) in m.systems.iter().enumerate() {
        out.push('\n');
        out.push_str(&system(m, i as u32, s));
    }
    for f in &m.functions {
        out.push('\n');
        out.push_str(&function(m, f));
    }
    out
}

/// A type as written in AIR: `u8`, `f32`, `&var [u8]`, `Option<Reading>`.
pub fn ty(m: &Module, t: &Ty) -> String {
    match t {
        Ty::Int(i) => int(*i).into(),
        Ty::Float(FloatTy::F32) => "f32".into(),
        Ty::Float(FloatTy::F64) => "f64".into(),
        Ty::Bool => "bool".into(),
        Ty::Char => "char".into(),
        Ty::Str => "str".into(),
        Ty::Tuple(ts) if ts.len() == 1 => format!("({},)", ty(m, &ts[0])),
        Ty::Tuple(ts) => format!("({})", list(ts.iter().map(|t| ty(m, t)))),
        Ty::Array(x, n) => format!("[{}; {n}]", ty(m, x)),
        Ty::Slice(x) => format!("[{}]", ty(m, x)),
        Ty::Dyn(t) => format!("dyn {t}"),
        Ty::Ref {
            mutable: false,
            inner,
        } => format!("&{}", ty(m, inner)),
        Ty::Ref { mutable: true, inner } => format!("&var {}", ty(m, inner)),
        Ty::Option(x) => format!("Option<{}>", ty(m, x)),
        Ty::Result(a, b) => format!("Result<{}, {}>", ty(m, a), ty(m, b)),
        Ty::Vec(x, n) => format!("Vec<{}, {n}>", ty(m, x)),
        Ty::Ring(x, n) => format!("Ring<{}, {n}>", ty(m, x)),
        Ty::Owned(x) => format!("Owned<{}>", ty(m, x)),
        Ty::Box(x, h) => format!("Box<{}, in {}>", ty(m, x), heap_name(m, *h)),
        Ty::Slot(x, n) => format!("Slot<{}, {n}>", ty(m, x)),
        Ty::List(x, h) => format!("List<{}, in {}>", ty(m, x), heap_name(m, *h)),
        Ty::Text(h) => format!("Text<in {}>", heap_name(m, *h)),
        Ty::Map(k, v, h) => format!("HashMap<{}, {}, in {}>", ty(m, k), ty(m, v), heap_name(m, *h)),
        Ty::Adt(id) => short(&m.adt(*id).name).into(),
        Ty::Peripheral(p) => (*p).into(),
        Ty::Frame(id) => format!("frame<{}>", m.function(*id).name),
        Ty::Fn { params, ret } if ret.is_unit() => format!("fn({})", list(params.iter().map(|t| ty(m, t)))),
        Ty::Fn { params, ret } => format!("fn({}) -> {}", list(params.iter().map(|t| ty(m, t))), ty(m, ret)),
        Ty::Never => "!".into(),
    }
}

fn int(i: IntTy) -> &'static str {
    match i {
        IntTy::I8 => "i8",
        IntTy::I16 => "i16",
        IntTy::I32 => "i32",
        IntTy::I64 => "i64",
        IntTy::U8 => "u8",
        IntTy::U16 => "u16",
        IntTy::U32 => "u32",
        IntTy::U64 => "u64",
        IntTy::Size => "usize",
    }
}

/// The last part of a qualified name.
fn short(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

fn list(items: impl Iterator<Item = String>) -> String {
    items.collect::<Vec<_>>().join(", ")
}

fn adt(m: &Module, a: &Adt) -> String {
    match &a.kind {
        AdtKind::Struct(fields) => format!(
            "struct {} {{ {} }}",
            a.name,
            list(fields.iter().map(|f| format!("{}: {}", f.name, ty(m, &f.ty))))
        ),
        AdtKind::Enum { tag, variants, fault } => {
            let vs = list(variants.iter().map(|v| {
                let payload = if v.fields.is_empty() {
                    String::new()
                } else {
                    format!("({})", list(v.fields.iter().map(|t| ty(m, t))))
                };
                format!("{}{payload} = {}", v.name, v.discriminant)
            }));
            let fault = if *fault { "fault " } else { "" };
            format!("{fault}enum {}: {} {{ {vs} }}", a.name, int(*tag))
        }
        AdtKind::Packet {
            fields,
            apid,
            telecommand,
            sizes,
        } => {
            let mut head = format!("packet {}", a.name);
            if let Some(apid) = apid {
                let _ = write!(head, " apid {apid:#05x}");
            }
            if *telecommand {
                head.push_str(" telecommand");
            }
            if let Some((data, wire)) = sizes {
                let _ = write!(head, " data {data} B, wire {wire} B");
            }
            let fs = list(fields.iter().map(|f| {
                let mut s = format!("{}: {}", f.name, ty(m, &f.ty));
                if let Some(w) = f.wire {
                    let _ = write!(s, " as {}", int(w));
                }
                if let Some(p) = f.per {
                    let _ = write!(s, " per {}", float(p));
                }
                s
            }));
            format!("{head} {{ {fs} }}")
        }
    }
}

fn float(v: f64) -> String {
    let s = format!("{v:?}");
    if s.contains('.') || s.contains('e') || s.contains("inf") || s.contains("NaN") {
        s
    } else {
        format!("{s}.0")
    }
}

fn ns(v: i64) -> String {
    aether_types::consts::duration(v as f64 / 1e9)
}

fn system(m: &Module, index: u32, s: &System) -> String {
    let mut out = format!("system {} {{\n", s.name);
    for c in &s.channels {
        let _ = writeln!(
            out,
            "    channel {}: {}, capacity {}, {}",
            c.name,
            ty(m, &c.elem),
            c.capacity,
            c.overflow.name()
        );
    }
    for p in &s.pools {
        let _ = writeln!(out, "    pool {}: {}, {} slots", p.name, ty(m, &p.elem), p.slots);
    }
    for t in &s.tasks {
        let release = match t.release {
            Release::Every { period_ns } => format!("every {}", ns(period_ns)),
            Release::On {
                channel,
                min_interval_ns,
            } => format!(
                "on {}, min_interval {}",
                channel_name(m, channel),
                ns(min_interval_ns)
            ),
            Release::Async => "async".into(),
        };
        let prio = match t.priority {
            Some(p) => format!("priority {p}"),
            None => "priority auto".into(),
        };
        let wcet = t.wcet_ns.map_or("no wcet".into(), |w| format!("wcet {}", ns(w)));
        let fault = match t.on_fault {
            Some(FaultPolicy::Restart) => ", on fault restart",
            Some(FaultPolicy::Ignore) => ", on fault ignore",
            None => "",
        };
        let _ = writeln!(
            out,
            "    task {}: {release}, deadline {}, {prio} (rank {}), {wcet}{fault}",
            t.name,
            ns(t.deadline_ns),
            t.rank
        );
        let _ = writeln!(
            out,
            "        owns ({}), state ({})",
            t.owns.join(", "),
            t.state.join(", ")
        );
        let _ = writeln!(
            out,
            "        setup {}, init {}, body {}",
            m.function(t.setup).name,
            m.function(t.init).name,
            m.function(t.body).name
        );
    }
    let _ = index;
    out.push_str("}\n");
    out
}

fn channel_name(m: &Module, c: ChannelId) -> String {
    m.systems
        .get(c.system as usize)
        .and_then(|s| s.channels.get(c.index as usize))
        .map_or("?".into(), |c| c.name.clone())
}

fn core_channel_name(m: &Module, c: ChannelId) -> String {
    m.systems
        .get(c.system as usize)
        .and_then(|s| s.core_channels.get(c.index as usize))
        .map_or("?".into(), |c| c.name.clone())
}

fn replies_name(m: &Module, c: ChannelId) -> String {
    m.systems
        .get(c.system as usize)
        .and_then(|s| s.replies.get(c.index as usize))
        .map_or("?".into(), |c| c.name.clone())
}

fn pool_name(m: &Module, p: PoolId) -> String {
    m.systems
        .get(p.system as usize)
        .and_then(|s| s.pools.get(p.index as usize))
        .map_or("?".into(), |p| p.name.clone())
}

/// One function as text.
pub fn function(m: &Module, f: &Function) -> String {
    let params = list((1..=f.params).map(|i| format!("_{i}: {}", ty(m, &f.locals[i as usize].ty))));
    let kind = match f.kind {
        FnKind::Fn => "fn",
        FnKind::TaskSetup => "task setup",
        FnKind::TaskInit => "task init",
        FnKind::TaskBody => "task body",
        FnKind::ExternJs => "extern js fn",
        FnKind::ExternRt => "extern rt fn",
    };
    let kind = if f.frame.is_some() {
        format!("async {kind}")
    } else {
        kind.to_string()
    };
    let mut out = format!("{kind} {}({params}) -> {} {{\n", f.name, ty(m, f.ret()));
    if let Some(fr) = &f.frame {
        let keep = list(fr.locals.iter().map(|l| format!("_{}", l.0)));
        let _ = writeln!(out, "    // frame: {keep}");
        let states = list(
            std::iter::once("0: bb0".to_string()).chain(
                fr.resumes
                    .iter()
                    .enumerate()
                    .map(|(i, b)| format!("{}: bb{}", i + 1, b.0)),
            ),
        );
        let _ = writeln!(out, "    // states: {states}");
    }
    let decls: Vec<(String, String)> = f
        .locals
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let decl = format!("    let _{i}: {}", ty(m, &l.ty));
            let note = match &l.kind {
                LocalKind::Return => String::new(),
                LocalKind::Named {
                    name,
                    source,
                    mutable,
                } => {
                    format!("// {}{name}: {source}", if *mutable { "var " } else { "" })
                }
                LocalKind::Temp => String::new(),
                LocalKind::DropFlag(of) => format!("// drop flag of _{}", of.0),
            };
            (decl, note)
        })
        .collect();
    let width = decls.iter().map(|(d, _)| d.chars().count()).max().unwrap_or(0);
    for (d, note) in decls {
        if note.is_empty() {
            let _ = writeln!(out, "{d}");
        } else {
            let pad = width - d.chars().count() + 2;
            let _ = writeln!(out, "{d}{}{note}", " ".repeat(pad));
        }
    }
    for (i, b) in f.blocks.iter().enumerate() {
        let cleanup = if b.cleanup { " (cleanup)" } else { "" };
        let _ = writeln!(out, "\n  bb{i}{cleanup}:");
        for s in &b.stmts {
            let _ = writeln!(out, "    {}", stmt(m, f, s));
        }
        let _ = writeln!(out, "    {}", terminator(m, f, &b.term));
    }
    out.push_str("}\n");
    out
}

/// A place: `_3`, `_1.0`, `(*_2).1`, `_4[_5]`, `(_3 as Some).0`.
pub fn place(m: &Module, f: &Function, p: &Place) -> String {
    let mut s = format!("_{}", p.local.0);
    let mut prefix = Place::local(p.local);
    for proj in &p.proj {
        s = match proj {
            Proj::Deref => format!("(*{s})"),
            Proj::Field(i) => format!("{s}.{i}"),
            Proj::Index(l) => format!("{s}[_{}]", l.0),
            Proj::Variant(v) => {
                let t = m.place_ty(&f.locals, &prefix);
                format!("({s} as {})", variant_name(m, &t, *v))
            }
        };
        prefix = prefix.project(proj.clone());
    }
    s
}

fn variant_name(m: &Module, t: &Ty, v: u32) -> String {
    match t {
        Ty::Option(_) => ["None", "Some"].get(v as usize).copied().unwrap_or("?").into(),
        Ty::Result(..) => ["Ok", "Err"].get(v as usize).copied().unwrap_or("?").into(),
        Ty::Adt(id) => match &m.adt(*id).kind {
            AdtKind::Enum { variants, .. } => variants.get(v as usize).map_or("?".into(), |x| x.name.clone()),
            _ => "?".into(),
        },
        _ => "?".into(),
    }
}

fn constant(c: &Const) -> String {
    match c {
        Const::Int(v, t) => format!("{v}_{}", int(*t)),
        Const::Float(v, FloatTy::F32) => format!("{}_f32", float(*v)),
        Const::Float(v, FloatTy::F64) => format!("{}_f64", float(*v)),
        Const::Bool(b) => b.to_string(),
        Const::Char(c) => format!("{c:?}"),
        Const::Str(s) => format!("{s:?}"),
        Const::Unit => "()".into(),
    }
}

pub fn operand(m: &Module, f: &Function, o: &Operand) -> String {
    match o {
        Operand::Copy(p) => format!("copy {}", place(m, f, p)),
        Operand::Move(p) => format!("move {}", place(m, f, p)),
        Operand::Const(c) => constant(c),
    }
}

fn rvalue(m: &Module, f: &Function, r: &Rvalue) -> String {
    let op = |o: &Operand| operand(m, f, o);
    let ops = |os: &[Operand]| list(os.iter().map(op));
    let mutability = |mutable: bool| if mutable { "&var " } else { "&" };
    match r {
        Rvalue::Use(o) => op(o),
        Rvalue::Closure { func, env: Some(e) } => format!("closure {}({})", m.function(*func).name, op(e)),
        Rvalue::Closure { func, env: None } => format!("fn {}", m.function(*func).name),
        Rvalue::Ref { mutable, place: p } => format!("{}{}", mutability(*mutable), place(m, f, p)),
        Rvalue::DynSlot { value, vtable, .. } => format!(
            "slot {} as dyn [{}]",
            operand(m, f, value),
            m.vtables[vtable.0 as usize].name
        ),
        Rvalue::DynBox { value, vtable } => format!(
            "{} as dyn [{}]",
            operand(m, f, value),
            m.vtables[vtable.0 as usize].name
        ),
        Rvalue::DynRef {
            mutable,
            place: p,
            vtable,
        } => format!(
            "{}{} as dyn [{}]",
            mutability(*mutable),
            place(m, f, p),
            m.vtables[vtable.0 as usize].name
        ),
        Rvalue::Subslice {
            mutable,
            place: p,
            lo,
            hi,
        } => {
            format!(
                "{}{}[{}..{}]",
                mutability(*mutable),
                place(m, f, p),
                op(lo),
                op(hi)
            )
        }
        Rvalue::Binary(b, l, r) => format!("{}({}, {})", b.as_str(), op(l), op(r)),
        Rvalue::Checked(b, l, r) => format!("checked {}({}, {})", b.as_str(), op(l), op(r)),
        Rvalue::Unary(u, x) => {
            let name = match u {
                UnOp::Neg => "neg",
                UnOp::Abs => "abs",
                UnOp::Sqrt => "sqrt",
                UnOp::Sin => "sin",
                UnOp::Cos => "cos",
                UnOp::Not => "not",
                UnOp::BitNot => "bitnot",
            };
            format!("{name}({})", op(x))
        }
        Rvalue::Cast(x, t) => format!("{} as {}", op(x), ty(m, t)),
        Rvalue::FloatToInt(mode, x, t) => {
            let name = match mode {
                Rounding::Round => "round",
                Rounding::Floor => "floor",
                Rounding::Ceil => "ceil",
            };
            format!("{name}({}) as {}", op(x), int(*t))
        }
        Rvalue::Aggregate(a, xs) => match a {
            Aggregate::Tuple => format!("({}{})", ops(xs), if xs.len() == 1 { "," } else { "" }),
            Aggregate::Array(_) => format!("[{}]", ops(xs)),
            Aggregate::Struct(id) => {
                let names: Vec<String> = match &m.adt(*id).kind {
                    AdtKind::Struct(fs) => fs.iter().map(|f| f.name.clone()).collect(),
                    AdtKind::Packet { fields, .. } => fields.iter().map(|f| f.name.clone()).collect(),
                    AdtKind::Enum { .. } => Vec::new(),
                };
                let fields = list(names.iter().zip(xs).map(|(n, x)| format!("{n}: {}", op(x))));
                format!("{} {{ {fields} }}", short(&m.adt(*id).name))
            }
            Aggregate::Enum(id, v) => {
                let name = format!(
                    "{}.{}",
                    short(&m.adt(*id).name),
                    variant_name(m, &Ty::Adt(*id), *v)
                );
                payload(name, &ops(xs), xs.is_empty())
            }
            Aggregate::Option(t, v) | Aggregate::Result(t, v) => {
                payload(variant_name(m, t, *v), &ops(xs), xs.is_empty())
            }
        },
        Rvalue::Repeat(x, n) => format!("[{}; {n}]", op(x)),
        Rvalue::Variant(p) => format!("variant({})", place(m, f, p)),
        Rvalue::Len(p) => format!("len({})", place(m, f, p)),
    }
}

fn payload(name: String, args: &str, empty: bool) -> String {
    if empty { name } else { format!("{name}({args})") }
}

fn stmt(m: &Module, f: &Function, s: &Stmt) -> String {
    match s {
        Stmt::Assign(p, r) => format!("{} = {}", place(m, f, p), rvalue(m, f, r)),
        Stmt::Drop { place: p, flag: None } => format!("drop({})", place(m, f, p)),
        Stmt::Drop {
            place: p,
            flag: Some(flag),
        } => format!("drop({}) if _{}", place(m, f, p), flag.0),
    }
}

/// `-> bb1`, or `-> [return: bb1, unwind: bb7]` with a cleanup block.
fn targets(next: Option<BlockId>, unwind: Unwind, label: &str) -> String {
    match (next, unwind) {
        (Some(n), Unwind::Continue) => format!(" -> bb{}", n.0),
        (Some(n), Unwind::Cleanup(c)) => format!(" -> [{label}: bb{}, unwind: bb{}]", n.0, c.0),
        (None, Unwind::Continue) => String::new(),
        (None, Unwind::Cleanup(c)) => format!(" -> [unwind: bb{}]", c.0),
    }
}

fn terminator(m: &Module, f: &Function, t: &Terminator) -> String {
    let op = |o: &Operand| operand(m, f, o);
    match t {
        Terminator::Goto(b) => format!("goto bb{}", b.0),
        Terminator::If { cond, then, else_ } => {
            format!("if {} -> [true: bb{}, false: bb{}]", op(cond), then.0, else_.0)
        }
        Terminator::Switch {
            value,
            cases,
            default,
        } => {
            let mut arms: Vec<String> = cases.iter().map(|(v, b)| format!("{v}: bb{}", b.0)).collect();
            if let Some(d) = default {
                arms.push(format!("otherwise: bb{}", d.0));
            }
            format!("switch {} -> [{}]", op(value), arms.join(", "))
        }
        Terminator::Call {
            callee,
            args,
            dest,
            next,
            unwind,
        } => {
            let name = match callee {
                Callee::Fn(id) => m.function(*id).name.clone(),
                Callee::Builtin(b) => builtin(m, b),
                Callee::Start(id) => format!("start[{}]", m.function(*id).name),
                Callee::Spawn(id) => format!("spawn[{}]", m.function(*id).name),
                Callee::Poll(id) => format!("poll[{}]", m.function(*id).name),
                Callee::Value(o) => format!("({})", operand(m, f, o)),
                Callee::Dyn(n) => format!("dyn[{n}]"),
            };
            format!(
                "{} = call {name}({}){}",
                place(m, f, dest),
                list(args.iter().map(op)),
                targets(*next, *unwind, "return")
            )
        }
        Terminator::Assert {
            cond,
            expected,
            fault,
            next,
            unwind,
        } => {
            let c = if *expected {
                op(cond)
            } else {
                format!("not {}", op(cond))
            };
            format!(
                "assert({c}, {}){}",
                fault.name(),
                targets(Some(*next), *unwind, "success")
            )
        }
        Terminator::Raise { value, unwind } => format!("raise {}{}", op(value), targets(None, *unwind, "")),
        Terminator::Resume => "resume".into(),
        Terminator::Suspend { resume } => format!("suspend -> bb{}", resume.0),
        Terminator::Return => "return".into(),
        Terminator::Unreachable => "unreachable".into(),
    }
}

/// A format string's pieces, written back as a quoted string.
fn format_text(pieces: &[LogPiece]) -> String {
    let mut fmt = String::new();
    for p in pieces {
        match p {
            LogPiece::Text(t) => fmt.push_str(&t.replace('{', "{{").replace('}', "}}")),
            LogPiece::Arg { path, format } => {
                let _ = match format {
                    LogFormat::Debug => write!(fmt, "{{{path}:?}}"),
                    _ => write!(fmt, "{{{path}}}"),
                };
            }
        }
    }
    format!("{fmt:?}")
}

fn heap_name(m: &Module, h: HeapId) -> &str {
    m.heaps.get(h.0 as usize).map_or("?", |h| h.name.as_str())
}

/// A built-in operation's name: `send[readings]`, `log.warn["…"]`.
pub fn builtin(m: &Module, b: &Builtin) -> String {
    match b {
        Builtin::Send(c) => format!("send[{}]", channel_name(m, *c)),
        Builtin::CoreChannel(c) => format!("core_channel[{}]", core_channel_name(m, *c)),
        Builtin::CoreSend(c) => format!("core_send[{}]", core_channel_name(m, *c)),
        Builtin::CoreTrySend(c) => format!("core_try_send[{}]", core_channel_name(m, *c)),
        Builtin::CoreTryRecv(c) => format!("core_try_recv[{}]", core_channel_name(m, *c)),
        Builtin::CoreRecv(c) => format!("core_recv[{}]", core_channel_name(m, *c)),
        Builtin::CoreId => "core_id".into(),
        Builtin::CoreCount => "core_count".into(),
        Builtin::ReplyReserve(c) => format!("reply_reserve[{}]", replies_name(m, *c)),
        Builtin::ReplyAnswer(c) => format!("reply_answer[{}]", replies_name(m, *c)),
        Builtin::ReplyOwns(c) => format!("reply_owns[{}]", replies_name(m, *c)),
        Builtin::ReplyWait(c) => format!("reply_wait[{}]", replies_name(m, *c)),
        Builtin::TrySend(c) => format!("try_send[{}]", channel_name(m, *c)),
        Builtin::Take(c) => format!("take[{}]", channel_name(m, *c)),
        Builtin::TryRecv(c) => format!("try_recv[{}]", channel_name(m, *c)),
        Builtin::Recv(c) => format!("recv[{}]", channel_name(m, *c)),
        Builtin::WaitUntil => "wait_until".into(),
        Builtin::WaitSignal => "wait_signal".into(),
        Builtin::PoolTake(p) => format!("pool_take[{}]", pool_name(m, *p)),
        Builtin::VecNew => "vec_new".into(),
        Builtin::RingNew => "ring_new".into(),
        Builtin::VecPush => "vec_push".into(),
        Builtin::VecLen => "vec_len".into(),
        Builtin::VecGet => "vec_get".into(),
        Builtin::VecAt => "vec_at".into(),
        Builtin::RingPushOverwrite => "ring_push_overwrite".into(),
        Builtin::RingLen => "ring_len".into(),
        Builtin::RingAt => "ring_at".into(),
        Builtin::BoxNew(h) => format!("box_new[{}]", heap_name(m, *h)),
        Builtin::BoxTryNew(h) => format!("box_try_new[{}]", heap_name(m, *h)),
        Builtin::ListNew => "list_new".into(),
        Builtin::ListPush => "list_push".into(),
        Builtin::ListTryPush => "list_try_push".into(),
        Builtin::ListPop => "list_pop".into(),
        Builtin::ListLen => "list_len".into(),
        Builtin::ListGet => "list_get".into(),
        Builtin::ListAt => "list_at".into(),
        Builtin::TextNew => "text_new".into(),
        Builtin::TextWrite { pieces } => format!("text_write[{}]", format_text(pieces)),
        Builtin::TextTryWrite { pieces } => format!("text_try_write[{}]", format_text(pieces)),
        Builtin::TextLen => "text_len".into(),
        Builtin::TextClear => "text_clear".into(),
        Builtin::ListClear => "list_clear".into(),
        Builtin::MapClear => "map_clear".into(),
        Builtin::MapNew => "map_new".into(),
        Builtin::MapInsert => "map_insert".into(),
        Builtin::MapTryInsert => "map_try_insert".into(),
        Builtin::MapGet => "map_get".into(),
        Builtin::MapContains => "map_contains".into(),
        Builtin::MapRemove => "map_remove".into(),
        Builtin::MapLen => "map_len".into(),
        Builtin::GroupLen => "group_len".into(),
        Builtin::MapAt => "map_at".into(),
        Builtin::Peripheral(path) => format!("peripheral[board.{}]", path.join(".")),
        Builtin::AdcRead => "adc_read".into(),
        Builtin::UartRead => "uart_read".into(),
        Builtin::UartWrite => "uart_write".into(),
        Builtin::PinIntoOutput => "pin_into_output".into(),
        Builtin::PinSetHigh => "pin_set_high".into(),
        Builtin::PinSetLow => "pin_set_low".into(),
        Builtin::PinToggle => "pin_toggle".into(),
        Builtin::Log { level, pieces } => format!("log.{level}[{}]", format_text(pieces)),
        Builtin::ClockNow => "clock_now".into(),
        Builtin::FaultLogCount => "fault_log_count".into(),
        Builtin::Tick => "tick".into(),
        Builtin::Par(id) => format!("par[{}]", m.function(*id).name),
        Builtin::ThreadScope => "thread_scope".into(),
        Builtin::Spawn(id) => format!("spawn[{}]", m.function(*id).name),
        Builtin::Encode(id) => format!("encode[{}]", short(&m.adt(*id).name)),
        Builtin::Decode(id) => format!("decode[{}]", short(&m.adt(*id).name)),
        Builtin::FromCounts => "from_counts".into(),
        Builtin::TryFrom { lo, hi } => format!("try_from[{lo}..={hi}]"),
        Builtin::Clamp { lo, hi } => format!("clamp[{lo}..={hi}]"),
    }
}
