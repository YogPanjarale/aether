//! Expressions and statements.

use aether_resolve::{DefKind, LocalKind as ResLocalKind, Res};
use aether_syntax::ast::{self, AssignOp, Expr, ExprKind, StmtKind};
use aether_syntax::token::Number;
use aether_syntax::units::QuantityKind;
use aether_types::Ty as SrcTy;
use aether_types::consts::Value;

use super::{Fb, ScopeKind, number};
use crate::*;

pub(super) fn strip(e: &Expr) -> &Expr {
    match &e.kind {
        ExprKind::Paren(x) => strip(x),
        _ => e,
    }
}

impl Fb<'_, '_> {
    // ---- types of expressions ---------------------------------------------

    /// An expression's source type.
    pub(super) fn src(&self, e: &Expr) -> SrcTy {
        let e = strip(e);
        self.cx
            .types
            .exprs
            .get(&(self.file, e.span.lo, e.span.hi))
            .cloned()
            .unwrap_or_else(SrcTy::unit)
    }

    pub(super) fn ty_of(&mut self, e: &Expr) -> Ty {
        let t = self.src(e);
        self.cx.ty(&t)
    }

    // ---- bodies and blocks -------------------------------------------------

    pub(super) fn body(&mut self, b: &ast::Block) {
        self.block_into(Place::local(Local(0)), b);
    }

    pub(super) fn block_into(&mut self, dest: Place, b: &ast::Block) {
        let outer = self.enter_block(b.span);
        self.block_here(dest, b);
        self.leave_block(outer);
    }

    fn block_here(&mut self, dest: Place, b: &ast::Block) {
        self.push_scope(ScopeKind::Block);
        let n = b.stmts.len();
        for (i, s) in b.stmts.iter().enumerate() {
            match &s.kind {
                // A block whose value is discarded, such as a unit
                // function's or a task's body, discards its final value
                // too: `while … bound N`'s `Bool` (SPEC 6.1).
                StmtKind::Expr(e)
                    if i + 1 == n && !(self.place_ty(&dest).is_unit() && !self.ty_of(e).is_unit()) =>
                {
                    self.push_scope(ScopeKind::Stmt);
                    self.expr_into(dest.clone(), e);
                    self.pop_scope();
                }
                _ => {
                    let counters = self.loop_counters(&b.stmts, i);
                    let n = counters.len();
                    self.counters.extend(counters);
                    self.stmt(s);
                    self.counters.truncate(self.counters.len() - n);
                }
            }
        }
        self.pop_scope();
    }

    pub(super) fn stmt(&mut self, s: &ast::Stmt) {
        let outer = self.at(s.span);
        self.stmt_here(s);
        self.loc = outer;
    }

    fn stmt_here(&mut self, s: &ast::Stmt) {
        self.push_scope(ScopeKind::Stmt);
        match &s.kind {
            StmtKind::Let {
                pat, value, else_, ..
            } => self.let_stmt(pat, value, else_.as_ref()),
            StmtKind::Assign { target, op, value } => self.assign_stmt(target, *op, value),
            StmtKind::Expr(e) => {
                let dest = match self.ty_of(e) {
                    t if t.is_unit() || t == Ty::Never => self.unit(),
                    t => Place::local(self.temp(t)),
                };
                self.expr_into(dest, e);
            }
            StmtKind::Error => {}
        }
        self.pop_scope();
    }

    fn assign_stmt(&mut self, target: &Expr, op: AssignOp, value: &Expr) {
        let op = match op {
            AssignOp::Set => {
                let v = self.operand(value);
                let place = self.place(target);
                // The old value is dropped first.
                if self.cx.needs_drop(&self.place_ty(&place)) {
                    if place.proj.is_empty() {
                        self.drop_local(place.local);
                    } else {
                        self.assign_field(place, v);
                        return;
                    }
                }
                self.assign(place, Rvalue::Use(v));
                return;
            }
            AssignOp::Add => ast::BinOp::Add,
            AssignOp::Sub => ast::BinOp::Sub,
            AssignOp::Mul => ast::BinOp::Mul,
            AssignOp::Div => ast::BinOp::Div,
        };
        if op == ast::BinOp::Add && self.counter_step(target, value) {
            // It can't overflow (see `counter.rs`).
            let place = self.place(target);
            let one = self.operand(value);
            self.assign(
                place.clone(),
                Rvalue::Binary(BinOp::Add, Operand::Copy(place), one),
            );
            return;
        }
        let r = self.operand(value);
        let place = self.place(target);
        let lt = self.src(target);
        let rt = self.src(value);
        let rv = self.arith(op, Operand::Copy(place.clone()), &lt, r, &rt, &lt);
        self.assign(place, rv);
    }

