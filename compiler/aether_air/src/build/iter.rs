//! Iterator chains (SPEC F.10).
//!
//! `xs.iter().filter(p).map(f).sum()` becomes one loop over `xs`: for
//! each element it calls `p`, then `f` on those `p` keeps, and adds up
//! what `f` gives. Nothing is stored between the stages. The closures are
//! made once, before the loop, and called through their values.
//!
//! Each stage hands the element on to the next, and says where to go when
//! it's done with it: to the next element, or, for `take` and
//! `enumerate`, to a block that counts it first.

use aether_syntax::ast::{self, Arg, Expr, ExprKind, Ident, Pat};
use aether_types::Ty as SrcTy;

use super::expr::strip;
use super::{Fb, Loop, ScopeKind};
use crate::*;

/// Where a chain's elements come from.
enum Source<'e> {
    Range {
        lo: &'e Expr,
        hi: &'e Expr,
        inclusive: bool,
    },
    /// `xs.iter()`: the collection, and whether it yields borrows.
    Coll(&'e Expr, bool),
}

/// An adapter, with what it needs worked out before the loop.
enum Stage {
    Map(Place),
    Filter(Place),
    TakeWhile(Place),
    Take { n: Place, taken: Place },
    Skip { n: Place, skipped: Place },
    Enumerate(Place),
}

/// What a consumer does with each element that reaches it.
enum End<'a> {
    Count(Place),
    Sum(Place, SrcTy),
    Best { best: Place, max: bool, elem: SrcTy },
    Any { p: Place, res: Place, all: bool },
    Find { p: Place, res: Place },
    Position { p: Place, res: Place, i: Place },
    Fold { f: Place, acc: Place },
    ForEach(Place),
    Collect { vec: Place, res: Place, failed: Place },
    For(&'a Pat, &'a ast::Block),
}

impl Fb<'_, '_> {
    /// `for pat in chain { body }`.
    pub(super) fn chain_for(&mut self, pat: &Pat, iter: &Expr, body: &ast::Block) {
        self.chain(iter, |_| End::For(pat, body));
    }

