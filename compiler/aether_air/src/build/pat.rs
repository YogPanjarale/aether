//! Patterns, and the constructs that use them: `let`, `if`, `match`, `for`,
//! `while` and `loop`.
//!
//! A pattern is lowered in two steps: its tests, which jump to a `fail`
//! block on a mismatch, then its bindings. Value bindings move or copy the
//! matched parts; parts of a non-`Copy` value that aren't bound stay in it,
//! and are dropped with it. Matching through a reference binds references
//! (SPEC 9.2).

use std::collections::HashMap;

use aether_resolve::{DefKind, LocalId, Res};
use aether_syntax::ast::{self, Arm, Cond, Expr, ExprKind, Pat, PatKind};
use aether_syntax::token::Number;
use aether_types::Ty as SrcTy;

use super::expr::{strip, value};
use super::{Fb, Loop, ScopeKind, number};
use crate::*;

struct Bind {
    id: LocalId,
    place: Place,
    /// `Some(mutable)` when matching through a reference.
    by_ref: Option<bool>,
}

impl Fb<'_, '_> {
    // ---- patterns -------------------------------------------------------------

    /// Emits the tests of `pat` against `place`, jumping to `fail` when it
    /// doesn't match, and collects its bindings.
    fn test(&mut self, pat: &Pat, place: Place, by_ref: Option<bool>, fail: BlockId, binds: &mut Vec<Bind>) {
        let binds_here = matches!(&pat.kind, PatKind::Wild)
            || matches!(&pat.kind, PatKind::Ident { name, .. }
                if matches!(self.cx.res.get(self.file, name.span), Some(Res::Local(_))));
        // Patterns other than names look through references.
        let (place, by_ref) = if binds_here {
            (place, by_ref)
        } else {
            let mut place = place;
            let mut by_ref = by_ref;
            while let Ty::Ref { mutable, .. } = self.place_ty(&place) {
                by_ref = Some(by_ref.map_or(mutable, |m| m && mutable));
                place = place.deref();
            }
            (place, by_ref)
        };
        let ty = self.place_ty(&place);
        match &pat.kind {
            PatKind::Wild | PatKind::Error => {}
            PatKind::Ident { name, .. } => match self.cx.res.get(self.file, name.span) {
                Some(Res::Local(id)) => binds.push(Bind { id, place, by_ref }),
                // `None`, or a constant.
                Some(Res::Prelude(p)) => {
                    let i = self.cx.variant_index(&ty, p.name).unwrap_or(0);
                    self.test_variant(&place, i, fail);
                }
                Some(Res::Def(d)) if self.cx.res.def(d).kind == DefKind::Const => {
                    // In the matched value's type.
                    let c = self
                        .cx
                        .types
                        .consts
                        .consts
                        .get(&d)
                        .and_then(|(v, _)| value(v, &ty));
                    if let Some(c) = c {
                        self.test_compare(BinOp::Eq, Operand::Copy(place), Operand::Const(c), fail);
                    }
                }
                _ => {}
            },
            PatKind::Literal(e) => {
                if let Some(c) = pat_const(e, &ty) {
                    self.test_compare(BinOp::Eq, Operand::Copy(place), Operand::Const(c), fail);
                }
            }
            PatKind::Range { lo, hi, inclusive } => {
                if let (Some(lo), Some(hi)) = (pat_const(lo, &ty), pat_const(hi, &ty)) {
                    self.test_compare(BinOp::Ge, Operand::Copy(place.clone()), Operand::Const(lo), fail);
                    let op = if *inclusive { BinOp::Le } else { BinOp::Lt };
                    self.test_compare(op, Operand::Copy(place), Operand::Const(hi), fail);
                }
            }
            PatKind::Variant { name, args, .. } => {
                // `Full(p)` and `OutOfMemory(p)` are represented as `p`.
                if matches!(name.name.as_str(), "Full" | "OutOfMemory") {
                    if let Some([p]) = args.as_deref() {
                        self.test(p, place, by_ref, fail, binds);
                    }
                    return;
                }
                let Some(i) = self.cx.variant_index(&ty, &name.name) else {
                    return;
                };
                self.test_variant(&place, i, fail);
                for (k, p) in args.iter().flatten().enumerate() {
                    let sub = place.project(Proj::Variant(i)).field(k as u32);
                    self.test(p, sub, by_ref, fail, binds);
                }
            }
            PatKind::Struct { fields, .. } => {
                for f in fields {
                    let Some(i) = self.cx.field_index(&ty, &f.name.name) else {
                        continue;
                    };
                    let sub = place.field(i);
                    match &f.pat {
                        Some(p) => self.test(p, sub, by_ref, fail, binds),
                        None => {
                            if let Some(Res::Local(id)) = self.cx.res.get(self.file, f.name.span) {
                                binds.push(Bind {
                                    id,
                                    place: sub,
                                    by_ref,
                                });
                            }
                        }
                    }
                }
            }
            PatKind::Tuple(ps) => {
                for (k, p) in ps.iter().enumerate() {
                    self.test(p, place.field(k as u32), by_ref, fail, binds);
                }
            }
            PatKind::Or(alts) => {
                // Each alternative binds on its own path, into the same
                // locals.
                let ok = self.new_block();
                let mut shared: HashMap<String, Local> = HashMap::new();
                for (k, alt) in alts.iter().enumerate() {
                    let last = k + 1 == alts.len();
                    let next = if last { fail } else { self.new_block() };
                    let mut own = Vec::new();
                    self.test(alt, place.clone(), by_ref, next, &mut own);
                    for b in &own {
                        let name = self.cx.res.local(b.id).name.clone();
                        if let Some(&l) = shared.get(&name) {
                            self.vars.insert(b.id, l);
                        }
                    }
                    let made = self.bind(own, true);
                    for (id, l) in made {
                        shared.entry(self.cx.res.local(id).name.clone()).or_insert(l);
                    }
                    self.goto(ok);
                    if !last {
                        self.switch_to(next);
                    }
                }
                self.switch_to(ok);
            }
        }
    }