    // ---- operands and places -------------------------------------------------

    /// An expression as an operand.
    pub(super) fn operand(&mut self, e: &Expr) -> Operand {
        if let Some(c) = self.constant(e) {
            return Operand::Const(c);
        }
        if let Some(p) = self.try_place(e) {
            return self.use_place(p);
        }
        let ty = self.ty_of(e);
        let t = self.temp(ty);
        self.expr_into(Place::local(t), e);
        self.use_place(Place::local(t))
    }

    /// An expression as a place: itself if it is one, otherwise a
    /// temporary holding its value.
    pub(super) fn place(&mut self, e: &Expr) -> Place {
        if let Some(p) = self.try_place(e) {
            return p;
        }
        let ty = self.ty_of(e);
        let t = self.temp(ty);
        self.expr_into(Place::local(t), e);
        Place::local(t)
    }

    /// Follows references and `Owned<T>` to the value.
    pub(super) fn deref_all(&self, mut p: Place) -> Place {
        while matches!(
            self.place_ty(&p),
            Ty::Ref { .. } | Ty::Owned(_) | Ty::Box(..) | Ty::Slot(..)
        ) {
            p = p.deref();
        }
        p
    }

    /// Whether `e` names a value, rather than a type, module or the board.
    pub(super) fn is_value(&self, e: &Expr) -> bool {
        match &strip(e).kind {
            ExprKind::Name(id) => match self.cx.res.get(self.file, id.span) {
                // `T` in `T.default()` is a type.
                Some(Res::Local(l)) => !matches!(
                    self.cx.res.local(l).kind,
                    ResLocalKind::Channel | ResLocalKind::Pool | ResLocalKind::TypeParam { .. }
                ),
                Some(Res::SelfValue) => true,
                Some(Res::Def(d)) => self.cx.res.def(d).kind == DefKind::Const,
                _ => false,
            },
            ExprKind::Field { base, .. } => self.is_value(base),
            _ => true,
        }
    }

    pub(super) fn try_place(&mut self, e: &Expr) -> Option<Place> {
        let e = strip(e);
        match &e.kind {
            ExprKind::Name(id) => match self.cx.res.get(self.file, id.span)? {
                Res::Local(l) => {
                    if let Some(v) = self.vars.get(&l) {
                        return Some(Place::local(*v));
                    }
                    if let Some(p) = self.captured(super::par::Captured::Local(l)) {
                        return Some(p);
                    }
                    let task = self.task.as_ref()?;
                    if let Some(i) = task.owns.get(&l) {
                        return Some(Place::local(Local(1)).deref().field(*i));
                    }
                    let i = task.state.get(&l)?;
                    Some(Place::local(Local(2)).deref().field(*i))
                }
                Res::SelfValue => self
                    .captured(super::par::Captured::SelfValue)
                    .or(self.self_local.map(Place::local)),
                _ => None,
            },
            ExprKind::SelfValue => self
                .captured(super::par::Captured::SelfValue)
                .or(self.self_local.map(Place::local)),
            ExprKind::Field { base, name } => {
                if !self.is_value(base) {
                    return None;
                }
                if matches!(self.src(base), SrcTy::Channel { .. }) {
                    return None;
                }
                let p = self.place(base);
                let p = self.deref_all(p);
                let ty = self.place_ty(&p);
                let i = self.cx.field_index(&ty, &name.name)?;
                Some(p.field(i))
            }
            ExprKind::Index { base, index } => {
                if matches!(strip(index).kind, ExprKind::Range { .. }) {
                    // `xs[a..b].len()`: the slice, through a hidden borrow.
                    let rv = self.borrow(false, e);
                    let ty = self.ty_of(e);
                    let t = self.temp(Ty::reference(false, ty));
                    self.assign(Place::local(t), rv);
                    return Some(Place::local(t).deref());
                }
                let p = self.place(base);
                let p = self.deref_all(p);
                if let Ty::List(elem, _) = self.place_ty(&p) {
                    return Some(self.list_index(p, *elem, index));
                }
                let i = self.index(&p, index);
                Some(p.project(Proj::Index(i)))
            }
            ExprKind::Unary {
                op: ast::UnOp::Deref,
                expr,
            } => {
                let p = self.place(expr);
                Some(p.deref())
            }
            _ => None,
        }
    }

