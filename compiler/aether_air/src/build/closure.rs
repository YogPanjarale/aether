//! Closures and function values (SPEC F.9).
//!
//! A closure's body becomes a function of its own,
//! `f.closure1(env: &Env, params...)`. `Env` is a tuple of borrows of the
//! variables it uses from around it, made where the closure is written,
//! as for a `par` body (`par.rs`); the front end has checked that the
//! closure doesn't outlive them. The closure's value is the function's
//! address and the environment's ([`Rvalue::Closure`]).
//!
//! A function named as a value gets a function of the same shape, which
//! takes an environment it ignores and calls it: `f.fn`.

use std::collections::HashMap;

use aether_resolve::{DefId, Res};
use aether_syntax::ast::{self, Expr};
use aether_types::Capture;

use super::par::{Captured, ParEnv};
use super::{Cx, Fb, ScopeKind};
use crate::*;

/// What a closure is for.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Role {
    Plain,
    /// The closure of `thread.scope` (SPEC F.11).
    Scope,
    /// A closure given to `s.spawn`, inside the scope whose closure has
    /// this span: it copies what's declared there.
    Spawn(aether_syntax::Span),
}

impl Fb<'_, '_> {
    /// `|a, b| body`, written to `dest`.
    pub(super) fn closure_into(&mut self, dest: Place, e: &Expr, c: &ast::Closure) {
        self.closure_as(dest, e, c, Role::Plain);
    }

    /// A closure for `role`, written to `dest`; its body's function.
    pub(super) fn closure_as(&mut self, dest: Place, e: &Expr, c: &ast::Closure, role: Role) -> Option<FnId> {
        let Ty::Fn { ret, .. } = self.ty_of(e) else {
            return None;
        };
        let captures = aether_types::closure_captures(self.cx.res, self.file, e.span, &c.body);
        // The environment: a borrow of each captured place, or for a
        // spawned thread, a copy of what's declared in its scope.
        let mut slots = HashMap::new();
        let mut copies = std::collections::HashSet::new();
        let mut ops = Vec::new();
        let mut tys = Vec::new();
        for cap in captures {
            let copied = match (cap, role) {
                (Capture::Local(l), Role::Spawn(scope)) => {
                    let at = self.cx.res.local(l).span;
                    scope.lo <= at.lo && at.hi <= scope.hi
                }
                _ => false,
            };
            let cap = match cap {
                Capture::Local(l) => Captured::Local(l),
                Capture::SelfValue => Captured::SelfValue,
            };
            let Some(p) = self.capture_place(cap) else {
                continue;
            };
            slots.insert(cap, ops.len() as u32);
            if copied {
                copies.insert(cap);
                tys.push(self.place_ty(&p));
                ops.push(Operand::Copy(p));
                continue;
            }
            let t = Ty::reference(true, self.place_ty(&p));
            let r = self.temp(t.clone());
            self.assign(
                Place::local(r),
                Rvalue::Ref {
                    mutable: true,
                    place: p,
                },
            );
            ops.push(Operand::Copy(Place::local(r)));
            tys.push(t);
        }
        let env_ty = Ty::Tuple(tys);
        let env = if ops.is_empty() {
            None
        } else {
            let env = self.temp(env_ty.clone());
            self.assign(Place::local(env), Rvalue::Aggregate(Aggregate::Tuple, ops));
            let env_ref = self.temp(Ty::reference(false, env_ty.clone()));
            self.assign(
                Place::local(env_ref),
                Rvalue::Ref {
                    mutable: false,
                    place: Place::local(env),
                },
            );
            Some(Operand::Copy(Place::local(env_ref)))
        };
        // The body.
        self.closures += 1;
        let name = format!("{}.closure{}", self.name, self.closures);
        let id = self.cx.reserve(name.clone());
        let file = self.file;
        let (decl, loc) = (self.decl, self.loc);
        let mut fb = Fb::new(self.cx, file, name, FnKind::Fn, (*ret).clone());
        fb.decl = decl;
        fb.decl.scope = 0;
        fb.loc = Loc { scope: 0, ..loc };
        fb.self_local = None;
        fb.thread_scope = match role {
            Role::Scope => Some(e.span),
            _ => self.thread_scope,
        };
        let env_param = fb.new_local(
            Ty::reference(false, env_ty),
            LocalKind::Named {
                name: "env".into(),
                source: "env".into(),
                mutable: false,
            },
        );
        fb.params = 1;
        for p in &c.params {
            let Some(Res::Local(lid)) = fb.cx.res.get(file, p.name.span) else {
                continue;
            };
            let t = fb
                .cx
                .types
                .locals
                .get(&lid)
                .cloned()
                .unwrap_or(aether_types::Ty::Error);
            let l = fb.param(&p.name.name, &t);
            fb.vars.insert(lid, l);
        }
        fb.track_params();
        fb.par = Some(ParEnv::new(env_param, slots).with_copies(copies));
        fb.push_scope(ScopeKind::Block);
        if ret.is_unit() && !fb.ty_of(&c.body).is_unit() {
            let t = fb.ty_of(&c.body);
            let tmp = if t == Ty::Never {
                fb.unit()
            } else {
                Place::local(fb.temp(t))
            };
            fb.expr_into(tmp, &c.body);
        } else {
            fb.expr_into(Place::local(Local(0)), &c.body);
        }
        fb.pop_scope();
        let f = fb.finish();
        self.cx.module.functions[id.0 as usize] = f;
        self.assign(dest, Rvalue::Closure { func: id, env });
        Some(id)
    }