    fn test_variant(&mut self, place: &Place, i: u32, fail: BlockId) {
        let d = self.temp(Ty::Int(IntTy::U32));
        self.assign(Place::local(d), Rvalue::Variant(place.clone()));
        let ok = self.new_block();
        self.terminate(Terminator::Switch {
            value: Operand::Copy(Place::local(d)),
            cases: vec![(i128::from(i), ok)],
            default: Some(fail),
        });
        self.switch_to(ok);
    }

    fn test_compare(&mut self, op: BinOp, l: Operand, r: Operand, fail: BlockId) {
        let c = self.temp(Ty::Bool);
        self.assign(Place::local(c), Rvalue::Binary(op, l, r));
        let ok = self.new_block();
        self.terminate(Terminator::If {
            cond: Operand::Copy(Place::local(c)),
            then: ok,
            else_: fail,
        });
        self.switch_to(ok);
    }

    /// Makes the bindings. With `consume`, the moved parts leave their
    /// source at once; otherwise the caller does it with [`Self::consume`].
    fn bind(&mut self, binds: Vec<Bind>, consume: bool) -> Vec<(LocalId, Local)> {
        let mut made = Vec::new();
        let mut moved: Vec<(Local, Vec<Proj>)> = Vec::new();
        for b in binds {
            // An or-pattern's later alternatives reuse the first one's
            // locals.
            let l = match self.vars.get(&b.id) {
                Some(l) => *l,
                None => self.binding(b.id),
            };
            let rv = match b.by_ref {
                Some(mutable) => Rvalue::Ref {
                    mutable,
                    place: b.place,
                },
                None => {
                    let ty = self.place_ty(&b.place);
                    if self.cx.is_copy(&ty) {
                        Rvalue::Use(Operand::Copy(b.place))
                    } else {
                        if !b.place.proj.contains(&Proj::Deref) {
                            moved.push((b.place.local, b.place.proj.clone()));
                        }
                        Rvalue::Use(Operand::Move(b.place))
                    }
                }
            };
            self.assign(Place::local(l), rv);
            made.push((b.id, l));
        }
        if consume {
            self.consume(&moved);
        } else {
            self.pending = moved;
        }
        made
    }