    /// `list[i]`: checked against the length, then the element through
    /// the reference `list_at` gives.
    fn list_index(&mut self, list: Place, elem: Ty, index: &Expr) -> Place {
        let i = self.operand(index);
        let i = match i {
            Operand::Copy(Place { local, proj }) if proj.is_empty() => local,
            other => {
                let t = self.temp(Ty::Int(IntTy::Size));
                self.assign(Place::local(t), Rvalue::Use(other));
                t
            }
        };
        let lt = self.place_ty(&list);
        let shared = |fb: &mut Self| {
            let r = fb.temp(Ty::reference(false, lt.clone()));
            fb.assign(
                Place::local(r),
                Rvalue::Ref {
                    mutable: false,
                    place: list.clone(),
                },
            );
            Operand::Copy(Place::local(r))
        };
        let len = self.temp(Ty::Int(IntTy::Size));
        let r = shared(self);
        self.builtin_into(Place::local(len), Builtin::ListLen, vec![r]);
        let ok = self.temp(Ty::Bool);
        self.assign(
            Place::local(ok),
            Rvalue::Binary(
                BinOp::Lt,
                Operand::Copy(Place::local(i)),
                Operand::Copy(Place::local(len)),
            ),
        );
        self.assert(Operand::Copy(Place::local(ok)), RuntimeFault::Contract);
        let at = self.temp(Ty::reference(false, elem));
        let r = shared(self);
        self.builtin_into(
            Place::local(at),
            Builtin::ListAt,
            vec![r, Operand::Copy(Place::local(i))],
        );
        Place::local(at).deref()
    }

    /// An index into the array or slice at `base`, checked unless its known
    /// interval proves it in bounds (SPEC 5.5).
    fn index(&mut self, base: &Place, index: &Expr) -> Local {
        let i = self.operand(index);
        let i = match i {
            Operand::Copy(Place { local, proj }) if proj.is_empty() => local,
            other => {
                let t = self.temp(Ty::Int(IntTy::Size));
                self.assign(Place::local(t), Rvalue::Use(other));
                t
            }
        };
        let proven = match (self.place_ty(base), self.interval(index)) {
            (Ty::Array(_, n), Some((lo, hi))) => lo >= 0 && hi < i128::from(n),
            _ => false,
        };
        if !proven {
            let len = self.temp(Ty::Int(IntTy::Size));
            self.assign(Place::local(len), Rvalue::Len(base.clone()));
            let ok = self.temp(Ty::Bool);
            self.assign(
                Place::local(ok),
                Rvalue::Binary(
                    BinOp::Lt,
                    Operand::Copy(Place::local(i)),
                    Operand::Copy(Place::local(len)),
                ),
            );
            self.assert(Operand::Copy(Place::local(ok)), RuntimeFault::Contract);
        }
        i
    }

    /// Continues if `cond` holds, otherwise raises `fault`.
    pub(super) fn assert(&mut self, cond: Operand, fault: RuntimeFault) {
        let next = self.new_block();
        let unwind = self.unwind();
        self.terminate(Terminator::Assert {
            cond,
            expected: true,
            fault,
            next,
            unwind,
        });
        self.switch_to(next);
    }

    /// The known interval of an integer expression (SPEC 5.4), for the
    /// cases that prove indices in bounds.
    fn interval(&self, e: &Expr) -> Option<(i128, i128)> {
        let e = strip(e);
        if let ExprKind::Number(Number::Int(v)) = &e.kind {
            return Some((i128::from(*v), i128::from(*v)));
        }
        if let ExprKind::Name(id) = &e.kind
            && let Some(Res::Def(d)) = self.cx.res.get(self.file, id.span)
            && let Some((Value::Int(v), _)) = self.cx.types.consts.consts.get(&d)
        {
            return Some((*v, *v));
        }
        if let ExprKind::Cast { expr, .. } = &e.kind {
            return self.interval(expr);
        }
        match self.src(e) {
            SrcTy::Range {
                lo, hi, inclusive, ..
            } => {
                let lo = i128::from(self.cx.constant(&lo));
                let hi = i128::from(self.cx.constant(&hi));
                Some((lo, if inclusive { hi } else { hi - 1 }))
            }
            _ => None,
        }
    }

    // ---- constants -------------------------------------------------------------

