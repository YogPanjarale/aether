//! Calls: user functions and methods, variant constructors, and the
//! built-in operations.

use aether_resolve::builtins::PreludeKind;
use aether_resolve::{DefId, DefKind, Res};
use aether_syntax::ast::{self, Arg, Expr, ExprKind};
use aether_syntax::units::{self, QuantityKind};
use aether_types::Ty as SrcTy;

use super::expr::strip;
use super::{Fb, SysItem};
use crate::*;

/// How a method takes its receiver.
#[derive(Clone, Copy)]
enum Recv {
    Value,
    Ref,
    RefVar,
}

impl Fb<'_, '_> {
    /// Ends the block with a call; `dest` holds the result after it.
    pub(super) fn call(&mut self, callee: Callee, args: Vec<Operand>, dest: Place) {
        if let Callee::Fn(f) = callee
            && self.cx.module.function(f).frame.is_some()
        {
            // The argument of `group.spawn` starts as a task of its own.
            if let Some([group, capacity]) = self.spawning.take() {
                let mut all = vec![group, capacity];
                all.extend(args);
                return self.call(Callee::Spawn(f), all, dest);
            }
            return self.await_call(f, args, dest);
        }
        // Arrays passed where slices are wanted.
        let params: Vec<Option<Ty>> = match &callee {
            Callee::Fn(f) => self.wanted(*f),
            // The frame comes first.
            Callee::Start(f) => std::iter::once(None).chain(self.wanted(*f)).collect(),
            Callee::Spawn(f) => [None, None].into_iter().chain(self.wanted(*f)).collect(),
            Callee::Poll(_) => Vec::new(),
            Callee::Value(Operand::Copy(f) | Operand::Move(f)) => match self.place_ty(f) {
                Ty::Fn { params, .. } => params.into_iter().map(Some).collect(),
                _ => Vec::new(),
            },
            Callee::Value(_) | Callee::Dyn(_) => Vec::new(),
            Callee::Builtin(Builtin::UartWrite) => {
                vec![
                    None,
                    Some(Ty::reference(false, Ty::Slice(Box::new(Ty::Int(IntTy::U8))))),
                ]
            }
            Callee::Builtin(Builtin::UartRead) => {
                vec![
                    None,
                    Some(Ty::reference(true, Ty::Slice(Box::new(Ty::Int(IntTy::U8))))),
                ]
            }
            Callee::Builtin(Builtin::Decode(_)) => {
                vec![Some(Ty::reference(
                    false,
                    Ty::Slice(Box::new(Ty::Int(IntTy::U8))),
                ))]
            }
            Callee::Builtin(Builtin::Encode(_)) => {
                vec![
                    None,
                    Some(Ty::reference(true, Ty::Slice(Box::new(Ty::Int(IntTy::U8))))),
                ]
            }
            // The element a collection is given, which can be a box made
            // into a `dyn` one (SPEC F.13).
            Callee::Builtin(
                Builtin::VecPush | Builtin::ListPush | Builtin::ListTryPush | Builtin::RingPushOverwrite,
            ) => match args.first().and_then(|a| self.arg_ty(a)) {
                Some(Ty::Ref { inner, .. }) => match *inner {
                    Ty::Vec(x, _) | Ty::List(x, _) | Ty::Ring(x, _) => vec![None, Some(*x)],
                    _ => Vec::new(),
                },
                _ => Vec::new(),
            },
            Callee::Builtin(Builtin::MapInsert | Builtin::MapTryInsert) => {
                match args.first().and_then(|a| self.arg_ty(a)) {
                    Some(Ty::Ref { inner, .. }) => match *inner {
                        Ty::Map(_, v, _) => vec![None, None, Some(*v)],
                        _ => Vec::new(),
                    },
                    _ => Vec::new(),
                }
            }
            Callee::Builtin(_) => Vec::new(),
        };
        let args = args
            .into_iter()
            .enumerate()
            .map(|(i, a)| match params.get(i).cloned().flatten() {
                Some(want) => self.coerce(a, &want),
                None => a,
            })
            .collect();
        // Any user function can raise, if only `ArithmeticFault`; built-in
        // operations don't, apart from `tick` (`TimingFault`).
        let unwind = match callee {
            Callee::Fn(_)
            | Callee::Poll(_)
            | Callee::Value(_)
            | Callee::Dyn(_)
            | Callee::Builtin(Builtin::Tick | Builtin::Par(_) | Builtin::ThreadScope) => self.unwind(),
            Callee::Builtin(_) | Callee::Start(_) | Callee::Spawn(_) => Unwind::Continue,
        };
        let diverges = self.place_ty(&dest) == Ty::Never;
        let next = (!diverges).then(|| self.new_block());
        self.terminate(Terminator::Call {
            callee,
            args,
            dest: dest.clone(),
            next,
            unwind,
        });
        if let Some(next) = next {
            self.switch_to(next);
            if dest.proj.is_empty() {
                self.set_flag(dest.local, true);
            }
        }
    }

    /// The types `f`'s parameters want, where an argument may need
    /// coercing: from its signature, so that it doesn't matter whether its
    /// body has been built yet. `None` for `self`, which never needs it.
    fn wanted(&mut self, f: FnId) -> Vec<Option<Ty>> {
        let sig = self
            .cx
            .defs
            .get(&f)
            .and_then(|(d, targs)| match self.cx.types.items.get(d) {
                Some(aether_types::ItemSig::Fn(sig)) => Some((sig, targs)),
                _ => None,
            });
        if let Some((sig, targs)) = sig {
            let has_self = sig.self_param.is_some();
            let params: Vec<aether_types::Ty> = sig.params.iter().map(|(_, t)| t.subst(targs)).collect();
            let mut out: Vec<Option<Ty>> = Vec::new();
            if has_self {
                out.push(None);
            }
            for t in &params {
                out.push(Some(self.cx.ty(t)));
            }
            return out;
        }
        // Functions the compiler makes, such as `par` bodies, are built
        // before they're called.
        let g = self.cx.module.function(f);
        (1..=g.params)
            .map(|i| g.locals.get(i as usize).map(|l| l.ty.clone()))
            .collect()
    }

    /// `f(args).await`: starts the call in a frame that is a local of
    /// this function, then polls it, suspending until it has returned.
    fn await_call(&mut self, f: FnId, args: Vec<Operand>, dest: Place) {
        let frame = self.temp(Ty::Frame(f));
        let r = self.temp(Ty::reference(true, Ty::Frame(f)));
        self.assign(
            Place::local(r),
            Rvalue::Ref {
                mutable: true,
                place: Place::local(frame),
            },
        );
        let mut all = vec![Operand::Copy(Place::local(r))];
        all.extend(args);
        let u = self.unit();
        self.call(Callee::Start(f), all, u);
        self.wait(dest, |fb, t| {
            let r = fb.temp(Ty::reference(true, Ty::Frame(f)));
            fb.assign(
                Place::local(r),
                Rvalue::Ref {
                    mutable: true,
                    place: Place::local(frame),
                },
            );
            fb.call(
                Callee::Poll(f),
                vec![Operand::Copy(Place::local(r))],
                Place::local(t),
            );
        });
    }