    fn consume(&mut self, moved: &[(Local, Vec<Proj>)]) {
        let mut by_local: Vec<(Local, Vec<Vec<Proj>>)> = Vec::new();
        for (l, p) in moved {
            match by_local.iter_mut().find(|(x, _)| x == l) {
                Some((_, ps)) => ps.push(p.clone()),
                None => by_local.push((*l, vec![p.clone()])),
            }
        }
        for (l, ps) in by_local {
            self.moved(l, &ps);
        }
    }

    /// Matches an irrefutable pattern (`let`, `for`) and binds it.
    pub(super) fn bind_irrefutable(&mut self, pat: &Pat, place: Place) {
        let fail = self.new_block();
        let mut binds = Vec::new();
        self.test(pat, place, None, fail, &mut binds);
        self.bind(binds, true);
        let ok = self.cur;
        self.switch_to(fail);
        self.terminate(Terminator::Unreachable);
        self.switch_to(ok);
    }

    // ---- let, if and match -------------------------------------------------

    pub(super) fn let_stmt(&mut self, pat: &Pat, value: &Expr, else_: Option<&ast::Block>) {
        if else_.is_none()
            && let PatKind::Ident { name, .. } = &pat.kind
            && let Some(Res::Local(id)) = self.cx.res.get(self.file, name.span)
        {
            let l = self.binding(id);
            self.expr_into(Place::local(l), value);
            return;
        }
        if else_.is_none() && matches!(pat.kind, PatKind::Wild) {
            // `let _ = e`: the value is dropped at the end of the statement.
            let ty = self.ty_of(value);
            let t = self.temp(ty);
            self.expr_into(Place::local(t), value);
            return;
        }
        let place = self.place(value);
        let Some(else_) = else_ else {
            self.bind_irrefutable(pat, place);
            return;
        };
        let fail = self.new_block();
        let mut binds = Vec::new();
        self.test(pat, place, None, fail, &mut binds);
        let ok = self.cur;
        // The `else` block never finishes normally (SPEC 6.2). It is
        // lowered before the bindings exist, so it doesn't drop them.
        self.switch_to(fail);
        let u = self.unit();
        self.block_into(u, else_);
        self.terminate(Terminator::Unreachable);
        self.switch_to(ok);
        self.bind(binds, true);
    }

    pub(super) fn if_into(&mut self, dest: Place, cond: &Cond, then: &ast::Block, else_: Option<&Expr>) {
        let (yes, no, join) = (self.new_block(), self.new_block(), self.new_block());
        match cond {
            Cond::Expr(c) => {
                let c = self.operand(c);
                self.terminate(Terminator::If {
                    cond: c,
                    then: yes,
                    else_: no,
                });
                self.switch_to(yes);
                self.block_into(dest.clone(), then);
            }
            Cond::Let { pat, value } => {
                let place = self.place(value);
                self.goto(yes);
                self.switch_to(yes);
                self.push_scope(ScopeKind::Block);
                let mut binds = Vec::new();
                self.test(pat, place, None, no, &mut binds);
                self.bind(binds, true);
                self.block_into(dest.clone(), then);
                self.pop_scope();
            }
        }
        self.goto(join);
        self.switch_to(no);
        if let Some(x) = else_ {
            self.push_scope(ScopeKind::Stmt);
            self.expr_into(dest, x);
            self.pop_scope();
        }
        self.goto(join);
        self.switch_to(join);
    }