    /// The value of a literal or a named constant, in the expression's type.
    pub(super) fn constant(&mut self, e: &Expr) -> Option<Const> {
        let e = strip(e);
        let ty = self.ty_of(e);
        Some(match &e.kind {
            ExprKind::Number(n) => match ty {
                Ty::Int(t) => Const::Int(
                    match n {
                        Number::Int(v) => i128::from(*v),
                        Number::Float(f) => *f as i128,
                    },
                    t,
                ),
                Ty::Float(f) => Const::Float(number(n), f),
                _ => return None,
            },
            ExprKind::Quantity(n, unit) => quantity(number(n) * unit.scale, unit.kind),
            ExprKind::Str(s) => Const::Str(s.clone()),
            ExprKind::Char(c) => Const::Char(*c),
            ExprKind::Bool(b) => Const::Bool(*b),
            ExprKind::Name(id) => match self.cx.res.get(self.file, id.span)? {
                Res::Def(d) if self.cx.res.def(d).kind == DefKind::Const => {
                    let (v, _) = self.cx.types.consts.consts.get(&d)?;
                    value(v, &ty)?
                }
                // `N`: the instance's value for it.
                Res::Local(l) => match self.cx.res.local(l).kind {
                    ResLocalKind::ConstParam { index } => match (self.cx.subst.get(index as usize)?, ty) {
                        (aether_types::Ty::Value(aether_types::Const::Value(v)), Ty::Int(t)) => {
                            Const::Int(*v, t)
                        }
                        _ => return None,
                    },
                    _ => return None,
                },
                _ => return None,
            },
            ExprKind::Field { base, name } => {
                let ExprKind::Name(id) = &strip(base).kind else {
                    return None;
                };
                match self.cx.res.get(self.file, id.span)? {
                    Res::Module(m) => {
                        let d = *self.cx.res.items.get(m.0 as usize)?.get(&name.name)?;
                        let (v, _) = self.cx.types.consts.consts.get(&d)?;
                        value(v, &ty)?
                    }
                    Res::Def(d) if self.cx.res.def(d).kind == DefKind::Packet => {
                        let (data, wire) = *self.cx.types.consts.packet_sizes.get(&d)?;
                        let Ty::Int(t) = ty else { return None };
                        match name.name.as_str() {
                            "DATA_SIZE" => Const::Int(i128::from(data), t),
                            "WIRE_SIZE" => Const::Int(i128::from(wire), t),
                            "APID" => Const::Int(i128::from(*self.cx.types.consts.apids.get(&d)?), t),
                            _ => return None,
                        }
                    }
                    _ => return None,
                }
            }
            _ => return None,
        })
    }

    /// An array constant, built element by element where it's used.
    fn const_array(&mut self, dest: Place, v: &Value, ty: &Ty) {
        let (Value::Array(xs), Ty::Array(elem, _)) = (v, ty) else {
            return;
        };
        let mut ops = Vec::with_capacity(xs.len());
        for x in xs {
            let op = match x {
                Value::Array(_) => {
                    let t = self.temp((**elem).clone());
                    self.const_array(Place::local(t), x, elem);
                    Operand::Copy(Place::local(t))
                }
                x => Operand::Const(value(x, elem).unwrap_or(Const::Unit)),
            };
            ops.push(op);
        }
        self.assign(dest, Rvalue::Aggregate(Aggregate::Array((**elem).clone()), ops));
    }

    // ---- expressions -------------------------------------------------------------

    /// Evaluates `e` and writes its value to `dest`.
    pub(super) fn expr_into(&mut self, dest: Place, e: &Expr) {
        let outer = self.at(strip(e).span);
        self.expr_here(dest, e);
        self.loc = outer;
    }

