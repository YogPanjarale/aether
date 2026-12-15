//! `par for` and `par { }` (SPEC E.16).
//!
//! The body becomes a function of its own, `body(env: &Env, i: usize)`,
//! run by [`Builtin::Par`] for each `i` in `0..n`. `Env` is a tuple of
//! borrows of the locals the body names, made by the caller: the threads
//! end before the caller goes on, so the borrows outlive them. The front end
//! has checked that the body only reads what other threads may also read,
//! and writes what no other thread touches (`E1501`, `E1502`).

use std::collections::HashMap;

use aether_resolve::{LocalId, Res};
use aether_syntax::ast::{self, Expr, ExprKind, Pat, StmtKind};
use aether_syntax::visit::{self, Visitor};
use aether_types::Ty as SrcTy;

use super::expr::strip;
use super::{Fb, ScopeKind};
use crate::*;

/// A name the body uses from the function around it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Captured {
    Local(LocalId),
    SelfValue,
}

/// In a `par` body: the environment parameter, and the slot of each
/// captured name. Each slot is a borrow of the caller's place.
pub(super) struct ParEnv {
    env: Local,
    slots: HashMap<Captured, u32>,
    /// The slots that hold a copy of the value rather than a borrow (a
    /// spawned thread's copies, SPEC F.11).
    copies: std::collections::HashSet<Captured>,
}

impl ParEnv {
    pub(super) fn new(env: Local, slots: HashMap<Captured, u32>) -> ParEnv {
        ParEnv {
            env,
            slots,
            copies: Default::default(),
        }
    }

    pub(super) fn with_copies(mut self, copies: std::collections::HashSet<Captured>) -> ParEnv {
        self.copies = copies;
        self
    }
}

/// What the body of a `par for` binds its pattern to.
enum Elem {
    /// `lo + i`, with `lo` in slot `.0`, of type `.1`.
    Range(u32, IntTy),
    /// Element `i` of the array or slice reached through slot `.0`,
    /// borrowed (`Some(mutable)`) or not.
    Index(u32, Option<bool>),
}

/// Collects the names a body uses.
struct Names<'r> {
    fb_res: &'r aether_resolve::Resolution,
    file: aether_resolve::FileId,
    found: Vec<Captured>,
}

impl Visitor for Names<'_> {
    fn visit_expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Name(id) => {
                if let Some(Res::Local(l)) = self.fb_res.get(self.file, id.span) {
                    self.found.push(Captured::Local(l));
                }
                if let Some(Res::SelfValue) = self.fb_res.get(self.file, id.span) {
                    self.found.push(Captured::SelfValue);
                }
            }
            ExprKind::SelfValue => self.found.push(Captured::SelfValue),
            _ => {}
        }
        visit::walk_expr(self, e);
    }
}

impl Fb<'_, '_> {
    /// The place of a captured name, inside a `par` body.
    pub(super) fn captured(&self, c: Captured) -> Option<Place> {
        let p = self.par.as_ref()?;
        let k = *p.slots.get(&c)?;
        let slot = Place::local(p.env).deref().field(k);
        Some(if p.copies.contains(&c) { slot } else { slot.deref() })
    }

    /// The caller's place for a name the body uses, if it has one: locals
    /// declared in the body don't exist yet, and channels and pools aren't
    /// places.
    pub(super) fn capture_place(&mut self, c: Captured) -> Option<Place> {
        match c {
            Captured::Local(l) => {
                if let Some(v) = self.vars.get(&l) {
                    return Some(Place::local(*v));
                }
                if let Some(p) = self.captured(c) {
                    return Some(p);
                }
                let task = self.task.as_ref()?;
                if let Some(i) = task.owns.get(&l) {
                    return Some(Place::local(Local(1)).deref().field(*i));
                }
                let i = task.state.get(&l)?;
                Some(Place::local(Local(2)).deref().field(*i))
            }
            Captured::SelfValue => self.captured(c).or(self.self_local.map(Place::local)),
        }
    }