    /// The loop of an awaited operation: `step` writes a `T?` to its
    /// local; `None` suspends, to run `step` again at the next poll, and
    /// `Some(x)` writes `x` to `dest`.
    pub(super) fn wait(&mut self, dest: Place, step: impl FnOnce(&mut Self, Local)) {
        let ty = Ty::Option(Box::new(self.place_ty(&dest)));
        let head = self.new_block();
        self.goto(head);
        self.switch_to(head);
        let t = self.temp(ty);
        step(self, t);
        let d = self.temp(Ty::Int(IntTy::U32));
        self.assign(Place::local(d), Rvalue::Variant(Place::local(t)));
        let (pending, ready) = (self.new_block(), self.new_block());
        self.terminate(Terminator::Switch {
            value: Operand::Copy(Place::local(d)),
            cases: vec![(0, pending), (1, ready)],
            default: None,
        });
        self.switch_to(pending);
        self.terminate(Terminator::Suspend { resume: head });
        self.switch_to(ready);
        let v = self.use_place(Place::local(t).project(Proj::Variant(1)).field(0));
        self.assign(dest, Rvalue::Use(v));
    }

    /// `sleep(d).await`: waits until the clock reads `now + d`.
    fn sleep(&mut self, dest: Place, d: &Expr) {
        let i64t = Ty::Int(IntTy::I64);
        let d = self.operand(d);
        let now = self.temp(i64t.clone());
        self.builtin_into(Place::local(now), Builtin::ClockNow, Vec::new());
        let until = self.temp(i64t.clone());
        let sum = self.checked(BinOp::Add, Operand::Copy(Place::local(now)), d, i64t);
        self.assign(Place::local(until), sum);
        let head = self.new_block();
        self.goto(head);
        self.switch_to(head);
        let ready = self.temp(Ty::Bool);
        self.builtin_into(
            Place::local(ready),
            Builtin::WaitUntil,
            vec![Operand::Copy(Place::local(until))],
        );
        let (pending, done) = (self.new_block(), self.new_block());
        self.terminate(Terminator::If {
            cond: Operand::Copy(Place::local(ready)),
            then: done,
            else_: pending,
        });
        self.switch_to(pending);
        self.terminate(Terminator::Suspend { resume: head });
        self.switch_to(done);
        self.assign(dest, Rvalue::Use(Operand::Const(Const::Unit)));
    }

    /// `js_event(key).await` and `io_event(key).await`: wait for JavaScript
    /// or the runtime to signal `key`.
    fn js_event(&mut self, dest: Place, key: &Expr) {
        let key = self.operand(key);
        let head = self.new_block();
        self.goto(head);
        self.switch_to(head);
        let ready = self.temp(Ty::Bool);
        self.builtin_into(Place::local(ready), Builtin::WaitSignal, vec![key]);
        let (pending, done) = (self.new_block(), self.new_block());
        self.terminate(Terminator::If {
            cond: Operand::Copy(Place::local(ready)),
            then: done,
            else_: pending,
        });
        self.switch_to(pending);
        self.terminate(Terminator::Suspend { resume: head });
        self.switch_to(done);
        self.assign(dest, Rvalue::Use(Operand::Const(Const::Unit)));
    }

    pub(super) fn builtin_into(&mut self, dest: Place, b: Builtin, args: Vec<Operand>) {
        self.call(Callee::Builtin(b), args, dest);
    }

    fn arg_ty(&self, o: &Operand) -> Option<Ty> {
        match o {
            Operand::Copy(p) | Operand::Move(p) => Some(self.place_ty(p)),
            Operand::Const(_) => None,
        }
    }

    /// `Box.new(x)` (SPEC F.13). With `exhausted = raise`, a full heap
    /// raises `MemoryFault.Exhausted`; with `error`, the result is a
    /// `Result` with `x` back.
    fn box_new(&mut self, dest: Place, e: &Expr, args: &[Arg]) {
        let Some(a) = args.first() else { return };
        let x = self.operand(&a.value);
        let h = match self.src(e) {
            SrcTy::Box(_, h) => h,
            SrcTy::Result(ok, _) => match *ok {
                SrcTy::Box(_, h) => {
                    let h = self.cx.heap(&h);
                    self.builtin_into(dest, Builtin::BoxTryNew(h), vec![x]);
                    return;
                }
                _ => return,
            },
            _ => return,
        };
        let h = self.cx.heap(&h);
        let boxed = self.ty_of(e);
        let out = self.temp(boxed.clone());
        let r = self.temp(Ty::reference(true, boxed));
        self.assign(
            Place::local(r),
            Rvalue::Ref {
                mutable: true,
                place: Place::local(out),
            },
        );
        let ok = self.temp(Ty::Bool);
        self.builtin_into(
            Place::local(ok),
            Builtin::BoxNew(h),
            vec![x, Operand::Copy(Place::local(r))],
        );
        self.assert(Operand::Copy(Place::local(ok)), RuntimeFault::Memory);
        let boxed = self.use_place(Place::local(out));
        self.assign(dest, Rvalue::Use(boxed));
    }

    pub(super) fn call_into(&mut self, dest: Place, e: &Expr) {
        // A call of a function value or closure (SPEC F.9).
        if let ExprKind::Call { callee, args } = &e.kind
            && !matches!(
                self.cx.res.get(self.file, strip(callee).span),
                Some(Res::Def(_) | Res::Prelude(_))
            )
            && let ExprKind::Name(_)
            | ExprKind::Field { .. }
            | ExprKind::Call { .. }
            | ExprKind::MethodCall { .. }
            | ExprKind::Index { .. } = &strip(callee).kind
            && matches!(
                self.src(callee),
                aether_types::Ty::Fn { .. } | aether_types::Ty::Ref { .. }
            )
        {
            let f = self.operand(callee);
            let ops = args.iter().map(|a| self.operand(&a.value)).collect();
            self.call(Callee::Value(f), ops, dest);
            return;
        }
        match &e.kind {
            ExprKind::Call { callee, args } => match &strip(callee).kind {
                ExprKind::Name(id) => match self.cx.res.get(self.file, id.span) {
                    Some(Res::Def(d))
                        if matches!(self.cx.res.def(d).kind, DefKind::Fn | DefKind::Method { .. }) =>
                    {
                        self.user_call(dest, d, None, args, e.span);
                    }
                    Some(Res::Prelude(p)) if p.kind == PreludeKind::Fn => {
                        if let [a] = args.as_slice() {
                            if matches!(p.name, "js_event" | "io_event") {
                                self.js_event(dest, &a.value);
                            } else {
                                self.sleep(dest, &a.value);
                            }
                        }
                    }
                    // `Full(x)` and `OutOfMemory(x)` are represented as `x`.
                    Some(Res::Prelude(p)) if matches!(p.name, "Full" | "OutOfMemory") => {
                        if let [a] = args.as_slice() {
                            self.expr_into(dest, &a.value);
                        }
                    }
                    Some(Res::Prelude(p)) => {
                        let ty = self.ty_of(e);
                        let ops = args.iter().map(|a| self.operand(&a.value)).collect();
                        let rv = self.variant(&ty, p.name, ops);
                        self.assign(dest, rv);
                    }
                    _ => {}
                },
                // `.Variant(x)`.
                ExprKind::Variant(name) => {
                    let ty = self.ty_of(e);
                    let ops = args.iter().map(|a| self.operand(&a.value)).collect();
                    let rv = self.variant(&ty, &name.name, ops);
                    self.assign(dest, rv);
                }
                _ => {}
            },
            ExprKind::MethodCall { receiver, name, args } => {
                if let aether_types::Ty::Iter(_) = self.src(receiver) {
                    self.consume_into(dest, receiver, name, args);
                } else {
                    self.method_into(dest, e, receiver, name, args);
                }
            }
            _ => {}
        }
    }