    fn expr_here(&mut self, dest: Place, e: &Expr) {
        let e = strip(e);
        if let Some(c) = self.constant(e) {
            self.assign(dest, Rvalue::Use(Operand::Const(c)));
            return;
        }
        match &e.kind {
            ExprKind::Name(id) => {
                if let Some(Res::Def(d)) = self.cx.res.get(self.file, id.span)
                    && let Some((v @ Value::Array(_), _)) = self.cx.types.consts.consts.get(&d)
                {
                    let ty = self.ty_of(e);
                    self.const_array(dest, v, &ty);
                } else if let Some(Res::Def(d)) = self.cx.res.get(self.file, id.span)
                    && self.cx.res.def(d).kind == DefKind::Fn
                {
                    self.fn_value_into(dest, d);
                } else if let Some(p) = self.try_place(e) {
                    let v = self.use_place(p);
                    self.assign(dest, Rvalue::Use(v));
                } else if let Some(Res::Prelude(p)) = self.cx.res.get(self.file, id.span) {
                    // `None`.
                    let ty = self.ty_of(e);
                    let _ = p;
                    self.assign(dest, Rvalue::Aggregate(Aggregate::Option(ty, 0), Vec::new()));
                }
            }
            ExprKind::SelfValue | ExprKind::Index { .. } => {
                let p = self.try_place(e).expect("a place");
                let v = self.use_place(p);
                self.assign(dest, Rvalue::Use(v));
            }
            ExprKind::Unary {
                op: ast::UnOp::Deref, ..
            } => {
                let p = self.try_place(e).expect("a place");
                let v = self.use_place(p);
                self.assign(dest, Rvalue::Use(v));
            }
            ExprKind::Variant(name) => {
                let ty = self.ty_of(e);
                let rv = self.variant(&ty, &name.name, Vec::new());
                self.assign(dest, rv);
            }
            ExprKind::Field { base, name } => {
                if let Some(p) = self.try_place(e) {
                    let v = self.use_place(p);
                    self.assign(dest, Rvalue::Use(v));
                    return;
                }
                // `Enum.Variant`, or a peripheral taken from the board.
                if let Some(path) = self.board_path(e) {
                    self.builtin_into(dest, Builtin::Peripheral(path), Vec::new());
                    return;
                }
                let ty = self.ty_of(e);
                let _ = base;
                let rv = self.variant(&ty, &name.name, Vec::new());
                self.assign(dest, rv);
            }
            ExprKind::Call { .. } | ExprKind::MethodCall { .. } => self.call_into(dest, e),
            // The call does the waiting: see `await_call`, `sleep` and `wait`.
            ExprKind::Await(x) => self.expr_into(dest, x),
            ExprKind::Unary { op, expr } => {
                let t = self.src(expr);
                // `-128` is one constant: as `0 - 128`, the 128 alone would
                // overflow an `Int8` (the checker allows the literal).
                if *op == ast::UnOp::Neg
                    && let ExprKind::Number(aether_syntax::Number::Int(v)) = &strip(expr).kind
                    && let Ty::Int(i) = self.cx.ty(&t)
                {
                    let c = Operand::Const(Const::Int(-i128::from(*v), i));
                    self.assign(dest, Rvalue::Use(c));
                    return;
                }
                let x = self.operand(expr);
                let rv = match op {
                    ast::UnOp::Not => Rvalue::Unary(UnOp::Not, x),
                    ast::UnOp::BitNot => Rvalue::Unary(UnOp::BitNot, x),
                    _ => match self.cx.ty(&t) {
                        Ty::Int(i) => {
                            self.checked(BinOp::Sub, Operand::Const(Const::Int(0, i)), x, Ty::Int(i))
                        }
                        _ => Rvalue::Unary(UnOp::Neg, x),
                    },
                };
                self.assign(dest, rv);
            }
            ExprKind::Borrow { mutable, expr } => {
                let rv = self.borrow(*mutable, expr);
                self.assign(dest, rv);
            }
            ExprKind::Binary { op, lhs, rhs } => match op {
                ast::BinOp::And | ast::BinOp::Or => self.logical(dest, *op, lhs, rhs),
                _ => {
                    let lt = self.src(lhs);
                    let rt = self.src(rhs);
                    let out = self.src(e);
                    let l = self.operand(lhs);
                    let r = self.operand(rhs);
                    let rv = if op.is_comparison() {
                        self.compare(*op, l, &lt, r, &rt)
                    } else {
                        self.arith(*op, l, &lt, r, &rt, &out)
                    };
                    self.assign(dest, rv);
                }
            },
            ExprKind::Cast { expr, .. } => {
                let from = self.ty_of(expr);
                let to = self.ty_of(e);
                let x = self.operand(expr);
                let rv = if from == to {
                    Rvalue::Use(x)
                } else {
                    Rvalue::Cast(x, to)
                };
                self.assign(dest, rv);
            }
            ExprKind::Try(x) => self.try_into(dest, x),
            ExprKind::Struct { fields, .. } => {
                let ty = self.ty_of(e);
                let Ty::Adt(id) = ty else { return };
                let mut values: Vec<(u32, Operand)> = Vec::new();
                for f in fields {
                    let v = match &f.value {
                        Some(v) => self.operand(v),
                        None => {
                            let name = Expr {
                                kind: ExprKind::Name(f.name.clone()),
                                span: f.name.span,
                            };
                            self.operand(&name)
                        }
                    };
                    let i = self.cx.field_index(&ty, &f.name.name).unwrap_or(0);
                    values.push((i, v));
                }
                values.sort_by_key(|(i, _)| *i);
                let ops = values.into_iter().map(|(_, v)| v).collect();
                self.assign(dest, Rvalue::Aggregate(Aggregate::Struct(id), ops));
            }
            ExprKind::Bytes(b) => {
                let ops = b
                    .iter()
                    .map(|&x| Operand::Const(Const::Int(i128::from(x), IntTy::U8)))
                    .collect();
                self.assign(dest, Rvalue::Aggregate(Aggregate::Array(Ty::Int(IntTy::U8)), ops));
            }
            ExprKind::Array(xs) => {
                let elem = match self.ty_of(e) {
                    Ty::Array(x, _) => *x,
                    _ => Ty::unit(),
                };
                let ops = xs.iter().map(|x| self.operand(x)).collect();
                self.assign(dest, Rvalue::Aggregate(Aggregate::Array(elem), ops));
            }
            ExprKind::ArrayRepeat { value, count } => {
                let n = self
                    .cx
                    .types
                    .consts
                    .exprs
                    .get(&(self.file, count.span.lo, count.span.hi))
                    .copied()
                    .map(|n| u64::try_from(n).unwrap_or(0))
                    // `[0; N]`: the length from the instance's type.
                    .unwrap_or_else(|| match self.src(e) {
                        SrcTy::Array(_, c) => self.cx.constant(&c),
                        _ => 0,
                    });
                let v = self.operand(value);
                self.assign(dest, Rvalue::Repeat(v, n));
            }
            ExprKind::Tuple(xs) => {
                let ops: Vec<Operand> = xs.iter().map(|x| self.operand(x)).collect();
                if ops.is_empty() {
                    self.assign(dest, Rvalue::Use(Operand::Const(Const::Unit)));
                } else {
                    self.assign(dest, Rvalue::Aggregate(Aggregate::Tuple, ops));
                }
            }
            ExprKind::Block(b) => self.block_into(dest, b),
            ExprKind::If { cond, then, else_ } => self.if_into(dest, cond, then, else_.as_deref()),
            ExprKind::Match { scrutinee, arms } => self.match_into(dest, scrutinee, arms),
            ExprKind::For {
                pat,
                iter,
                body,
                par: false,
            } => self.for_loop(pat, iter, body),
            ExprKind::For { pat, iter, body, .. } => self.par_for(pat, iter, body),
            ExprKind::Par(b) => self.par_block(b),
            ExprKind::Closure(c) => self.closure_into(dest, e, c),
            ExprKind::While { cond, bound, body } => self.while_into(dest, cond, bound.as_deref(), body),
            ExprKind::Loop(body) => self.loop_into(dest, body),
            ExprKind::Break(v) => {
                let Some(l) = self.loops.last() else { return };
                let (exit, depth, value) = (l.exit, l.depth, l.value.clone());
                if let (Some(v), Some(place)) = (v, value) {
                    self.expr_into(place, v);
                }
                self.exit_to(depth);
                self.goto(exit);
            }
            ExprKind::Continue => {
                let Some(l) = self.loops.last() else { return };
                let (next, depth) = (l.next, l.depth);
                self.exit_to(depth);
                self.goto(next);
            }
            ExprKind::Return(v) => {
                if let Some(v) = v {
                    self.expr_into(Place::local(Local(0)), v);
                }
                self.exit_to(0);
                self.terminate(Terminator::Return);
            }
            ExprKind::Raise(x) => {
                let v = self.operand(x);
                let unwind = self.unwind();
                self.terminate(Terminator::Raise { value: v, unwind });
            }
            // Literals and constants were handled above; ranges appear only
            // in `for`, slices and patterns.
            ExprKind::Number(_)
            | ExprKind::Quantity(..)
            | ExprKind::Str(_)
            | ExprKind::Char(_)
            | ExprKind::Bool(_)
            | ExprKind::Range { .. }
            | ExprKind::Paren(_)
            | ExprKind::Error => {}
        }
    }

