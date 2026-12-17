//! Counters a `for` loop can't overflow.
//!
//! ```aether
//! var count: Size = 0
//! for k in 0..N {
//!     if sieve[k] {
//!         count += 1
//!     }
//! }
//! ```
//!
//! `count` starts at 0 and goes up by 1 at most once an iteration, so it
//! never passes the number of iterations, and a range of `Size` has fewer
//! elements than a `Size` can count. Its `+= 1` can't overflow, so it needs
//! no check. Without the check, LLVM can make the loop free of branches and
//! vectorise it, which the check prevents (SPEC 4.3).
//!
//! The rules, each needed for the proof:
//!
//! - the counter is declared `var c = 0` (or `var c: T = 0`) in the same
//!   block as the `for`, of an unsigned integer type, and nothing between
//!   the two mentions it;
//! - the `for` goes over a range, or over an array, slice or other
//!   collection, but not a `par for`, a channel's `drain` or an iterator
//!   chain, whose lengths aren't bounded the same way;
//! - in the body, the counter's only change is one `c += 1`, not inside a
//!   loop or closure of the body, and nothing borrows it with `&var`;
//! - the counter's type can count every iteration: at least as wide as the
//!   range's type, wider for `..=`, whose `0..=255` has 256 elements, and a
//!   `Size` or `UInt64` for a collection.

use aether_resolve::{FileId, LocalId, Res, Resolution};
use aether_syntax::ast::{AssignOp, Expr, ExprKind, PatKind, Stmt, StmtKind};
use aether_syntax::token::Number;
use aether_syntax::visit::{self, Visitor};
use aether_types::{IntTy, Ty as SrcTy};

use super::Fb;
use super::expr::strip;

impl Fb<'_, '_> {
    /// The counters of `stmts[at]`, if it's a `for` (see the module).
    pub(super) fn loop_counters(&self, stmts: &[Stmt], at: usize) -> Vec<LocalId> {
        let StmtKind::Expr(e) = &stmts[at].kind else {
            return Vec::new();
        };
        let ExprKind::For { iter, body, par, .. } = &strip(e).kind else {
            return Vec::new();
        };
        if *par {
            return Vec::new();
        }
        // What the counter's type must cover: the range's type and whether
        // it's inclusive; a collection is counted by a `Size`.
        let iter = strip(iter);
        let need = match &iter.kind {
            ExprKind::Range {
                lo: Some(lo),
                hi: Some(_),
                inclusive,
            } => match self.src(lo) {
                SrcTy::Int(t) => (t, *inclusive),
                _ => return Vec::new(),
            },
            ExprKind::Range { .. } => return Vec::new(),
            ExprKind::MethodCall { name, .. } if name.name == "drain" => return Vec::new(),
            _ => match self.src(iter) {
                SrcTy::Iter(_) => return Vec::new(),
                _ => (IntTy::Size, false),
            },
        };
        let mut found = Vec::new();
        for (j, s) in stmts[..at].iter().enumerate() {
            let StmtKind::Let {
                mutable: true,
                pat,
                value,
                else_: None,
                ..
            } = &s.kind
            else {
                continue;
            };
            let PatKind::Ident { name, .. } = &pat.kind else {
                continue;
            };
            let Some(Res::Local(l)) = self.cx.res.get(self.file, name.span) else {
                continue;
            };
            if !matches!(strip(value).kind, ExprKind::Number(Number::Int(0))) {
                continue;
            }
            let SrcTy::Int(t) = self.src(value) else {
                continue;
            };
            if !covers(t, need.0, need.1) {
                continue;
            }
            let between = &stmts[j + 1..at];
            if between.iter().any(|s| mentions(self.cx.res, self.file, l, s)) {
                continue;
            }
            let mut w = Writes {
                res: self.cx.res,
                file: self.file,
                local: l,
                depth: 0,
                ones: 0,
                other: false,
            };
            w.visit_block(body);
            if w.ones == 1 && !w.other {
                found.push(l);
            }
        }
        found
    }

    /// Whether `target += value` is an unchecked counter's step.
    pub(super) fn counter_step(&self, target: &Expr, value: &Expr) -> bool {
        !self.counters.is_empty()
            && matches!(strip(value).kind, ExprKind::Number(Number::Int(1)))
            && matches!(&strip(target).kind, ExprKind::Name(id)
                if matches!(self.cx.res.get(self.file, id.span), Some(Res::Local(l)) if self.counters.contains(&l)))
    }
}

/// Whether an unsigned `counter` can count every element of a range of
/// `range` (inclusive or not). `Size` is 32 to 64 bits, so it counts as
/// the narrower for a counter and the wider for a range, unless both are
/// `Size`.
fn covers(counter: IntTy, range: IntTy, inclusive: bool) -> bool {
    if counter.signed() {
        return false;
    }
    if counter == range && !inclusive {
        return true;
    }
    let low = if counter == IntTy::Size {
        32
    } else {
        counter.bytes() * 8
    };
    let high = if range == IntTy::Size {
        64
    } else {
        range.bytes() * 8
    };
    low > high || (!inclusive && low >= high)
}

/// Whether `s` uses local `l` at all.
fn mentions(res: &Resolution, file: FileId, l: LocalId, s: &Stmt) -> bool {
    struct Find<'r> {
        res: &'r Resolution,
        file: FileId,
        local: LocalId,
        found: bool,
    }
    impl Visitor for Find<'_> {
        fn visit_expr(&mut self, e: &Expr) {
            if let ExprKind::Name(id) = &e.kind
                && self.res.get(self.file, id.span) == Some(Res::Local(self.local))
            {
                self.found = true;
            }
            visit::walk_expr(self, e);
        }
    }
    let mut f = Find {
        res,
        file,
        local: l,
        found: false,
    };
    f.visit_stmt(s);
    f.found
}

/// The writes to a local in a loop body: how many `+= 1` at the body's own
/// level, and whether there's anything else (another write, a `+= 1` in a
/// nested loop or closure, or a `&var` borrow).
struct Writes<'r> {
    res: &'r Resolution,
    file: FileId,
    local: LocalId,
    /// How many loops and closures of the body the walk is in.
    depth: u32,
    ones: u32,
    other: bool,
}

impl Writes<'_> {
    fn is_local(&self, e: &Expr) -> bool {
        matches!(&strip(e).kind, ExprKind::Name(id) if self.res.get(self.file, id.span) == Some(Res::Local(self.local)))
    }
}

impl Visitor for Writes<'_> {
    fn visit_stmt(&mut self, s: &Stmt) {
        if let StmtKind::Assign { target, op, value } = &s.kind
            && self.is_local(target)
        {
            if *op == AssignOp::Add
                && self.depth == 0
                && matches!(strip(value).kind, ExprKind::Number(Number::Int(1)))
            {
                self.ones += 1;
            } else {
                self.other = true;
            }
        }
        visit::walk_stmt(self, s);
    }

    fn visit_expr(&mut self, e: &Expr) {
        if let ExprKind::Borrow { mutable: true, expr } = &e.kind
            && self.is_local(expr)
        {
            self.other = true;
        }
        let nested = matches!(
            e.kind,
            ExprKind::For { .. }
                | ExprKind::While { .. }
                | ExprKind::Loop(_)
                | ExprKind::Closure(_)
                | ExprKind::Par(_)
        );
        if nested {
            self.depth += 1;
        }
        visit::walk_expr(self, e);
        if nested {
            self.depth -= 1;
        }
    }
}