    /// A call to a user function, with its receiver already worked out.
    /// A generic function's call is to the instance for its type arguments,
    /// which the type checker recorded at `span`.
    fn user_call(
        &mut self,
        dest: Place,
        d: DefId,
        recv: Option<Operand>,
        args: &[Arg],
        span: aether_syntax::Span,
    ) {
        let Some(aether_types::ItemSig::Fn(sig)) = self.cx.types.items.get(&d) else {
            return;
        };
        let names: Vec<String> = sig.params.iter().map(|(n, _)| n.clone()).collect();
        let ops = self.arguments(&names, args);
        let mut all: Vec<Operand> = recv.into_iter().collect();
        all.extend(ops);
        let mut targs: Vec<aether_types::Ty> = self
            .cx
            .types
            .instances
            .get(&(self.file, span.lo, span.hi))
            .map(|ts| ts.iter().map(|t| t.subst(&self.cx.subst)).collect())
            .unwrap_or_default();
        // Through a trait object: the method's slot in the vtable (SPEC
        // F.12).
        if let DefKind::TraitMethod { trait_ } = self.cx.res.def(d).kind
            && let Some(aether_types::Ty::Dyn(_)) = targs.first()
        {
            let slot = self
                .cx
                .dyn_methods(trait_)
                .iter()
                .position(|&m| m == d)
                .unwrap_or(0);
            self.call(Callee::Dyn(slot as u32), all, dest);
            return;
        }
        let mut d = d;
        // Through a bound: `Self` is known in this instance, so the call
        // goes to its type's implementation, with the type's arguments
        // before the method's own.
        if let DefKind::TraitMethod { .. } = self.cx.res.def(d).kind
            && let Some(aether_types::Ty::Adt(owner, oargs)) = targs.first().cloned()
        {
            let name = &self.cx.res.def(d).name;
            if let Some(&m) = self
                .cx
                .res
                .methods
                .get(&owner)
                .and_then(|ms| ms.iter().find(|&&m| self.cx.res.def(m).name == *name))
            {
                let fn_sig = |d| match self.cx.types.items.get(&d) {
                    Some(aether_types::ItemSig::Fn(sig)) => Some(sig.clone()),
                    _ => None,
                };
                // The trait method's own type arguments, without its
                // associated types, which the implementation names itself.
                // A generic trait's arguments come next; the
                // implementation's signature names them itself (SPEC
                // F.14).
                let (own, trait_args) = fn_sig(d).map_or((targs.len() - 1, 0), |s| {
                    (s.generics.len() - s.outer - s.assoc.len(), s.outer - 1)
                });
                let mut all = oargs;
                all.extend(targs.drain(1..).skip(trait_args).take(own));
                // The implementation's own associated types, of its
                // block's parameters.
                if let Some(sig) = fn_sig(m) {
                    for a in &sig.assoc {
                        let t = match all.get(a.param as usize) {
                            Some(aether_types::Ty::Adt(o, args)) => aether_types::traits::project(
                                self.cx.res,
                                self.cx.types,
                                *o,
                                args,
                                a.trait_,
                                &a.name,
                            ),
                            _ => None,
                        };
                        all.push(t.unwrap_or(aether_types::Ty::Error));
                    }
                }
                d = m;
                targs = all;
            }
        }
        let f = self.cx.instance(d, targs);
        self.call(Callee::Fn(f), all, dest);
    }

    /// Arguments in source order, then placed by parameter: positional ones
    /// first, then named ones by name.
    fn arguments(&mut self, params: &[String], args: &[Arg]) -> Vec<Operand> {
        let mut slots: Vec<Option<Operand>> = vec![None; params.len()];
        let mut next = 0;
        for a in args {
            let v = self.operand(&a.value);
            let i = match &a.name {
                Some(n) => params.iter().position(|p| *p == n.name).unwrap_or(next),
                None => next,
            };
            if a.name.is_none() {
                next += 1;
            }
            if let Some(slot) = slots.get_mut(i) {
                *slot = Some(v);
            }
        }
        slots
            .into_iter()
            .map(|s| s.unwrap_or(Operand::Const(Const::Unit)))
            .collect()
    }

    /// The receiver as a method takes it: the value, or a reference to it.
    fn receiver(&mut self, e: &Expr, how: Recv) -> Operand {
        let p = self.place(e);
        let p = self.deref_all(p);
        match how {
            Recv::Value => self.use_place(p),
            Recv::Ref | Recv::RefVar => {
                let mutable = matches!(how, Recv::RefVar);
                let ty = Ty::reference(mutable, self.place_ty(&p));
                let t = self.temp(ty);
                self.assign(Place::local(t), Rvalue::Ref { mutable, place: p });
                Operand::Copy(Place::local(t))
            }
        }
    }

    /// The channel or pool a name stands for.
    fn sys_item(&self, e: &Expr) -> Option<SysItem> {
        let e = strip(e);
        let id = match &e.kind {
            ExprKind::Name(id) => id,
            // `ch.tx`, `ch.rx`.
            ExprKind::Field { base, .. } => match &strip(base).kind {
                ExprKind::Name(id) => id,
                _ => return None,
            },
            _ => return None,
        };
        match self.cx.res.get(self.file, id.span)? {
            Res::Local(l) => self.cx.items.get(&l).copied(),
            _ => None,
        }
    }

    pub(super) fn channel(&self, e: &Expr) -> Option<ChannelId> {
        match self.sys_item(e)? {
            SysItem::Channel(c) => Some(c),
            _ => None,
        }
    }