    /// The path of a peripheral taken from the board: `board.pins.pa5`.
    pub(super) fn board_path(&self, e: &Expr) -> Option<Vec<String>> {
        match &strip(e).kind {
            ExprKind::Name(id) if self.cx.res.get(self.file, id.span) == Some(Res::Board) => Some(Vec::new()),
            ExprKind::Field { base, name } => {
                let mut path = self.board_path(base)?;
                path.push(name.name.clone());
                Some(path)
            }
            _ => None,
        }
    }

    /// A variant of an enum, `Option` or `Result` with its payload.
    pub(super) fn variant(&mut self, ty: &Ty, name: &str, payload: Vec<Operand>) -> Rvalue {
        let i = self.cx.variant_index(ty, name).unwrap_or(0);
        let agg = match ty {
            Ty::Option(_) => Aggregate::Option(ty.clone(), i),
            Ty::Result(..) => Aggregate::Result(ty.clone(), i),
            Ty::Adt(id) => Aggregate::Enum(*id, i),
            _ => Aggregate::Tuple,
        };
        Rvalue::Aggregate(agg, payload)
    }

    fn borrow(&mut self, mutable: bool, e: &Expr) -> Rvalue {
        if let ExprKind::Index { base, index } = &strip(e).kind
            && let ExprKind::Range { lo, hi, .. } = &strip(index).kind
        {
            let place = self.place(base);
            let place = self.deref_all(place);
            let size = |v| Operand::Const(Const::Int(v, IntTy::Size));
            let lo = match lo {
                Some(x) => self.operand(x),
                None => size(0),
            };
            let len = self.temp(Ty::Int(IntTy::Size));
            self.assign(Place::local(len), Rvalue::Len(place.clone()));
            let hi = match hi {
                Some(x) => self.operand(x),
                None => Operand::Copy(Place::local(len)),
            };
            // `lo <= hi <= len` (SPEC 5.5); `0 <= hi` always holds, and so
            // does `hi <= len` for `a[lo..]`.
            let mut checks = Vec::new();
            if hi != Operand::Copy(Place::local(len)) {
                checks.push((hi.clone(), Operand::Copy(Place::local(len))));
            }
            if lo != size(0) {
                checks.insert(0, (lo.clone(), hi.clone()));
            }
            for (a, b) in checks {
                let ok = self.temp(Ty::Bool);
                self.assign(Place::local(ok), Rvalue::Binary(BinOp::Le, a, b));
                self.assert(Operand::Copy(Place::local(ok)), RuntimeFault::Contract);
            }
            return Rvalue::Subslice {
                mutable,
                place,
                lo,
                hi,
            };
        }
        let place = self.place(e);
        Rvalue::Ref { mutable, place }
    }