    pub(super) fn match_into(&mut self, dest: Place, scrutinee: &Expr, arms: &[Arm]) {
        let place = self.place(scrutinee);
        let join = self.new_block();
        for arm in arms {
            let next = self.new_block();
            let depth = self.scopes.len();
            self.push_scope(ScopeKind::Block);
            let mut binds = Vec::new();
            self.test(&arm.pat, place.clone(), None, next, &mut binds);
            match &arm.guard {
                None => {
                    self.bind(binds, true);
                }
                Some(g) => {
                    // Bindings are made for the guard; their sources keep
                    // them until it passes.
                    let made = self.bind(binds, false);
                    let moved = std::mem::take(&mut self.pending);
                    let c = self.operand(g);
                    let (pass, fail) = (self.new_block(), self.new_block());
                    self.terminate(Terminator::If {
                        cond: c,
                        then: pass,
                        else_: fail,
                    });
                    self.switch_to(fail);
                    for (_, l) in &made {
                        self.set_flag(*l, false);
                    }
                    self.exit_to(depth);
                    self.goto(next);
                    self.switch_to(pass);
                    self.consume(&moved);
                }
            }
            self.expr_into(dest.clone(), &arm.body);
            self.pop_scope();
            self.goto(join);
            self.switch_to(next);
        }
        // `match` is exhaustive (SPEC 6.4).
        self.terminate(Terminator::Unreachable);
        self.switch_to(join);
    }

    // ---- loops ------------------------------------------------------------------

    /// Runs `body` as a loop body: `continue` goes to `next`, `break` to
    /// `exit`.
    fn loop_body(&mut self, next: BlockId, exit: BlockId, value: Option<Place>, f: impl FnOnce(&mut Self)) {
        let depth = self.scopes.len();
        self.loops.push(Loop {
            next,
            exit,
            depth,
            value,
        });
        self.push_scope(ScopeKind::Block);
        let u = self.unit();
        self.builtin_into(u, Builtin::Tick, Vec::new());
        f(self);
        self.pop_scope();
        self.loops.pop();
    }

    pub(super) fn loop_into(&mut self, dest: Place, body: &ast::Block) {
        let (head, exit) = (self.new_block(), self.new_block());
        self.goto(head);
        self.switch_to(head);
        self.loop_body(head, exit, Some(dest), |fb| {
            let u = fb.unit();
            fb.block_into(u, body);
        });
        self.goto(head);
        self.switch_to(exit);
    }

    pub(super) fn while_into(&mut self, dest: Place, cond: &Cond, bound: Option<&Expr>, body: &ast::Block) {
        let (head, check, step, done, exit) = (
            self.new_block(),
            self.new_block(),
            self.new_block(),
            self.new_block(),
            self.new_block(),
        );
        // `while … bound N` counts its iterations (SPEC 6.3).
        let bound = bound.map(|b| {
            let n = self
                .cx
                .types
                .consts
                .exprs
                .get(&(self.file, b.span.lo, b.span.hi))
                .copied()
                .unwrap_or(0);
            let count = self.temp(Ty::Int(IntTy::Size));
            self.assign(
                Place::local(count),
                Rvalue::Use(Operand::Const(Const::Int(0, IntTy::Size))),
            );
            (count, n)
        });
        self.goto(head);
        self.switch_to(head);
        match bound {
            Some((count, n)) => {
                let c = self.temp(Ty::Bool);
                self.assign(
                    Place::local(c),
                    Rvalue::Binary(
                        BinOp::Lt,
                        Operand::Copy(Place::local(count)),
                        Operand::Const(Const::Int(n, IntTy::Size)),
                    ),
                );
                let hit = self.new_block();
                self.terminate(Terminator::If {
                    cond: Operand::Copy(Place::local(c)),
                    then: check,
                    else_: hit,
                });
                self.switch_to(hit);
                self.assign(dest.clone(), Rvalue::Use(Operand::Const(Const::Bool(false))));
                self.goto(exit);
            }
            None => self.goto(check),
        }
        self.switch_to(check);
        self.loop_body(step, exit, None, |fb| {
            match cond {
                Cond::Expr(c) => {
                    let c = fb.operand(c);
                    let go = fb.new_block();
                    fb.terminate(Terminator::If {
                        cond: c,
                        then: go,
                        else_: done,
                    });
                    fb.switch_to(go);
                }
                Cond::Let { pat, value } => {
                    let place = fb.place(value);
                    let mut binds = Vec::new();
                    fb.test(pat, place, None, done, &mut binds);
                    fb.bind(binds, true);
                }
            }
            let u = fb.unit();
            fb.block_into(u, body);
        });
        self.goto(step);
        self.switch_to(step);
        if let Some((count, _)) = bound {
            // The count is below the bound, so this can't overflow.
            self.assign(
                Place::local(count),
                Rvalue::Binary(
                    BinOp::Add,
                    Operand::Copy(Place::local(count)),
                    Operand::Const(Const::Int(1, IntTy::Size)),
                ),
            );
        }
        self.goto(head);
        self.switch_to(done);
        if bound.is_some() {
            self.assign(dest, Rvalue::Use(Operand::Const(Const::Bool(true))));
        }
        self.goto(exit);
        self.switch_to(exit);
    }