    /// `ch.mine().tx` or `ch.of(i).rx` (SPEC E.21): the `PerCore` channel,
    /// and the core's expression, `None` for `mine()`.
    fn core_endpoint<'e>(&self, e: &'e Expr) -> Option<(ChannelId, Option<&'e Expr>)> {
        let ExprKind::Field { base, .. } = &strip(e).kind else {
            return None;
        };
        let ExprKind::MethodCall { receiver, name, args } = &strip(base).kind else {
            return None;
        };
        let Some(SysItem::CoreChannel(c)) = self.sys_item(receiver) else {
            return None;
        };
        match (name.name.as_str(), args.as_slice()) {
            ("mine", []) => Some((c, None)),
            ("of", [a]) => Some((c, Some(&a.value))),
            _ => None,
        }
    }

    /// The handle of a core's channel: this core's for `None`, else core
    /// `core`'s, which must be below the count (`ContractFault`).
    fn core_handle(&mut self, c: ChannelId, core: Option<&Expr>) -> Operand {
        let size = Ty::Int(IntTy::Size);
        let i = self.temp(size.clone());
        match core {
            None => self.builtin_into(Place::local(i), Builtin::CoreId, Vec::new()),
            Some(e) => {
                let v = self.operand(e);
                self.assign(Place::local(i), Rvalue::Use(v));
                let n = self.temp(size);
                self.builtin_into(Place::local(n), Builtin::CoreCount, Vec::new());
                let ok = self.temp(Ty::Bool);
                self.assign(
                    Place::local(ok),
                    Rvalue::Binary(
                        BinOp::Lt,
                        Operand::Copy(Place::local(i)),
                        Operand::Copy(Place::local(n)),
                    ),
                );
                self.assert(Operand::Copy(Place::local(ok)), RuntimeFault::Contract);
            }
        }
        let h = self.temp(Ty::Int(IntTy::U64));
        self.builtin_into(
            Place::local(h),
            Builtin::CoreChannel(c),
            vec![Operand::Copy(Place::local(i))],
        );
        Operand::Copy(Place::local(h))
    }

    fn method_into(&mut self, dest: Place, e: &Expr, receiver: &Expr, name: &ast::Ident, args: &[Arg]) {
        let key = (self.file, e.span.lo, e.span.hi);
        let m = name.name.as_str();
        // A user function: `x.m()`, `T.f()` or `module.f()`.
        if let Some(&d) = self.cx.types.calls.get(&key) {
            let recv = match self.cx.types.items.get(&d) {
                Some(aether_types::ItemSig::Fn(sig)) => sig.self_param,
                _ => None,
            };
            let recv = recv.map(|p| {
                let how = match p {
                    ast::SelfParam::Value => Recv::Value,
                    ast::SelfParam::Ref => Recv::Ref,
                    ast::SelfParam::RefVar => Recv::RefVar,
                };
                self.receiver(receiver, how)
            });
            self.user_call(dest, d, recv, args, e.span);
            return;
        }
        // `s.spawn(f)` (SPEC F.11).
        if m == "spawn"
            && let aether_types::Ty::Scope = self.src(receiver)
        {
            let h = self.operand(receiver);
            let Some(a) = args.first() else { return };
            let ExprKind::Closure(c) = &strip(&a.value).kind else {
                return;
            };
            let Some(scope) = self.thread_scope else { return };
            let t = self.ty_of(&a.value);
            let f = Place::local(self.temp(t));
            let Some(id) = self.closure_as(f.clone(), strip(&a.value), c, super::closure::Role::Spawn(scope))
            else {
                return;
            };
            self.builtin_into(dest, Builtin::Spawn(id), vec![h, Operand::Copy(f)]);
            return;
        }
        let values = |fb: &mut Self| args.iter().map(|a| fb.operand(&a.value)).collect::<Vec<_>>();
        // Channels between cores (SPEC E.21).
        if let Some((c, core)) = self.core_endpoint(receiver) {
            let h = self.core_handle(c, core);
            if m == "recv" {
                self.wait(dest, |fb, t| {
                    fb.builtin_into(Place::local(t), Builtin::CoreRecv(c), vec![h.clone()])
                });
                return;
            }
            let b = match m {
                "send" => Builtin::CoreSend(c),
                "try_send" => Builtin::CoreTrySend(c),
                _ => Builtin::CoreTryRecv(c),
            };
            let mut ops = vec![h];
            ops.extend(values(self));
            self.builtin_into(dest, b, ops);
            return;
        }
        // Channels and pools.
        match self.sys_item(receiver) {
            Some(SysItem::Replies(c)) => {
                // Reply slots (SPEC E.22).
                match m {
                    "reserve" => self.builtin_into(dest, Builtin::ReplyReserve(c), Vec::new()),
                    "answer" => {
                        let ops = values(self);
                        self.builtin_into(dest, Builtin::ReplyAnswer(c), ops);
                    }
                    "wait" => {
                        let ticket = values(self).remove(0);
                        let ok = self.temp(Ty::Bool);
                        self.builtin_into(Place::local(ok), Builtin::ReplyOwns(c), vec![ticket.clone()]);
                        self.assert(Operand::Copy(Place::local(ok)), RuntimeFault::Contract);
                        self.wait(dest, |fb, t| {
                            fb.builtin_into(Place::local(t), Builtin::ReplyWait(c), vec![ticket.clone()])
                        });
                    }
                    _ => self.builtin_into(dest, Builtin::CoreCount, Vec::new()),
                }
                return;
            }
            Some(SysItem::Executor | SysItem::CoreChannel(_)) => {
                // `cores.id()`, `cores.count()` and `ch.count()`.
                let b = if m == "id" {
                    Builtin::CoreId
                } else {
                    Builtin::CoreCount
                };
                self.builtin_into(dest, b, Vec::new());
                return;
            }
            Some(SysItem::Channel(c)) => {
                if m == "recv" {
                    self.wait(dest, |fb, t| {
                        fb.builtin_into(Place::local(t), Builtin::Recv(c), Vec::new())
                    });
                    return;
                }
                let b = match m {
                    "send" => Builtin::Send(c),
                    "try_send" => Builtin::TrySend(c),
                    "take" => Builtin::Take(c),
                    _ => Builtin::TryRecv(c),
                };
                let ops = values(self);
                self.builtin_into(dest, b, ops);
                return;
            }
            Some(SysItem::Pool(p)) => {
                let ops = values(self);
                self.builtin_into(dest, Builtin::PoolTake(p), ops);
                return;
            }
            None => {}
        }
        // A peripheral taken from the board is a value too.
        if !self.is_value(receiver) && self.board_path(receiver).is_none() {
            self.associated(dest, e, receiver, m, args);
            return;
        }
        let mut t = self.src(receiver);
        while let SrcTy::Ref { inner, .. }
        | SrcTy::Owned(inner)
        | SrcTy::Box(inner, _)
        | SrcTy::Slot(inner, _) = t
        {
            t = *inner;
        }
        // An array or slice's length.
        if matches!(t, SrcTy::Array(..) | SrcTy::Slice(_)) && m == "len" {
            let place = self.place(receiver);
            let place = self.deref_all(place);
            self.assign(dest, Rvalue::Len(place));
            return;
        }
        let (b, how) = match (&t, m) {
            (SrcTy::Vec(..), "push") => (Builtin::VecPush, Recv::RefVar),
            (SrcTy::Vec(..), "len") => (Builtin::VecLen, Recv::Ref),
            (SrcTy::Vec(..), "get") => (Builtin::VecGet, Recv::Ref),
            (SrcTy::Ring(..), "push_overwrite") => (Builtin::RingPushOverwrite, Recv::RefVar),
            // With `exhausted = raise`, a failed push raises
            // `MemoryFault.Exhausted`.
            (SrcTy::List(_, h), "push") => {
                if self.cx.types.heaps.get(h) == Some(&aether_types::Exhausted::Error) {
                    (Builtin::ListTryPush, Recv::RefVar)
                } else {
                    let ops = values(self);
                    let r = self.receiver(receiver, Recv::RefVar);
                    let mut all = vec![r];
                    all.extend(ops);
                    let ok = self.temp(Ty::Bool);
                    self.builtin_into(Place::local(ok), Builtin::ListPush, all);
                    self.assert(Operand::Copy(Place::local(ok)), RuntimeFault::Memory);
                    self.assign(dest, Rvalue::Use(Operand::Const(Const::Unit)));
                    return;
                }
            }
            (SrcTy::Text(h), "write" | "push_str" | "push") => {
                let raise = self.cx.types.heaps.get(h) != Some(&aether_types::Exhausted::Error);
                self.text_write(dest, receiver, m, args, raise);
                return;
            }
            (SrcTy::Text(_), "len") => (Builtin::TextLen, Recv::Ref),
            (SrcTy::Map(_, _, h), "insert") => {
                if self.cx.types.heaps.get(h) == Some(&aether_types::Exhausted::Error) {
                    (Builtin::MapTryInsert, Recv::RefVar)
                } else {
                    // The old value comes back through a temporary; a
                    // failed insert raises `MemoryFault.Exhausted`.
                    let ops = values(self);
                    let r = self.receiver(receiver, Recv::RefVar);
                    let old_ty = self.ty_of(e);
                    let old = self.temp(old_ty.clone());
                    let out = self.temp(Ty::reference(true, old_ty));
                    self.assign(
                        Place::local(out),
                        Rvalue::Ref {
                            mutable: true,
                            place: Place::local(old),
                        },
                    );
                    let mut all = vec![r];
                    all.extend(ops);
                    all.push(Operand::Copy(Place::local(out)));
                    let ok = self.temp(Ty::Bool);
                    self.builtin_into(Place::local(ok), Builtin::MapInsert, all);
                    self.assert(Operand::Copy(Place::local(ok)), RuntimeFault::Memory);
                    self.assign(dest, Rvalue::Use(Operand::Move(Place::local(old))));
                    return;
                }
            }
            (SrcTy::Map(..), "get") => (Builtin::MapGet, Recv::Ref),
            (SrcTy::Map(..), "contains_key") => (Builtin::MapContains, Recv::Ref),
            (SrcTy::Map(..), "remove") => (Builtin::MapRemove, Recv::RefVar),
            (SrcTy::Map(..), "len") => (Builtin::MapLen, Recv::Ref),
            (SrcTy::TaskGroup(n), "spawn") => {
                // The call goes through `call`, which spawns it instead of
                // awaiting it.
                let group = self.receiver(receiver, Recv::RefVar);
                let capacity = Operand::Const(Const::Int(self.cx.constant(n) as i128, IntTy::U64));
                self.spawning = Some([group, capacity]);
                if let [a] = args {
                    self.expr_into(dest, &a.value);
                }
                self.spawning = None;
                return;
            }
            (SrcTy::TaskGroup(_), "len") => (Builtin::GroupLen, Recv::Ref),
            (SrcTy::List(..), "clear") => (Builtin::ListClear, Recv::RefVar),
            (SrcTy::Map(..), "clear") => (Builtin::MapClear, Recv::RefVar),
            (SrcTy::Text(_), "clear") => (Builtin::TextClear, Recv::RefVar),
            (SrcTy::List(..), "len") => (Builtin::ListLen, Recv::Ref),
            (SrcTy::List(..), "pop") => (Builtin::ListPop, Recv::RefVar),
            (SrcTy::List(..), "get") => (Builtin::ListGet, Recv::Ref),
            (SrcTy::Ring(..), "len") => (Builtin::RingLen, Recv::Ref),
            (SrcTy::Adt(d, _), "encode") => match self.cx.adts.get(d) {
                Some(id) => (Builtin::Encode(*id), Recv::Ref),
                None => return,
            },
            (SrcTy::Builtin(d), _) => match (self.cx.res.def(*d).name.as_str(), m) {
                ("Adc", "read") => (Builtin::AdcRead, Recv::RefVar),
                ("Uart", "read") => (Builtin::UartRead, Recv::RefVar),
                ("Uart", "write") => (Builtin::UartWrite, Recv::RefVar),
                ("Pin", "into_output") => (Builtin::PinIntoOutput, Recv::Value),
                ("OutputPin", "set_high") => (Builtin::PinSetHigh, Recv::RefVar),
                ("OutputPin", "set_low") => (Builtin::PinSetLow, Recv::RefVar),
                ("OutputPin", "toggle") => (Builtin::PinToggle, Recv::RefVar),
                _ => return,
            },
            (SrcTy::Result(..) | SrcTy::Option(_), "or_raise") => {
                self.or_raise(dest, receiver, args);
                return;
            }
            (SrcTy::Option(_), "is_some" | "is_none") | (SrcTy::Result(..), "is_ok" | "is_err") => {
                // `Some` is variant 1 of an option, `Ok` variant 0 of a
                // result.
                let r = self.place(receiver);
                let want = i128::from(matches!(m, "is_some" | "is_err"));
                let d = self.temp(Ty::Int(IntTy::U32));
                self.assign(Place::local(d), Rvalue::Variant(r));
                let rv = Rvalue::Binary(
                    BinOp::Eq,
                    Operand::Copy(Place::local(d)),
                    Operand::Const(Const::Int(want, IntTy::U32)),
                );
                self.assign(dest, rv);
                return;
            }
            (SrcTy::Result(..) | SrcTy::Option(_), "unwrap_or") => {
                self.unwrap_or(dest, receiver, args);
                return;
            }
            (SrcTy::Float(_), "abs" | "sqrt" | "sin" | "cos") => {
                let op = match m {
                    "abs" => UnOp::Abs,
                    "sqrt" => UnOp::Sqrt,
                    "sin" => UnOp::Sin,
                    _ => UnOp::Cos,
                };
                let x = self.operand(receiver);
                self.assign(dest, Rvalue::Unary(op, x));
                return;
            }
            (SrcTy::Quantity(k), "value_in") => {
                self.value_in(dest, receiver, *k, args);
                return;
            }
            (SrcTy::Float(_), "round" | "floor" | "ceil") => {
                let mode = match m {
                    "round" => Rounding::Round,
                    "floor" => Rounding::Floor,
                    _ => Rounding::Ceil,
                };
                let x = self.operand(receiver);
                let Ty::Int(to) = self.ty_of(e) else { return };
                self.assign(dest, Rvalue::FloatToInt(mode, x, to));
                return;
            }
            _ => return,
        };
        // Arguments are worked out before the receiver is borrowed
        // (SPEC 9.2).
        let ops = values(self);
        let r = self.receiver(receiver, how);
        let mut all = vec![r];
        all.extend(ops);
        self.builtin_into(dest, b, all);
    }

    /// `T.f(...)` where `T` isn't a value: a variant with a payload, a
    /// collection's `new`, a service, or a built-in associated function.
    fn associated(&mut self, dest: Place, e: &Expr, receiver: &Expr, m: &str, args: &[Arg]) {
        let r = match &strip(receiver).kind {
            ExprKind::Name(id) => self.cx.res.get(self.file, id.span),
            ExprKind::Field { name, .. } => self.cx.res.get(self.file, name.span),
            _ => None,
        };
        match r {
            Some(Res::Prelude(p)) if p.kind == PreludeKind::Service => match p.name {
                "log" => {
                    if let Some(a) = args.first() {
                        self.log(dest, m, &a.value);
                    }
                }
                "clock" => self.builtin_into(dest, Builtin::ClockNow, Vec::new()),
                "thread" => {
                    let Some(a) = args.first() else { return };
                    let ExprKind::Closure(c) = &strip(&a.value).kind else {
                        return;
                    };
                    let t = self.ty_of(&a.value);
                    let f = Place::local(self.temp(t));
                    self.closure_as(f.clone(), strip(&a.value), c, super::closure::Role::Scope);
                    self.builtin_into(dest, Builtin::ThreadScope, vec![Operand::Copy(f)]);
                }
                _ => self.builtin_into(dest, Builtin::FaultLogCount, Vec::new()),
            },
            Some(Res::Prelude(p)) if p.name == "Vec" => self.builtin_into(dest, Builtin::VecNew, Vec::new()),
            Some(Res::Prelude(p)) if p.name == "Ring" => {
                self.builtin_into(dest, Builtin::RingNew, Vec::new())
            }
            Some(Res::Prelude(p)) if p.name == "List" => {
                self.builtin_into(dest, Builtin::ListNew, Vec::new())
            }
            Some(Res::Prelude(p)) if p.name == "Box" => self.box_new(dest, e, args),
            Some(Res::Prelude(p)) if p.name == "Slot" => {
                // `Slot.new(x)` (SPEC F.15): `x` moves in, with its type's
                // vtable.
                let Some(a) = args.first() else { return };
                let x = self.operand(&a.value);
                let Ty::Slot(inner, size) = self.ty_of(e) else {
                    return;
                };
                let Ty::Dyn(trait_) = *inner else { return };
                let t = self.ty_of(&a.value);
                if let Some(vtable) = self.cx.vtable(&t, &trait_) {
                    self.assign(
                        dest,
                        Rvalue::DynSlot {
                            value: x,
                            vtable,
                            size,
                        },
                    );
                }
            }
            Some(Res::Prelude(p)) if p.name == "Text" => {
                self.builtin_into(dest, Builtin::TextNew, Vec::new())
            }
            Some(Res::Prelude(p)) if p.name == "HashMap" => {
                self.builtin_into(dest, Builtin::MapNew, Vec::new())
            }
            // An empty group: no record yet (see `Callee::Spawn`).
            Some(Res::Prelude(p)) if p.name == "TaskGroup" => {
                self.assign(dest, Rvalue::Use(Operand::Const(Const::Int(0, IntTy::U64))))
            }
            _ => {
                let ty = self.ty_of(e);
                match m {
                    // `T.default()` (SPEC F.7), for the instance's type.
                    "default" => {
                        let t = self.src(e).subst(&self.cx.subst);
                        self.default_into(dest, &t);
                    }
                    "from_counts" => {
                        let names = ["raw", "full_scale", "bits"].map(String::from);
                        let ops = self.arguments(&names, args);
                        self.builtin_into(dest, Builtin::FromCounts, ops);
                    }
                    "decode" if matches!(self.src(e), SrcTy::Result(..)) => {
                        let SrcTy::Result(packet, _) = self.src(e) else {
                            unreachable!()
                        };
                        let id = match *packet {
                            SrcTy::Adt(d, _) => self.cx.adts.get(&d).copied(),
                            _ => None,
                        };
                        if let Some(id) = id {
                            let ops = args.iter().map(|a| self.operand(&a.value)).collect();
                            self.builtin_into(dest, Builtin::Decode(id), ops);
                        }
                    }
                    "try_from" | "clamp" => {
                        let target = match self.src(e) {
                            SrcTy::Result(t, _) if m == "try_from" => *t,
                            t => t,
                        };
                        let (lo, hi) = self.bounds(&target);
                        let ops = args.iter().map(|a| self.operand(&a.value)).collect();
                        let b = if m == "clamp" {
                            Builtin::Clamp { lo, hi }
                        } else {
                            Builtin::TryFrom { lo, hi }
                        };
                        self.builtin_into(dest, b, ops);
                    }
                    // A variant with a payload: `SensorFault.Implausible(t)`.
                    _ => {
                        let ops = args.iter().map(|a| self.operand(&a.value)).collect();
                        let rv = self.variant(&ty, m, ops);
                        self.assign(dest, rv);
                    }
                }
            }
        }
    }

    /// `T.default()` for a type that has it (SPEC F.7): zero, `false`,
    /// `'\0'` and `None`; each part of a tuple or array; a struct's
    /// `impl Default`, or each field's default where it derives it.
    pub(super) fn default_into(&mut self, dest: Place, t: &SrcTy) {
        let air = self.cx.ty(t);
        let scalar = match &air {
            Ty::Int(i) => Some(Const::Int(0, *i)),
            Ty::Float(f) => Some(Const::Float(0.0, *f)),
            Ty::Bool => Some(Const::Bool(false)),
            Ty::Char => Some(Const::Char('\0')),
            _ => None,
        };
        if let Some(c) = scalar {
            self.assign(dest, Rvalue::Use(Operand::Const(c)));
            return;
        }
        let part = |fb: &mut Self, t: &SrcTy| {
            let ty = fb.cx.ty(t);
            let l = fb.temp(ty);
            fb.default_into(Place::local(l), t);
            Operand::Move(Place::local(l))
        };
        match t {
            SrcTy::Option(_) => self.assign(dest, Rvalue::Aggregate(Aggregate::Option(air, 0), Vec::new())),
            // Empty collections, as `Vec.new()` makes them.
            SrcTy::Vec(..) => self.builtin_into(dest, Builtin::VecNew, Vec::new()),
            SrcTy::Ring(..) => self.builtin_into(dest, Builtin::RingNew, Vec::new()),
            SrcTy::List(..) => self.builtin_into(dest, Builtin::ListNew, Vec::new()),
            SrcTy::Text(_) => self.builtin_into(dest, Builtin::TextNew, Vec::new()),
            SrcTy::Map(..) => self.builtin_into(dest, Builtin::MapNew, Vec::new()),
            SrcTy::Tuple(ts) => {
                let ops = ts.iter().map(|t| part(self, t)).collect();
                self.assign(dest, Rvalue::Aggregate(Aggregate::Tuple, ops));
            }
            SrcTy::Array(x, n) => {
                let n = self.cx.constant(n);
                let v = part(self, x);
                self.assign(dest, Rvalue::Repeat(v, n));
            }
            SrcTy::Adt(owner, args) => {
                let own = self.cx.res.default_impls.contains_key(owner).then(|| {
                    self.cx
                        .res
                        .methods
                        .get(owner)
                        .and_then(|ms| ms.iter().copied().find(|&m| self.cx.res.def(m).name == "default"))
                });
                if let Some(Some(d)) = own {
                    let f = self.cx.instance(d, args.clone());
                    self.call(Callee::Fn(f), Vec::new(), dest);
                    return;
                }
                let Ty::Adt(id) = air else { return };
                let fields: Vec<SrcTy> = match self.cx.types.items.get(owner) {
                    Some(aether_types::ItemSig::Struct(fs)) => fs.iter().map(|f| f.ty.subst(args)).collect(),
                    _ => Vec::new(),
                };
                let ops = fields.iter().map(|t| part(self, t)).collect();
                self.assign(dest, Rvalue::Aggregate(Aggregate::Struct(id), ops));
            }
            _ => {}
        }
    }

    /// The values an integer or range type holds.
    fn bounds(&self, t: &SrcTy) -> (i128, i128) {
        match t {
            SrcTy::Range {
                lo, hi, inclusive, ..
            } => {
                let lo = i128::from(self.cx.constant(lo));
                let hi = i128::from(self.cx.constant(hi));
                (lo, if *inclusive { hi } else { hi - 1 })
            }
            SrcTy::Int(i) => aether_types::consts::int_range(*i),
            _ => (0, 0),
        }
    }

    /// `r.or_raise(f)`: the `Ok` or `Some` value, or raise `f`.
    fn or_raise(&mut self, dest: Place, receiver: &Expr, args: &[Arg]) {
        let r = self.place(receiver);
        // `Ok` is variant 0 of a `Result`, `Some` variant 1 of an option.
        let good = u32::from(matches!(self.place_ty(&r), Ty::Option(_)));
        let (ok, err) = (self.new_block(), self.new_block());
        let d = self.temp(Ty::Int(IntTy::U32));
        self.assign(Place::local(d), Rvalue::Variant(r.clone()));
        self.terminate(Terminator::Switch {
            value: Operand::Copy(Place::local(d)),
            cases: vec![(i128::from(good), ok), (i128::from(1 - good), err)],
            default: None,
        });
        self.switch_to(err);
        if let Some(a) = args.first() {
            let v = self.operand(&a.value);
            let unwind = self.unwind();
            self.terminate(Terminator::Raise { value: v, unwind });
        }
        self.switch_to(ok);
        let v = self.use_place(r.project(Proj::Variant(good)).field(0));
        self.assign(dest, Rvalue::Use(v));
    }

    /// `x.unwrap_or(default)`: the `Ok` or `Some` value, or `default`.
    /// The default waits in a temporary, which the scope drops if it isn't
    /// used.
    fn unwrap_or(&mut self, dest: Place, receiver: &Expr, args: &[Arg]) {
        let r = self.place(receiver);
        let Some(a) = args.first() else { return };
        let v = self.operand(&a.value);
        let t = self.temp(self.place_ty(&dest));
        self.assign(Place::local(t), Rvalue::Use(v));
        let good = u32::from(matches!(self.place_ty(&r), Ty::Option(_)));
        let (ok, other, join) = (self.new_block(), self.new_block(), self.new_block());
        let d = self.temp(Ty::Int(IntTy::U32));
        self.assign(Place::local(d), Rvalue::Variant(r.clone()));
        self.terminate(Terminator::Switch {
            value: Operand::Copy(Place::local(d)),
            cases: vec![(i128::from(good), ok), (i128::from(1 - good), other)],
            default: None,
        });
        self.switch_to(other);
        let v = self.use_place(Place::local(t));
        self.assign(dest.clone(), Rvalue::Use(v));
        self.terminate(Terminator::Goto(join));
        self.switch_to(ok);
        let v = self.use_place(r.project(Proj::Variant(good)).field(0));
        self.assign(dest, Rvalue::Use(v));
        self.terminate(Terminator::Goto(join));
        self.switch_to(join);
    }

    /// `e?`: the `Ok` or `Some` value, or return the `Err` or `None`.
    pub(super) fn try_into(&mut self, dest: Place, x: &Expr) {
        let r = self.place(x);
        let ty = self.place_ty(&r);
        let ret = self.local_ty(Local(0)).clone();
        let (good, bad) = match ty {
            Ty::Option(_) => (1, 0),
            _ => (0, 1),
        };
        let (ok, fail) = (self.new_block(), self.new_block());
        let d = self.temp(Ty::Int(IntTy::U32));
        self.assign(Place::local(d), Rvalue::Variant(r.clone()));
        self.terminate(Terminator::Switch {
            value: Operand::Copy(Place::local(d)),
            cases: if good == 0 {
                vec![(0, ok), (1, fail)]
            } else {
                vec![(0, fail), (1, ok)]
            },
            default: None,
        });
        self.switch_to(fail);
        let rv = match ty {
            Ty::Option(_) => Rvalue::Aggregate(Aggregate::Option(ret, 0), Vec::new()),
            _ => {
                let e = self.use_place(r.project(Proj::Variant(bad)).field(0));
                Rvalue::Aggregate(Aggregate::Result(ret, 1), vec![e])
            }
        };
        self.assign(Place::local(Local(0)), rv);
        self.exit_to(0);
        self.terminate(Terminator::Return);
        self.switch_to(ok);
        let v = self.use_place(r.project(Proj::Variant(good)).field(0));
        self.assign(dest, Rvalue::Use(v));
    }

    /// `q.value_in(unit)`: the quantity as a float in that unit.
    fn value_in(&mut self, dest: Place, receiver: &Expr, k: QuantityKind, args: &[Arg]) {
        let scale = match args.first().map(|a| &strip(&a.value).kind) {
            Some(ExprKind::Name(id)) => units::lookup(&id.name).map_or(1.0, |u| u.scale),
            _ => 1.0,
        };
        let x = self.operand(receiver);
        let Ty::Float(out) = self.place_ty(&dest) else {
            return;
        };
        if k == QuantityKind::Duration {
            // Nanoseconds to the unit: × 1e-9 / scale.
            let f = self.temp(Ty::Float(FloatTy::F64));
            self.assign(Place::local(f), Rvalue::Cast(x, Ty::Float(FloatTy::F64)));
            let v = self.temp(Ty::Float(FloatTy::F64));
            self.assign(
                Place::local(v),
                Rvalue::Binary(
                    BinOp::Mul,
                    Operand::Copy(Place::local(f)),
                    Operand::Const(Const::Float(1e-9 / scale, FloatTy::F64)),
                ),
            );
            self.assign(dest, Rvalue::Cast(Operand::Copy(Place::local(v)), Ty::Float(out)));
        } else {
            self.assign(
                dest,
                Rvalue::Binary(BinOp::Div, x, Operand::Const(Const::Float(scale, FloatTy::F32))),
            );
        }
    }

    /// `log.level("...")`: the format split into text and placeholders,
    /// with a reference to each placeholder's value (SPEC 9.4).
    fn log(&mut self, dest: Place, level: &str, fmt: &Expr) {
        let level = match level {
            "debug" => "debug",
            "info" => "info",
            "warn" => "warn",
            _ => "error",
        };
        let (pieces, args) = self.format(fmt);
        self.builtin_into(dest, Builtin::Log { level, pieces }, args);
    }

    /// `t.write("...")`, `t.push_str(s)`, `t.push(c)`: one formatted write.
    /// With `exhausted = raise` a failure raises `MemoryFault.Exhausted`.
    fn text_write(&mut self, dest: Place, receiver: &Expr, m: &str, args: &[Arg], raise: bool) {
        let Some(a) = args.first() else { return };
        let (pieces, refs) = if m == "write" {
            self.format(&a.value)
        } else {
            // `push_str(s)` and `push(c)` write one placeholder.
            let v = self.operand(&a.value);
            let t = self.ty_of(&a.value);
            let x = self.temp(t.clone());
            self.assign(Place::local(x), Rvalue::Use(v));
            let r = self.temp(Ty::reference(false, t));
            self.assign(
                Place::local(r),
                Rvalue::Ref {
                    mutable: false,
                    place: Place::local(x),
                },
            );
            let piece = LogPiece::Arg {
                path: if m == "push" { "c" } else { "s" }.into(),
                format: LogFormat::Plain,
            };
            (vec![piece], vec![Operand::Copy(Place::local(r))])
        };
        let t = self.receiver(receiver, Recv::RefVar);
        let mut all = vec![t];
        all.extend(refs);
        if raise {
            let ok = self.temp(Ty::Bool);
            self.builtin_into(Place::local(ok), Builtin::TextWrite { pieces }, all);
            self.assert(Operand::Copy(Place::local(ok)), RuntimeFault::Memory);
            self.assign(dest, Rvalue::Use(Operand::Const(Const::Unit)));
        } else {
            self.builtin_into(dest, Builtin::TextTryWrite { pieces }, all);
        }
    }

    /// A format string literal's pieces, and a reference to each
    /// placeholder's value (SPEC 9.4).
    fn format(&mut self, fmt: &Expr) -> (Vec<LogPiece>, Vec<Operand>) {
        let fmt = strip(fmt);
        let source = &self.cx.program.file(self.file).source;
        let raw = source.text[fmt.span.lo as usize..fmt.span.hi as usize].to_string();
        let bytes = raw.as_bytes();
        let mut pieces = Vec::new();
        let mut args = Vec::new();
        let mut text = String::new();
        // Skip the quotes.
        let mut i = 1;
        let end = raw.len().saturating_sub(1);
        while i < end {
            match bytes[i] {
                b'\\' => {
                    let c = bytes.get(i + 1).copied().unwrap_or(b'\\');
                    text.push(match c {
                        b'n' => '\n',
                        b't' => '\t',
                        b'r' => '\r',
                        b'0' => '\0',
                        other => other as char,
                    });
                    i += 2;
                }
                b'{' if bytes.get(i + 1) == Some(&b'{') => {
                    text.push('{');
                    i += 2;
                }
                b'}' if bytes.get(i + 1) == Some(&b'}') => {
                    text.push('}');
                    i += 2;
                }
                b'{' => {
                    let Some(len) = raw[i..].find('}') else { break };
                    let inner = &raw[i + 1..i + len];
                    let (path, debug) = match inner.strip_suffix(":?") {
                        Some(p) => (p, true),
                        None => (inner, false),
                    };
                    if !text.is_empty() {
                        pieces.push(LogPiece::Text(std::mem::take(&mut text)));
                    }
                    let lo = fmt.span.lo as usize + i + 1;
                    let e = path_expr(path, lo);
                    let mut t = self.src(&e);
                    while let SrcTy::Ref { inner, .. } = t {
                        t = *inner;
                    }
                    // A quantity prints with its unit either way.
                    let format = match t {
                        SrcTy::Quantity(k) => LogFormat::Quantity(k),
                        _ if debug => LogFormat::Debug,
                        _ => LogFormat::Plain,
                    };
                    let p = self.place(&e);
                    let ty = Ty::reference(false, self.place_ty(&p));
                    let r = self.temp(ty);
                    self.assign(
                        Place::local(r),
                        Rvalue::Ref {
                            mutable: false,
                            place: p,
                        },
                    );
                    args.push(Operand::Copy(Place::local(r)));
                    pieces.push(LogPiece::Arg {
                        path: path.to_string(),
                        format,
                    });
                    i += len + 1;
                }
                _ => {
                    // Keep UTF-8 sequences whole.
                    let c = raw[i..].chars().next().unwrap_or(' ');
                    text.push(c);
                    i += c.len_utf8();
                }
            }
        }
        if !text.is_empty() {
            pieces.push(LogPiece::Text(text));
        }
        (pieces, args)
    }
}

/// `a.b.c` inside a format string, with the spans the type checker gave it.
fn path_expr(path: &str, lo: usize) -> Expr {
    let mut offset = lo;
    let mut expr: Option<Expr> = None;
    for s in path.split('.') {
        let id = ast::Ident {
            name: s.to_string(),
            span: aether_syntax::Span::new(offset, offset + s.len()),
        };
        expr = Some(match expr {
            None => Expr {
                kind: ExprKind::Name(id.clone()),
                span: id.span,
            },
            Some(base) => Expr {
                span: aether_syntax::Span::new(lo, offset + s.len()),
                kind: ExprKind::Field {
                    base: Box::new(base),
                    name: id,
                },
            },
        });
        offset += s.len() + 1;
    }
    expr.expect("a path has a name")
}