    /// A function named as a value: `apply(double, 3)`.
    pub(super) fn fn_value_into(&mut self, dest: Place, d: DefId) {
        let id = self.cx.fn_value(d);
        self.assign(dest, Rvalue::Closure { func: id, env: None });
    }
}

impl Cx<'_> {
    /// `f.fn(env, params...)`, which calls `f(params...)`: the function `f`
    /// as a value. Made once for each function.
    pub(super) fn fn_value(&mut self, d: DefId) -> FnId {
        if let Some(&id) = self.fn_values.get(&d) {
            return id;
        }
        let target = self.fns[&d];
        let Some(aether_types::ItemSig::Fn(sig)) = self.types.items.get(&d) else {
            return target;
        };
        let sig = sig.clone();
        let name = format!("{}.fn", self.qualified(d));
        let ret = self.ty(&sig.ret);
        let params: Vec<LocalDecl> = sig
            .params
            .iter()
            .map(|(n, t)| LocalDecl {
                ty: self.ty(t),
                kind: LocalKind::Named {
                    name: n.clone(),
                    source: t.display(self.res),
                    mutable: false,
                },
                loc: Loc::default(),
            })
            .collect();
        let loc = Loc::default();
        let id = self.reserve(name.clone());
        self.fn_values.insert(d, id);
        let mut locals = vec![
            LocalDecl {
                ty: ret,
                kind: LocalKind::Return,
                loc,
            },
            LocalDecl {
                ty: Ty::reference(false, Ty::unit()),
                kind: LocalKind::Named {
                    name: "env".into(),
                    source: "env".into(),
                    mutable: false,
                },
                loc,
            },
        ];
        locals.extend(params.iter().cloned());
        let args = (0..params.len())
            .map(|i| Operand::Move(Place::local(Local(i as u32 + 2))))
            .collect();
        let f = Function {
            name,
            kind: FnKind::Fn,
            params: params.len() as u32 + 1,
            locals,
            blocks: vec![
                Block {
                    stmts: Vec::new(),
                    locs: Vec::new(),
                    term: Terminator::Call {
                        callee: Callee::Fn(target),
                        args,
                        dest: Place::local(Local(0)),
                        next: Some(BlockId(1)),
                        unwind: Unwind::Continue,
                    },
                    term_loc: loc,
                    cleanup: false,
                },
                Block {
                    stmts: Vec::new(),
                    locs: Vec::new(),
                    term: Terminator::Return,
                    term_loc: loc,
                    cleanup: false,
                },
            ],
            frame: None,
            loc,
            scopes: Vec::new(),
        };
        self.module.functions[id.0 as usize] = f;
        id
    }
}