    /// `for p in e` over a range, an array, `&array`, `&Vec`, `&Ring`, a
    /// slice, or `ch.rx.drain()` (SPEC 6.3).
    pub(super) fn for_loop(&mut self, pat: &Pat, iter: &Expr, body: &ast::Block) {
        let iter = strip(iter);
        if let ExprKind::Range { lo, hi, inclusive } = &iter.kind {
            let (Some(lo), Some(hi)) = (lo, hi) else { return };
            self.range_loop(pat, lo, hi, *inclusive, body);
            return;
        }
        if let ExprKind::MethodCall { receiver, name, .. } = &iter.kind
            && name.name == "drain"
            && let Some(ch) = self.channel(receiver)
        {
            self.drain_loop(pat, ch, iter, body);
            return;
        }
        // An iterator chain (SPEC F.10).
        if let aether_types::Ty::Iter(_) = self.src(iter) {
            self.chain_for(pat, iter, body);
            return;
        }
        // Collections: elements by index.
        let src = self.src(iter);
        let (by_ref, coll) = match (&src, &iter.kind) {
            (SrcTy::Ref { mutable, .. }, ExprKind::Borrow { expr, .. }) => match self.try_place(expr) {
                Some(p) => (Some(*mutable), self.deref_all(p)),
                None => {
                    // `&xs[a..b]`: the slice, borrowed once.
                    let t = self.ty_of(iter);
                    let r = self.temp(t);
                    self.expr_into(Place::local(r), iter);
                    (Some(*mutable), Place::local(r).deref())
                }
            },
            (SrcTy::Ref { mutable, .. }, _) => {
                let p = self.place(iter);
                (Some(*mutable), self.deref_all(p))
            }
            _ => {
                let p = self.place(iter);
                (None, self.deref_all(p))
            }
        };
        self.index_loop(coll, by_ref, |fb, elem, _, _| {
            fb.bind_irrefutable(pat, elem);
            let u = fb.unit();
            fb.block_into(u, body);
        });
    }