    /// `chain.consumer(args)`, written to `dest`.
    pub(super) fn consume_into(&mut self, dest: Place, chain: &Expr, name: &Ident, args: &[Arg]) {
        let SrcTy::Iter(elem) = self.src(chain) else {
            return;
        };
        let elem = *elem;
        let ety = self.cx.ty(&elem);
        let size = Ty::Int(IntTy::Size);
        let m = name.name.clone();
        let mut out: Option<Place> = None;
        let mut collect = None;
        // The consumer's arguments come after the chain's, so the closures
        // are made in the order they're written.
        self.chain(chain, |fb| {
            let arg = |fb: &mut Self, i: usize| -> Place {
                let Some(a) = args.get(i) else {
                    return fb.unit();
                };
                let t = fb.ty_of(&a.value);
                let l = fb.temp(t);
                fb.expr_into(Place::local(l), &a.value);
                Place::local(l)
            };
            let temp = |fb: &mut Self, t: Ty, v: Rvalue| -> Place {
                let l = Place::local(fb.temp(t));
                fb.assign(l.clone(), v);
                l
            };
            let zero = |t: &Ty| match t {
                Ty::Float(f) => Const::Float(0.0, *f),
                Ty::Int(i) => Const::Int(0, *i),
                _ => Const::Int(0, IntTy::Size),
            };
            let opt_ty = Ty::Option(Box::new(ety.clone()));
            let none = |fb: &mut Self, t: &Ty| fb.variant(t, "None", Vec::new());
            match m.as_str() {
                "count" => {
                    let n = temp(fb, size.clone(), Rvalue::Use(Operand::Const(zero(&size))));
                    out = Some(n.clone());
                    End::Count(n)
                }
                "sum" => {
                    let s = temp(fb, ety.clone(), Rvalue::Use(Operand::Const(zero(&ety))));
                    out = Some(s.clone());
                    End::Sum(s, elem.clone())
                }
                "min" | "max" => {
                    let v = none(fb, &opt_ty);
                    let best = temp(fb, opt_ty.clone(), v);
                    out = Some(best.clone());
                    End::Best {
                        best,
                        max: m == "max",
                        elem: elem.clone(),
                    }
                }
                "any" | "all" => {
                    let p = arg(fb, 0);
                    let all = m == "all";
                    let res = temp(fb, Ty::Bool, Rvalue::Use(Operand::Const(Const::Bool(all))));
                    out = Some(res.clone());
                    End::Any { p, res, all }
                }
                "find" => {
                    let p = arg(fb, 0);
                    let v = none(fb, &opt_ty);
                    let res = temp(fb, opt_ty.clone(), v);
                    out = Some(res.clone());
                    End::Find { p, res }
                }
                "position" => {
                    let p = arg(fb, 0);
                    let t = Ty::Option(Box::new(size.clone()));
                    let v = none(fb, &t);
                    let res = temp(fb, t, v);
                    let i = temp(fb, size.clone(), Rvalue::Use(Operand::Const(zero(&size))));
                    out = Some(res.clone());
                    End::Position { p, res, i }
                }
                "fold" => {
                    let acc = arg(fb, 0);
                    let f = arg(fb, 1);
                    out = Some(acc.clone());
                    End::Fold { f, acc }
                }
                "for_each" => End::ForEach(arg(fb, 0)),
                "collect_bounded" => {
                    let res_ty = fb.place_ty(&dest);
                    let vec_ty = match &res_ty {
                        Ty::Result(ok, _) => (**ok).clone(),
                        _ => Ty::unit(),
                    };
                    let vec = Place::local(fb.temp(vec_ty));
                    fb.builtin_into(vec.clone(), Builtin::VecNew, Vec::new());
                    let res = Place::local(fb.temp(res_ty));
                    let failed = temp(fb, Ty::Bool, Rvalue::Use(Operand::Const(Const::Bool(false))));
                    collect = Some((vec.clone(), res.clone(), failed.clone()));
                    End::Collect { vec, res, failed }
                }
                _ => End::Count(fb.unit()),
            }
        });
        if let Some((vec, res, failed)) = collect {
            // `Ok(vec)` unless an element didn't fit.
            let (ok, done) = (self.new_block(), self.new_block());
            self.terminate(Terminator::If {
                cond: Operand::Copy(failed),
                then: done,
                else_: ok,
            });
            self.switch_to(ok);
            let t = self.place_ty(&res);
            let v = self.variant(&t, "Ok", vec![Operand::Move(vec)]);
            self.assign(res.clone(), v);
            self.goto(done);
            self.switch_to(done);
            out = Some(res);
        }
        if let Some(o) = out {
            let t = self.place_ty(&o);
            let op = if self.cx.is_copy(&t) {
                Operand::Copy(o)
            } else {
                Operand::Move(o)
            };
            self.assign(dest, Rvalue::Use(op));
        }
    }