    fn logical(&mut self, dest: Place, op: ast::BinOp, lhs: &Expr, rhs: &Expr) {
        let l = self.operand(lhs);
        let (eval, short) = (self.new_block(), self.new_block());
        let join = self.new_block();
        let (then, else_) = if op == ast::BinOp::And {
            (eval, short)
        } else {
            (short, eval)
        };
        self.terminate(Terminator::If { cond: l, then, else_ });
        self.switch_to(short);
        self.assign(
            dest.clone(),
            Rvalue::Use(Operand::Const(Const::Bool(op == ast::BinOp::Or))),
        );
        self.goto(join);
        self.switch_to(eval);
        self.push_scope(ScopeKind::Stmt);
        self.expr_into(dest, rhs);
        self.pop_scope();
        self.goto(join);
        self.switch_to(join);
    }

    /// `Checked(op, l, r)` with its assert, giving the result.
    pub(super) fn checked(&mut self, op: BinOp, l: Operand, r: Operand, ty: Ty) -> Rvalue {
        let t = self.temp(Ty::Tuple(vec![ty, Ty::Bool]));
        self.assign(Place::local(t), Rvalue::Checked(op, l, r));
        let failed = Operand::Copy(Place::local(t).field(1));
        let next = self.new_block();
        let unwind = self.unwind();
        self.terminate(Terminator::Assert {
            cond: failed,
            expected: false,
            fault: RuntimeFault::Arithmetic,
            next,
            unwind,
        });
        self.switch_to(next);
        Rvalue::Use(Operand::Copy(Place::local(t).field(0)))
    }

    pub(super) fn compare(
        &mut self,
        op: ast::BinOp,
        l: Operand,
        lt: &SrcTy,
        r: Operand,
        rt: &SrcTy,
    ) -> Rvalue {
        let (la, ra) = (self.cx.ty(lt), self.cx.ty(rt));
        let r = if la == ra { r } else { self.convert(r, &ra, &la) };
        Rvalue::Binary(binop(op), l, r)
    }

    /// Converts between two numeric representations.
    fn convert(&mut self, x: Operand, from: &Ty, to: &Ty) -> Operand {
        if from == to {
            return x;
        }
        let t = self.temp(to.clone());
        self.assign(Place::local(t), Rvalue::Cast(x, to.clone()));
        Operand::Copy(Place::local(t))
    }