    /// A loop over the elements of the collection at `coll`, by index:
    /// `f` gets each element (a borrow of it when `by_ref` says so), the
    /// block that steps to the next, and the loop's exit.
    pub(super) fn index_loop(
        &mut self,
        coll: Place,
        by_ref: Option<bool>,
        f: impl FnOnce(&mut Self, Place, BlockId, BlockId),
    ) {
        let size = Ty::Int(IntTy::Size);
        let n = self.temp(size.clone());
        let ty = self.place_ty(&coll);
        let at = match &ty {
            Ty::Vec(..) => Some((Builtin::VecLen, Builtin::VecAt)),
            Ty::Ring(..) => Some((Builtin::RingLen, Builtin::RingAt)),
            Ty::List(..) => Some((Builtin::ListLen, Builtin::ListAt)),
            Ty::Map(..) => Some((Builtin::MapLen, Builtin::MapAt)),
            _ => None,
        };
        let coll_ref = |fb: &mut Self| {
            let r = fb.temp(Ty::reference(false, ty.clone()));
            fb.assign(
                Place::local(r),
                Rvalue::Ref {
                    mutable: false,
                    place: coll.clone(),
                },
            );
            Operand::Copy(Place::local(r))
        };
        match &at {
            Some((len, _)) => {
                let r = coll_ref(self);
                self.builtin_into(Place::local(n), len.clone(), vec![r]);
            }
            None => self.assign(Place::local(n), Rvalue::Len(coll.clone())),
        }
        let i = self.temp(size.clone());
        self.assign(
            Place::local(i),
            Rvalue::Use(Operand::Const(Const::Int(0, IntTy::Size))),
        );
        let (head, step, exit) = (self.new_block(), self.new_block(), self.new_block());
        self.goto(head);
        self.switch_to(head);
        let c = self.temp(Ty::Bool);
        self.assign(
            Place::local(c),
            Rvalue::Binary(
                BinOp::Lt,
                Operand::Copy(Place::local(i)),
                Operand::Copy(Place::local(n)),
            ),
        );
        let go = self.new_block();
        self.terminate(Terminator::If {
            cond: Operand::Copy(Place::local(c)),
            then: go,
            else_: exit,
        });
        self.switch_to(go);
        self.loop_body(step, exit, None, |fb| {
            let elem = match &at {
                Some((_, at)) => {
                    let elem_ty = match &ty {
                        Ty::Vec(x, _) | Ty::Ring(x, _) | Ty::List(x, _) => (**x).clone(),
                        Ty::Map(k, v, _) => Ty::Tuple(vec![(**k).clone(), (**v).clone()]),
                        _ => Ty::unit(),
                    };
                    let e = fb.temp(Ty::reference(false, elem_ty));
                    let r = coll_ref(fb);
                    fb.builtin_into(
                        Place::local(e),
                        at.clone(),
                        vec![r, Operand::Copy(Place::local(i))],
                    );
                    match by_ref {
                        Some(_) => Place::local(e),
                        None => Place::local(e).deref(),
                    }
                }
                None => {
                    let item = coll.project(Proj::Index(i));
                    match by_ref {
                        Some(mutable) => {
                            let t = fb.temp(Ty::reference(mutable, fb.place_ty(&item)));
                            fb.assign(Place::local(t), Rvalue::Ref { mutable, place: item });
                            Place::local(t)
                        }
                        None => item,
                    }
                }
            };
            f(fb, elem, step, exit);
        });
        self.goto(step);
        self.switch_to(step);
        // `i < n`, so this can't overflow.
        self.assign(
            Place::local(i),
            Rvalue::Binary(
                BinOp::Add,
                Operand::Copy(Place::local(i)),
                Operand::Const(Const::Int(1, IntTy::Size)),
            ),
        );
        self.goto(head);
        self.switch_to(exit);
    }

    fn range_loop(&mut self, pat: &Pat, lo: &Expr, hi: &Expr, inclusive: bool, body: &ast::Block) {
        let ty = self.ty_of(lo);
        let lo = self.operand(lo);
        let hi = self.operand(hi);
        self.range_loop_with(ty, lo, hi, inclusive, |fb, i, _, _| {
            fb.bind_irrefutable(pat, i);
            let u = fb.unit();
            fb.block_into(u, body);
        });
    }

