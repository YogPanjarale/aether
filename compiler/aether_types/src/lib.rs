//! Types (SPEC.md sections 4 and 5).
//!
//! [`ty`] is the representation. [`lower`] turns every written type in a
//! program into it and collects each item's signature; the type checker
//! (sittings 13–19) works from these. [`consts`] evaluates every constant
//! and puts the values into the types.

pub mod attrs;
pub mod check;
pub mod consts;
pub mod dump;
pub mod exhaust;
pub mod format;
pub mod lower;
pub mod ops;
pub mod traits;
pub mod ty;

pub use check::check;

use aether_diag::Diagnostic;
use aether_resolve::{Program, Resolution};

/// Runs every stage of this crate: lowering written types, then (if that
/// found no errors) constant evaluation and checking bodies.
pub fn analyse(program: &Program, res: &Resolution) -> (Types, Vec<Diagnostic>) {
    let (mut types, mut errors) = collect(program, res);
    // Attribute mistakes don't stop the later stages.
    let lowered = errors.is_empty();
    errors.extend(attrs::check_attributes(program));
    types.derives = attrs::derives(program, res);
    errors.extend(attrs::check_derives(program, res, &types));
    if lowered {
        errors.extend(evaluate(program, res, &mut types));
        errors.extend(traits::check_impls(program, res, &types));
        errors.extend(check(program, res, &mut types));
    }
    (types, errors)
}
pub use consts::{Value, evaluate};
pub use lower::{Bound, FnSig, ItemSig, Types, collect};
/// A variable a closure uses from around it (SPEC F.9).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Capture {
    Local(aether_resolve::LocalId),
    SelfValue,
}

/// The variables the closure at `span`, with body `body`, uses from around
/// it, in order of first use: locals declared outside it (channels, pools
/// and heaps aren't variables), and `self`.
pub fn closure_captures(
    res: &Resolution,
    file: aether_resolve::FileId,
    span: aether_syntax::Span,
    body: &aether_syntax::ast::Expr,
) -> Vec<Capture> {
    use aether_resolve::{LocalKind, Res};
    use aether_syntax::ast::{Expr, ExprKind};
    use aether_syntax::visit::{self, Visitor};
    struct SelfUse(bool);
    impl Visitor for SelfUse {
        fn visit_expr(&mut self, e: &Expr) {
            if matches!(e.kind, ExprKind::SelfValue) {
                self.0 = true;
            }
            visit::walk_expr(self, e);
        }
    }
    let mut found = Vec::new();
    for (at, r) in res.names_in(file, body.span) {
        let c = match r {
            Res::Local(l) => {
                let local = res.local(l);
                let inside = local.file == file && local.span.lo >= span.lo && local.span.hi <= span.hi;
                let value = matches!(
                    local.kind,
                    LocalKind::Binding { .. } | LocalKind::Param | LocalKind::Owns | LocalKind::State
                );
                if inside || !value || at == local.span {
                    continue;
                }
                Capture::Local(l)
            }
            Res::SelfValue => Capture::SelfValue,
            _ => continue,
        };
        if !found.contains(&c) {
            found.push(c);
        }
    }
    let mut s = SelfUse(false);
    s.visit_expr(body);
    if s.0 && !found.contains(&Capture::SelfValue) {
        found.push(Capture::SelfValue);
    }
    found
}

pub use ty::{Const, Exhausted, FloatTy, IntTy, Overflow, Ty, VarKind};