    /// Arithmetic: checked for integers (including `Duration` and
    /// `Instant`, which are nanoseconds), plain for floats. Mixing
    /// durations with floats works in `f64` seconds, and a `Duration`
    /// result rounds to the nearest nanosecond (SPEC 5.3), raising
    /// `ArithmeticFault` if it doesn't fit.
    pub(super) fn arith(
        &mut self,
        op: ast::BinOp,
        l: Operand,
        lt: &SrcTy,
        r: Operand,
        rt: &SrcTy,
        out: &SrcTy,
    ) -> Rvalue {
        let (la, ra, oa) = (self.cx.ty(lt), self.cx.ty(rt), self.cx.ty(out));
        let op = binop(op);
        let all_int = matches!((&la, &ra, &oa), (Ty::Int(_), Ty::Int(_), Ty::Int(_)));
        if matches!(op, BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor) {
            return Rvalue::Binary(op, l, r);
        }
        if all_int {
            return self.checked(op, l, r, oa);
        }
        let duration = |t: &SrcTy| matches!(t, SrcTy::Quantity(QuantityKind::Duration));
        if !(duration(lt) || duration(rt) || duration(out)) {
            let Ty::Float(f) = oa else {
                return Rvalue::Binary(op, l, r);
            };
            let l = self.convert(l, &la, &oa);
            let r = self.convert(r, &ra, &oa);
            let _ = f;
            return Rvalue::Binary(op, l, r);
        }
        let f64t = Ty::Float(FloatTy::F64);
        let l = self.seconds(l, lt, &la);
        let r = self.seconds(r, rt, &ra);
        let v = self.temp(f64t.clone());
        self.assign(Place::local(v), Rvalue::Binary(op, l, r));
        if duration(out) {
            let ns = self.temp(f64t);
            self.assign(
                Place::local(ns),
                Rvalue::Binary(
                    BinOp::Mul,
                    Operand::Copy(Place::local(v)),
                    Operand::Const(Const::Float(1e9, FloatTy::F64)),
                ),
            );
            // Out of `Int64`'s range, or not a number (a division by
            // zero), is an overflow, as for integer durations.
            for (op, bound) in [(BinOp::Ge, i64::MIN as f64), (BinOp::Lt, -(i64::MIN as f64))] {
                let ok = self.temp(Ty::Bool);
                self.assign(
                    Place::local(ok),
                    Rvalue::Binary(
                        op,
                        Operand::Copy(Place::local(ns)),
                        Operand::Const(Const::Float(bound, FloatTy::F64)),
                    ),
                );
                let next = self.new_block();
                let unwind = self.unwind();
                self.terminate(Terminator::Assert {
                    cond: Operand::Copy(Place::local(ok)),
                    expected: true,
                    fault: RuntimeFault::Arithmetic,
                    next,
                    unwind,
                });
                self.switch_to(next);
            }
            Rvalue::FloatToInt(Rounding::Round, Operand::Copy(Place::local(ns)), IntTy::I64)
        } else {
            Rvalue::Cast(Operand::Copy(Place::local(v)), oa)
        }
    }

    /// A number as `f64`; a `Duration` in seconds.
    fn seconds(&mut self, x: Operand, src: &SrcTy, ty: &Ty) -> Operand {
        let f64t = Ty::Float(FloatTy::F64);
        let x = self.convert(x, ty, &f64t);
        if !matches!(src, SrcTy::Quantity(QuantityKind::Duration)) {
            return x;
        }
        let t = self.temp(f64t);
        self.assign(
            Place::local(t),
            Rvalue::Binary(BinOp::Mul, x, Operand::Const(Const::Float(1e-9, FloatTy::F64))),
        );
        Operand::Copy(Place::local(t))
    }
}

pub(super) fn binop(op: ast::BinOp) -> BinOp {
    match op {
        ast::BinOp::Mul => BinOp::Mul,
        ast::BinOp::Div => BinOp::Div,
        ast::BinOp::Rem => BinOp::Rem,
        ast::BinOp::Add => BinOp::Add,
        ast::BinOp::Sub => BinOp::Sub,
        ast::BinOp::Shl => BinOp::Shl,
        ast::BinOp::Shr => BinOp::Shr,
        ast::BinOp::BitAnd => BinOp::BitAnd,
        ast::BinOp::BitXor => BinOp::BitXor,
        ast::BinOp::BitOr => BinOp::BitOr,
        ast::BinOp::Eq => BinOp::Eq,
        ast::BinOp::Ne => BinOp::Ne,
        ast::BinOp::Lt => BinOp::Lt,
        ast::BinOp::Le => BinOp::Le,
        ast::BinOp::Gt => BinOp::Gt,
        // `and` and `or` short-circuit and never get here.
        ast::BinOp::Ge | ast::BinOp::And | ast::BinOp::Or => BinOp::Ge,
    }
}

/// A quantity in its base unit, as represented.
pub(super) fn quantity(v: f64, k: QuantityKind) -> Const {
    match k {
        QuantityKind::Duration => Const::Int((v * 1e9).round() as i128, IntTy::I64),
        _ => Const::Float(v, FloatTy::F32),
    }
}

/// A constant's value in the type it's used at.
pub(super) fn value(v: &Value, ty: &Ty) -> Option<Const> {
    Some(match (v, ty) {
        (Value::Int(i), Ty::Int(t)) => Const::Int(*i, *t),
        (Value::Int(i), Ty::Float(f)) => Const::Float(*i as f64, *f),
        (Value::Float(x), Ty::Float(f)) => Const::Float(*x, *f),
        (Value::Bool(b), _) => Const::Bool(*b),
        (Value::Char(c), _) => Const::Char(*c),
        (Value::Str(s), _) => Const::Str(s.clone()),
        (Value::Quantity(x, k), _) => quantity(*x, *k),
        _ => return None,
    })
}