    /// A loop over `lo..hi` (or `lo..=hi`): `f` gets each value, the block
    /// that steps to the next, and the loop's exit.
    pub(super) fn range_loop_with(
        &mut self,
        ty: Ty,
        lo: Operand,
        hi_v: Operand,
        inclusive: bool,
        f: impl FnOnce(&mut Self, Place, BlockId, BlockId),
    ) {
        let Ty::Int(it) = ty else { return };
        let hi = self.temp(ty.clone());
        self.assign(Place::local(hi), Rvalue::Use(hi_v));
        let i = self.temp(ty.clone());
        self.assign(Place::local(i), Rvalue::Use(lo));
        let (head, step, exit) = (self.new_block(), self.new_block(), self.new_block());
        self.goto(head);
        self.switch_to(head);
        let c = self.temp(Ty::Bool);
        let op = if inclusive { BinOp::Le } else { BinOp::Lt };
        self.assign(
            Place::local(c),
            Rvalue::Binary(
                op,
                Operand::Copy(Place::local(i)),
                Operand::Copy(Place::local(hi)),
            ),
        );
        let go = self.new_block();
        self.terminate(Terminator::If {
            cond: Operand::Copy(Place::local(c)),
            then: go,
            else_: exit,
        });
        self.switch_to(go);
        self.loop_body(step, exit, None, |fb| f(fb, Place::local(i), step, exit));
        self.goto(step);
        self.switch_to(step);
        if inclusive {
            // Stop at `hi` before stepping past it, which could overflow.
            let last = self.temp(Ty::Bool);
            self.assign(
                Place::local(last),
                Rvalue::Binary(
                    BinOp::Eq,
                    Operand::Copy(Place::local(i)),
                    Operand::Copy(Place::local(hi)),
                ),
            );
            let inc = self.new_block();
            self.terminate(Terminator::If {
                cond: Operand::Copy(Place::local(last)),
                then: exit,
                else_: inc,
            });
            self.switch_to(inc);
        }
        // `i < hi` here, so this can't overflow.
        self.assign(
            Place::local(i),
            Rvalue::Binary(
                BinOp::Add,
                Operand::Copy(Place::local(i)),
                Operand::Const(Const::Int(1, it)),
            ),
        );
        self.goto(head);
        self.switch_to(exit);
    }

    /// `for x in ch.rx.drain()`: `try_recv` until the channel is empty.
    fn drain_loop(&mut self, pat: &Pat, ch: ChannelId, iter: &Expr, body: &ast::Block) {
        let elem = match self.src(iter) {
            SrcTy::Drain(x) => self.cx.ty(&x),
            _ => self
                .cx
                .module
                .systems
                .get(ch.system as usize)
                .map_or(Ty::unit(), |s| s.channels[ch.index as usize].elem.clone()),
        };
        let (head, exit) = (self.new_block(), self.new_block());
        self.goto(head);
        self.switch_to(head);
        let t = self.temp(Ty::Option(Box::new(elem)));
        self.builtin_into(Place::local(t), Builtin::TryRecv(ch), Vec::new());
        let d = self.temp(Ty::Int(IntTy::U32));
        self.assign(Place::local(d), Rvalue::Variant(Place::local(t)));
        let go = self.new_block();
        self.terminate(Terminator::Switch {
            value: Operand::Copy(Place::local(d)),
            cases: vec![(0, exit), (1, go)],
            default: None,
        });
        self.switch_to(go);
        self.loop_body(head, exit, None, |fb| {
            fb.bind_irrefutable(pat, Place::local(t).project(Proj::Variant(1)).field(0));
            let u = fb.unit();
            fb.block_into(u, body);
        });
        self.goto(head);
        self.switch_to(exit);
    }
}

/// A literal pattern's value, in the matched type.
fn pat_const(e: &Expr, ty: &Ty) -> Option<Const> {
    let (neg, e) = match &strip(e).kind {
        ExprKind::Unary {
            op: ast::UnOp::Neg,
            expr,
        } => (true, strip(expr)),
        _ => (false, strip(e)),
    };
    let sign = if neg { -1 } else { 1 };
    Some(match (&e.kind, ty) {
        (ExprKind::Number(Number::Int(v)), Ty::Int(t)) => Const::Int(sign * i128::from(*v), *t),
        (ExprKind::Number(n), Ty::Float(f)) => Const::Float(if neg { -number(n) } else { number(n) }, *f),
        (ExprKind::Bool(b), _) => Const::Bool(*b),
        (ExprKind::Char(c), _) => Const::Char(*c),
        (ExprKind::Str(s), _) => Const::Str(s.clone()),
        _ => return None,
    })
}
