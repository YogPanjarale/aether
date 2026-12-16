//! Walking the expressions, statements and patterns of a body.
//!
//! Implement the `visit_*` methods you need and call the matching `walk_*`
//! function inside them to keep going into children. The defaults visit
//! everything.

use crate::ast::*;

pub trait Visitor {
    fn visit_block(&mut self, b: &Block) {
        walk_block(self, b);
    }
    fn visit_stmt(&mut self, s: &Stmt) {
        walk_stmt(self, s);
    }
    fn visit_expr(&mut self, e: &Expr) {
        walk_expr(self, e);
    }
    fn visit_pat(&mut self, p: &Pat) {
        walk_pat(self, p);
    }
    fn visit_type(&mut self, _t: &Type) {}
}

pub fn walk_block<V: Visitor + ?Sized>(v: &mut V, b: &Block) {
    for s in &b.stmts {
        v.visit_stmt(s);
    }
}

pub fn walk_stmt<V: Visitor + ?Sized>(v: &mut V, s: &Stmt) {
    match &s.kind {
        StmtKind::Let {
            pat,
            ty,
            value,
            else_,
            ..
        } => {
            v.visit_pat(pat);
            if let Some(t) = ty {
                v.visit_type(t);
            }
            v.visit_expr(value);
            if let Some(b) = else_ {
                v.visit_block(b);
            }
        }
        StmtKind::Assign { target, value, .. } => {
            v.visit_expr(target);
            v.visit_expr(value);
        }
        StmtKind::Expr(e) => v.visit_expr(e),
        StmtKind::Error => {}
    }
}

fn walk_cond<V: Visitor + ?Sized>(v: &mut V, c: &Cond) {
    match c {
        Cond::Expr(e) => v.visit_expr(e),
        Cond::Let { pat, value } => {
            v.visit_pat(pat);
            v.visit_expr(value);
        }
    }
}

pub fn walk_expr<V: Visitor + ?Sized>(v: &mut V, e: &Expr) {
    match &e.kind {
        ExprKind::Number(_)
        | ExprKind::Quantity(..)
        | ExprKind::Str(_)
        | ExprKind::Bytes(_)
        | ExprKind::Char(_)
        | ExprKind::Bool(_)
        | ExprKind::Name(_)
        | ExprKind::SelfValue
        | ExprKind::Variant(_)
        | ExprKind::Continue
        | ExprKind::Error => {}
        ExprKind::Field { base, .. } => v.visit_expr(base),
        ExprKind::Call { callee, args } => {
            v.visit_expr(callee);
            args.iter().for_each(|a| v.visit_expr(&a.value));
        }
        ExprKind::MethodCall { receiver, args, .. } => {
            v.visit_expr(receiver);
            args.iter().for_each(|a| v.visit_expr(&a.value));
        }
        ExprKind::Await(e) => v.visit_expr(e),
        ExprKind::Index { base, index } => {
            v.visit_expr(base);
            v.visit_expr(index);
        }
        ExprKind::Range { lo, hi, .. } => {
            lo.iter().chain(hi).for_each(|x| v.visit_expr(x));
        }
        ExprKind::Unary { expr, .. }
        | ExprKind::Borrow { expr, .. }
        | ExprKind::Try(expr)
        | ExprKind::Paren(expr)
        | ExprKind::Raise(expr) => v.visit_expr(expr),
        ExprKind::Binary { lhs, rhs, .. } => {
            v.visit_expr(lhs);
            v.visit_expr(rhs);
        }
        ExprKind::Cast { expr, ty } => {
            v.visit_expr(expr);
            v.visit_type(ty);
        }
        ExprKind::Struct { ty, fields } => {
            v.visit_expr(ty);
            fields
                .iter()
                .filter_map(|f| f.value.as_ref())
                .for_each(|x| v.visit_expr(x));
        }
        ExprKind::Array(items) | ExprKind::Tuple(items) => items.iter().for_each(|x| v.visit_expr(x)),
        ExprKind::ArrayRepeat { value, count } => {
            v.visit_expr(value);
            v.visit_expr(count);
        }
        ExprKind::Block(b) | ExprKind::Loop(b) => v.visit_block(b),
        ExprKind::If { cond, then, else_ } => {
            walk_cond(v, cond);
            v.visit_block(then);
            if let Some(x) = else_ {
                v.visit_expr(x);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            v.visit_expr(scrutinee);
            for arm in arms {
                v.visit_pat(&arm.pat);
                if let Some(g) = &arm.guard {
                    v.visit_expr(g);
                }
                v.visit_expr(&arm.body);
            }
        }
        ExprKind::For { pat, iter, body, .. } => {
            v.visit_pat(pat);
            v.visit_expr(iter);
            v.visit_block(body);
        }
        ExprKind::Par(b) => v.visit_block(b),
        ExprKind::Closure(c) => {
            for p in &c.params {
                if let Some(t) = &p.ty {
                    v.visit_type(t);
                }
            }
            if let Some(t) = &c.ret {
                v.visit_type(t);
            }
            v.visit_expr(&c.body);
        }
        ExprKind::While { cond, bound, body } => {
            walk_cond(v, cond);
            if let Some(b) = bound {
                v.visit_expr(b);
            }
            v.visit_block(body);
        }
        ExprKind::Break(x) | ExprKind::Return(x) => {
            if let Some(x) = x {
                v.visit_expr(x);
            }
        }
    }
}

pub fn walk_pat<V: Visitor + ?Sized>(v: &mut V, p: &Pat) {
    match &p.kind {
        PatKind::Wild | PatKind::Ident { .. } | PatKind::Error => {}
        PatKind::Literal(e) => v.visit_expr(e),
        PatKind::Range { lo, hi, .. } => {
            v.visit_expr(lo);
            v.visit_expr(hi);
        }
        PatKind::Variant { args, .. } => {
            args.iter().flatten().for_each(|x| v.visit_pat(x));
        }
        PatKind::Struct { fields, .. } => {
            fields
                .iter()
                .filter_map(|f| f.pat.as_ref())
                .for_each(|x| v.visit_pat(x));
        }
        PatKind::Tuple(ps) | PatKind::Or(ps) => ps.iter().for_each(|x| v.visit_pat(x)),
    }
}