    /// The loop for the chain `iter`; `end` works out the consumer's
    /// arguments and says what it does with each element.
    fn chain<'a>(&mut self, iter: &Expr, end: impl FnOnce(&mut Self) -> End<'a>) {
        // The adapters, from the source out.
        let mut calls = Vec::new();
        let mut e = strip(iter);
        let source = loop {
            match &e.kind {
                ExprKind::Range {
                    lo: Some(lo),
                    hi: Some(hi),
                    inclusive,
                } => {
                    break Source::Range {
                        lo,
                        hi,
                        inclusive: *inclusive,
                    };
                }
                ExprKind::MethodCall { receiver, name, args } => {
                    if let SrcTy::Iter(_) = self.src(receiver) {
                        calls.push((name.name.as_str(), args));
                        e = strip(receiver);
                        continue;
                    }
                    // `xs.iter()`: borrows, unless it gives copies.
                    let yields = match self.src(e) {
                        SrcTy::Iter(x) => *x,
                        _ => return,
                    };
                    let mut c = self.src(receiver);
                    while let SrcTy::Ref { inner, .. } = c {
                        c = *inner;
                    }
                    let held = match c {
                        SrcTy::Array(x, _)
                        | SrcTy::Slice(x)
                        | SrcTy::Vec(x, _)
                        | SrcTy::Ring(x, _)
                        | SrcTy::List(x, _) => *x,
                        SrcTy::Map(k, v, _) => SrcTy::Tuple(vec![*k, *v]),
                        _ => return,
                    };
                    break Source::Coll(receiver, yields != held);
                }
                _ => return,
            }
        };
        calls.reverse();

        // The source first, then each adapter's arguments, in order.
        enum Src {
            Range(Ty, Operand, Operand, bool),
            Coll(Place, bool),
        }
        let src = match source {
            Source::Range { lo, hi, inclusive } => {
                let ty = self.ty_of(lo);
                let lo = self.operand(lo);
                let hi = self.operand(hi);
                Src::Range(ty, lo, hi, inclusive)
            }
            Source::Coll(recv, by_ref) => {
                let p = match self.try_place(recv) {
                    Some(p) => p,
                    None => {
                        let t = self.ty_of(recv);
                        let r = self.temp(t);
                        self.expr_into(Place::local(r), recv);
                        Place::local(r)
                    }
                };
                Src::Coll(self.deref_all(p), by_ref)
            }
        };
        let size = Ty::Int(IntTy::Size);
        let zero = || Rvalue::Use(Operand::Const(Const::Int(0, IntTy::Size)));
        let mut stages = Vec::new();
        for (name, args) in calls {
            let arg = |fb: &mut Self| -> Place {
                let Some(a) = args.first() else {
                    return fb.unit();
                };
                let t = fb.ty_of(&a.value);
                let l = fb.temp(t);
                fb.expr_into(Place::local(l), &a.value);
                Place::local(l)
            };
            let counter = |fb: &mut Self| {
                let l = Place::local(fb.temp(size.clone()));
                fb.assign(l.clone(), zero());
                l
            };
            stages.push(match name {
                "map" => Stage::Map(arg(self)),
                "filter" => Stage::Filter(arg(self)),
                "take_while" => Stage::TakeWhile(arg(self)),
                "take" => Stage::Take {
                    n: arg(self),
                    taken: counter(self),
                },
                "skip" => Stage::Skip {
                    n: arg(self),
                    skipped: counter(self),
                },
                "enumerate" => Stage::Enumerate(counter(self)),
                _ => return,
            });
        }
        let end = end(self);

        // `take(0)` takes nothing, not even a look at the first element.
        let done = self.new_block();
        for s in &stages {
            if let Stage::Take { n, .. } = s {
                let c = self.temp(Ty::Bool);
                self.assign(
                    Place::local(c),
                    Rvalue::Binary(
                        BinOp::Eq,
                        Operand::Copy(n.clone()),
                        Operand::Const(Const::Int(0, IntTy::Size)),
                    ),
                );
                let go = self.new_block();
                self.terminate(Terminator::If {
                    cond: Operand::Copy(Place::local(c)),
                    then: done,
                    else_: go,
                });
                self.switch_to(go);
            }
        }
        let each = |fb: &mut Self, elem: Place, _step: BlockId, exit: BlockId| {
            // The scopes outside the loop: what leaving it drops.
            let depth = fb.scopes.len() - 1;
            let next = fb.new_block();
            fb.stages(&stages, 0, elem, next, exit, depth, &end);
            fb.switch_to(next);
        };
        match src {
            Src::Range(ty, lo, hi, inclusive) => self.range_loop_with(ty, lo, hi, inclusive, each),
            Src::Coll(coll, by_ref) => self.index_loop(coll, by_ref.then_some(false), each),
        }
        self.goto(done);
        self.switch_to(done);
    }

    /// Stage `i` and those after it, for `elem`; `next` is where the
    /// element is done with, `exit` the loop's end.
    #[allow(clippy::too_many_arguments)]
    fn stages(
        &mut self,
        stages: &[Stage],
        i: usize,
        elem: Place,
        next: BlockId,
        exit: BlockId,
        depth: usize,
        end: &End,
    ) {
        let Some(stage) = stages.get(i) else {
            return self.end(end, elem, next, exit, depth);
        };
        let size = || Ty::Int(IntTy::Size);
        let one = || Operand::Const(Const::Int(1, IntTy::Size));
        match stage {
            Stage::Map(f) => {
                let ret = match self.place_ty(f) {
                    Ty::Fn { ret, .. } => *ret,
                    _ => Ty::unit(),
                };
                let out = Place::local(self.temp(ret));
                let a = self.pass(f, 0, &elem);
                self.call(Callee::Value(Operand::Copy(f.clone())), vec![a], out.clone());
                self.stages(stages, i + 1, out, next, exit, depth, end);
            }
            Stage::Filter(p) | Stage::TakeWhile(p) => {
                let c = self.predicate(p, &elem);
                let go = self.new_block();
                let stop = matches!(stage, Stage::TakeWhile(_)).then(|| self.new_block());
                self.terminate(Terminator::If {
                    cond: c,
                    then: go,
                    else_: stop.unwrap_or(next),
                });
                if let Some(stop) = stop {
                    self.switch_to(stop);
                    self.exit_to(depth);
                    self.goto(exit);
                }
                self.switch_to(go);
                self.stages(stages, i + 1, elem, next, exit, depth, end);
            }
            Stage::Skip { n, skipped } => {
                let c = self.temp(Ty::Bool);
                self.assign(
                    Place::local(c),
                    Rvalue::Binary(
                        BinOp::Lt,
                        Operand::Copy(skipped.clone()),
                        Operand::Copy(n.clone()),
                    ),
                );
                let (skip, go) = (self.new_block(), self.new_block());
                self.terminate(Terminator::If {
                    cond: Operand::Copy(Place::local(c)),
                    then: skip,
                    else_: go,
                });
                self.switch_to(skip);
                // `skipped < n`, so this can't overflow.
                self.assign(
                    skipped.clone(),
                    Rvalue::Binary(BinOp::Add, Operand::Copy(skipped.clone()), one()),
                );
                self.goto(next);
                self.switch_to(go);
                self.stages(stages, i + 1, elem, next, exit, depth, end);
            }
            Stage::Take { n, taken } => {
                // Counted on the way in; once `n` are through, the loop
                // ends without looking at another.
                self.assign(
                    taken.clone(),
                    Rvalue::Binary(BinOp::Add, Operand::Copy(taken.clone()), one()),
                );
                let after = self.new_block();
                self.stages(stages, i + 1, elem, after, exit, depth, end);
                self.switch_to(after);
                let c = self.temp(Ty::Bool);
                self.assign(
                    Place::local(c),
                    Rvalue::Binary(BinOp::Ge, Operand::Copy(taken.clone()), Operand::Copy(n.clone())),
                );
                let stop = self.new_block();
                self.terminate(Terminator::If {
                    cond: Operand::Copy(Place::local(c)),
                    then: stop,
                    else_: next,
                });
                self.switch_to(stop);
                self.exit_to(depth);
                self.goto(exit);
            }
            Stage::Enumerate(idx) => {
                let et = self.place_ty(&elem);
                let t = Ty::Tuple(vec![size(), et.clone()]);
                let pair = Place::local(self.temp(t));
                let e = self.take(&elem, &et);
                self.assign(
                    pair.clone(),
                    Rvalue::Aggregate(Aggregate::Tuple, vec![Operand::Copy(idx.clone()), e]),
                );
                let after = self.new_block();
                self.stages(stages, i + 1, pair, after, exit, depth, end);
                self.switch_to(after);
                // The index of an element is below the source's length.
                self.assign(
                    idx.clone(),
                    Rvalue::Binary(BinOp::Add, Operand::Copy(idx.clone()), one()),
                );
                self.goto(next);
            }
        }
    }

    /// What the consumer does with `elem`, then on to `next`.
    fn end(&mut self, end: &End, elem: Place, next: BlockId, exit: BlockId, depth: usize) {
        let stop = |fb: &mut Self| {
            fb.exit_to(depth);
            fb.goto(exit);
        };
        // Branches on `c`: `then` runs and the loop ends, or on to `next`.
        let found = |fb: &mut Self, c: Operand, then: &dyn Fn(&mut Self)| {
            let yes = fb.new_block();
            fb.terminate(Terminator::If {
                cond: c,
                then: yes,
                else_: next,
            });
            fb.switch_to(yes);
            then(fb);
            stop(fb);
        };
        let et = self.place_ty(&elem);
        match end {
            End::Count(n) => {
                self.assign(
                    n.clone(),
                    Rvalue::Binary(
                        BinOp::Add,
                        Operand::Copy(n.clone()),
                        Operand::Const(Const::Int(1, IntTy::Size)),
                    ),
                );
                self.goto(next);
            }
            End::Sum(s, t) => {
                let rv = self.arith(
                    ast::BinOp::Add,
                    Operand::Copy(s.clone()),
                    t,
                    Operand::Copy(elem),
                    t,
                    t,
                );
                self.assign(s.clone(), rv);
                self.goto(next);
            }
            End::Best { best, max, elem: t } => {
                // `max` keeps the last of equals, `min` the first.
                let d = self.temp(Ty::Int(IntTy::U32));
                self.assign(Place::local(d), Rvalue::Variant(best.clone()));
                let (cmp, put) = (self.new_block(), self.new_block());
                self.terminate(Terminator::Switch {
                    value: Operand::Copy(Place::local(d)),
                    cases: vec![(0, put)],
                    default: Some(cmp),
                });
                self.switch_to(cmp);
                let held = best.clone().project(Proj::Variant(1)).field(0);
                let op = if *max { ast::BinOp::Ge } else { ast::BinOp::Lt };
                let rv = self.compare(op, Operand::Copy(elem.clone()), t, Operand::Copy(held), t);
                let c = self.temp(Ty::Bool);
                self.assign(Place::local(c), rv);
                self.terminate(Terminator::If {
                    cond: Operand::Copy(Place::local(c)),
                    then: put,
                    else_: next,
                });
                self.switch_to(put);
                let ot = self.place_ty(best);
                let v = self.variant(&ot, "Some", vec![Operand::Copy(elem)]);
                self.assign(best.clone(), v);
                self.goto(next);
            }
            End::Any { p, res, all } => {
                let c = self.predicate(p, &elem);
                let c = if *all { self.not(c) } else { c };
                let (res, all) = (res.clone(), *all);
                found(self, c, &|fb| {
                    fb.assign(res.clone(), Rvalue::Use(Operand::Const(Const::Bool(!all))));
                });
            }
            End::Find { p, res } => {
                let c = self.predicate(p, &elem);
                let res = res.clone();
                let (e, et) = (elem.clone(), et.clone());
                found(self, c, &|fb| {
                    let t = fb.place_ty(&res);
                    let v = fb.take(&e, &et);
                    let rv = fb.variant(&t, "Some", vec![v]);
                    fb.assign(res.clone(), rv);
                });
            }
            End::Position { p, res, i } => {
                let c = self.predicate(p, &elem);
                let yes = self.new_block();
                let no = self.new_block();
                self.terminate(Terminator::If {
                    cond: c,
                    then: yes,
                    else_: no,
                });
                self.switch_to(yes);
                let t = self.place_ty(res);
                let rv = self.variant(&t, "Some", vec![Operand::Copy(i.clone())]);
                self.assign(res.clone(), rv);
                stop(self);
                self.switch_to(no);
                self.assign(
                    i.clone(),
                    Rvalue::Binary(
                        BinOp::Add,
                        Operand::Copy(i.clone()),
                        Operand::Const(Const::Int(1, IntTy::Size)),
                    ),
                );
                self.goto(next);
            }
            End::Fold { f, acc } => {
                let at = self.place_ty(acc);
                let out = Place::local(self.temp(at.clone()));
                let a = self.take(acc, &at);
                let e = self.pass(f, 1, &elem);
                self.call(Callee::Value(Operand::Copy(f.clone())), vec![a, e], out.clone());
                let v = self.take(&out, &at);
                self.assign(acc.clone(), Rvalue::Use(v));
                self.goto(next);
            }
            End::ForEach(f) => {
                let u = self.unit();
                let a = self.pass(f, 0, &elem);
                self.call(Callee::Value(Operand::Copy(f.clone())), vec![a], u);
                self.goto(next);
            }
            End::Collect { vec, res, failed } => {
                let vt = self.place_ty(vec);
                let r_ty = Ty::Result(Box::new(Ty::unit()), Box::new(et.clone()));
                let r = Place::local(self.temp(r_ty.clone()));
                let v = self.temp(Ty::reference(true, vt));
                self.assign(
                    Place::local(v),
                    Rvalue::Ref {
                        mutable: true,
                        place: vec.clone(),
                    },
                );
                let e = self.take(&elem, &et);
                self.builtin_into(
                    r.clone(),
                    Builtin::VecPush,
                    vec![Operand::Copy(Place::local(v)), e],
                );
                let d = self.temp(Ty::Int(IntTy::U32));
                self.assign(Place::local(d), Rvalue::Variant(r.clone()));
                let err = self.cx.variant_index(&r_ty, "Err").unwrap_or(1);
                let full = self.new_block();
                self.terminate(Terminator::Switch {
                    value: Operand::Copy(Place::local(d)),
                    cases: vec![(i128::from(err), full)],
                    default: Some(next),
                });
                self.switch_to(full);
                // `Full(x)` is represented as `x`.
                let x = r.project(Proj::Variant(err)).field(0);
                let t = self.place_ty(res);
                let x = self.take(&x, &et);
                let rv = self.variant(&t, "Err", vec![x]);
                self.assign(res.clone(), rv);
                self.assign(failed.clone(), Rvalue::Use(Operand::Const(Const::Bool(true))));
                stop(self);
            }
            End::For(pat, body) => {
                self.loops.push(Loop {
                    next,
                    exit,
                    depth,
                    value: None,
                });
                self.push_scope(ScopeKind::Block);
                self.bind_irrefutable(pat, elem);
                let u = self.unit();
                self.block_into(u, body);
                self.pop_scope();
                self.loops.pop();
                self.goto(next);
            }
        }
    }

    /// The value at `p`, copied or moved.
    fn take(&mut self, p: &Place, t: &Ty) -> Operand {
        if self.cx.is_copy(t) {
            Operand::Copy(p.clone())
        } else {
            Operand::Move(p.clone())
        }
    }

    /// The `i`th argument for the closure at `f`: `elem` itself, or a borrow
    /// of it where the closure takes one.
    fn pass(&mut self, f: &Place, i: usize, elem: &Place) -> Operand {
        let et = self.place_ty(elem);
        let want = match self.place_ty(f) {
            Ty::Fn { params, .. } => params.get(i).cloned(),
            _ => None,
        };
        match want {
            Some(Ty::Ref { mutable, inner }) if *inner == et => {
                let r = self.temp(Ty::Ref { mutable, inner });
                self.assign(
                    Place::local(r),
                    Rvalue::Ref {
                        mutable,
                        place: elem.clone(),
                    },
                );
                Operand::Copy(Place::local(r))
            }
            _ => self.take(elem, &et),
        }
    }

    /// Calls the predicate at `p` on `elem`.
    fn predicate(&mut self, p: &Place, elem: &Place) -> Operand {
        let c = Place::local(self.temp(Ty::Bool));
        let a = self.pass(p, 0, elem);
        self.call(Callee::Value(Operand::Copy(p.clone())), vec![a], c.clone());
        Operand::Copy(c)
    }

    fn not(&mut self, c: Operand) -> Operand {
        let n = self.temp(Ty::Bool);
        self.assign(Place::local(n), Rvalue::Unary(UnOp::Not, c));
        Operand::Copy(Place::local(n))
    }
}