    /// `par for pat in iter { body }`.
    pub(super) fn par_for(&mut self, pat: &Pat, iter: &Expr, body: &ast::Block) {
        let iter = strip(iter);
        let size = Ty::Int(IntTy::Size);
        let n = self.temp(size.clone());
        let (extra, elem) = if let ExprKind::Range { lo, hi, inclusive } = &iter.kind {
            let (Some(lo), Some(hi)) = (lo, hi) else { return };
            let ty = self.ty_of(lo);
            let Ty::Int(it) = ty else { return };
            let lo_v = self.operand(lo);
            let lo = self.temp(ty.clone());
            self.assign(Place::local(lo), Rvalue::Use(lo_v));
            let hi_v = self.operand(hi);
            let hi = self.temp(ty.clone());
            self.assign(Place::local(hi), Rvalue::Use(hi_v));
            self.range_count(n, lo, hi, *inclusive);
            (Place::local(lo), Elem::Range(0, it))
        } else {
            // `&xs`, `&var xs`, or a borrow: the body indexes it.
            let mutable = match self.src(iter) {
                SrcTy::Ref { mutable, .. } => mutable,
                _ => false,
            };
            let base = match &iter.kind {
                ExprKind::Borrow { expr, .. } => match self.try_place(expr) {
                    Some(p) => p,
                    None => {
                        // `&xs[a..b]`: the slice, borrowed once.
                        let t = self.ty_of(iter);
                        let r = self.temp(t);
                        self.expr_into(Place::local(r), iter);
                        Place::local(r)
                    }
                },
                _ => self.place(iter),
            };
            let coll = self.deref_all(base.clone());
            self.assign(Place::local(n), Rvalue::Len(coll));
            (base, Elem::Index(0, Some(mutable)))
        };
        self.par_call(body, Some(extra), Operand::Copy(Place::local(n)), |fb, env, i| {
            let item = match elem {
                Elem::Range(k, it) => {
                    let lo = Place::local(env).deref().field(k).deref();
                    let off = fb.temp(Ty::Int(it));
                    fb.assign(
                        Place::local(off),
                        Rvalue::Cast(Operand::Copy(Place::local(i)), Ty::Int(it)),
                    );
                    let x = fb.temp(Ty::Int(it));
                    // `lo + i <= hi`, so this can't overflow.
                    fb.assign(
                        Place::local(x),
                        Rvalue::Binary(BinOp::Add, Operand::Copy(lo), Operand::Copy(Place::local(off))),
                    );
                    Place::local(x)
                }
                Elem::Index(k, by_ref) => {
                    let base = Place::local(env).deref().field(k).deref();
                    let coll = fb.deref_all(base);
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
            fb.bind_irrefutable(pat, item);
            let u = fb.unit();
            fb.block_into(u, body);
        });
    }

    /// `par { s1; s2; ... }`: statement `i` runs as index `i`.
    pub(super) fn par_block(&mut self, body: &ast::Block) {
        let n = body.stmts.len() as i128;
        let count = Operand::Const(Const::Int(n, IntTy::Size));
        self.par_call(body, None, count, |fb, _env, i| {
            let done = fb.new_block();
            let cases: Vec<(i128, BlockId)> = (0..n).map(|k| (k, fb.new_block())).collect();
            fb.terminate(Terminator::Switch {
                value: Operand::Copy(Place::local(i)),
                cases: cases.clone(),
                default: Some(done),
            });
            for ((_, bb), s) in cases.into_iter().zip(&body.stmts) {
                fb.switch_to(bb);
                fb.push_scope(ScopeKind::Block);
                match &s.kind {
                    StmtKind::Expr(e) => {
                        let dest = match fb.ty_of(e) {
                            t if t.is_unit() || t == Ty::Never => fb.unit(),
                            t => Place::local(fb.temp(t)),
                        };
                        fb.push_scope(ScopeKind::Stmt);
                        fb.expr_into(dest, e);
                        fb.pop_scope();
                    }
                    _ => fb.stmt(s),
                }
                fb.pop_scope();
                fb.goto(done);
            }
            fb.switch_to(done);
        });
    }

    /// `n = hi - lo`, plus one if `inclusive`, or zero when the range is
    /// empty. Worked out in 64 bits, so it can't overflow for any range
    /// that has fewer than 2^64 values.
    fn range_count(&mut self, n: Local, lo: Local, hi: Local, inclusive: bool) {
        let size = Ty::Int(IntTy::Size);
        let some = self.temp(Ty::Bool);
        let op = if inclusive { BinOp::Le } else { BinOp::Lt };
        self.assign(
            Place::local(some),
            Rvalue::Binary(
                op,
                Operand::Copy(Place::local(lo)),
                Operand::Copy(Place::local(hi)),
            ),
        );
        let (yes, no, done) = (self.new_block(), self.new_block(), self.new_block());
        self.terminate(Terminator::If {
            cond: Operand::Copy(Place::local(some)),
            then: yes,
            else_: no,
        });
        self.switch_to(yes);
        let wide = |fb: &mut Self, l: Local| {
            let t = fb.temp(Ty::Int(IntTy::I64));
            fb.assign(
                Place::local(t),
                Rvalue::Cast(Operand::Copy(Place::local(l)), Ty::Int(IntTy::I64)),
            );
            t
        };
        let (l, h) = (wide(self, lo), wide(self, hi));
        let d = self.temp(Ty::Int(IntTy::I64));
        self.assign(
            Place::local(d),
            Rvalue::Binary(
                BinOp::Sub,
                Operand::Copy(Place::local(h)),
                Operand::Copy(Place::local(l)),
            ),
        );
        self.assign(
            Place::local(n),
            Rvalue::Cast(Operand::Copy(Place::local(d)), size),
        );
        if inclusive {
            self.assign(
                Place::local(n),
                Rvalue::Binary(
                    BinOp::Add,
                    Operand::Copy(Place::local(n)),
                    Operand::Const(Const::Int(1, IntTy::Size)),
                ),
            );
        }
        self.goto(done);
        self.switch_to(no);
        self.assign(
            Place::local(n),
            Rvalue::Use(Operand::Const(Const::Int(0, IntTy::Size))),
        );
        self.goto(done);
        self.switch_to(done);
    }

    /// Builds the body function with `build(fb, env, i)`, its environment
    /// (`extra` first, if any, then each captured name), and the call.
    fn par_call(
        &mut self,
        body: &ast::Block,
        extra: Option<Place>,
        n: Operand,
        build: impl FnOnce(&mut Fb<'_, '_>, Local, Local),
    ) {
        let mut names = Names {
            fb_res: self.cx.res,
            file: self.file,
            found: Vec::new(),
        };
        names.visit_block(body);
        let mut places: Vec<Place> = extra.into_iter().collect();
        let mut slots = HashMap::new();
        for c in names.found {
            if slots.contains_key(&c) {
                continue;
            }
            if let Some(p) = self.capture_place(c) {
                slots.insert(c, places.len() as u32);
                places.push(p);
            }
        }
        // The environment: a borrow of each place.
        let mut ops = Vec::new();
        let mut tys = Vec::new();
        for p in places {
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
        // The body.
        self.pars += 1;
        let name = format!("{}.par{}", self.name, self.pars);
        let id = self.cx.reserve(name.clone());
        let file = self.file;
        let (decl, loc) = (self.decl, self.loc);
        let mut fb = Fb::new(self.cx, file, name, FnKind::Fn, Ty::unit());
        fb.decl = decl;
        // The body's scopes are its own.
        fb.decl.scope = 0;
        fb.loc = Loc { scope: 0, ..loc };
        let env_param = fb.new_local(
            Ty::reference(false, env_ty),
            LocalKind::Named {
                name: "env".into(),
                source: "env".into(),
                mutable: false,
            },
        );
        let i = fb.new_local(
            Ty::Int(IntTy::Size),
            LocalKind::Named {
                name: "i".into(),
                source: "usize".into(),
                mutable: false,
            },
        );
        fb.params = 2;
        fb.par = Some(ParEnv::new(env_param, slots));
        build(&mut fb, env_param, i);
        let f = fb.finish();
        self.cx.module.functions[id.0 as usize] = f;
        let u = self.unit();
        self.builtin_into(u, Builtin::Par(id), vec![Operand::Copy(Place::local(env_ref)), n]);
    }
}
