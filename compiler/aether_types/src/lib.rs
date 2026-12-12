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
pub use ty::{Const, Exhausted, FloatTy, IntTy, Overflow, Ty, VarKind};
