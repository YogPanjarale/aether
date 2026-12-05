//! Types (SPEC.md sections 4 and 5).
//!
//! [`ty`] is the representation. [`lower`] turns every written type in a
//! program into it and collects each item's signature; the type checker
//! (sittings 13–19) works from these. [`consts`] evaluates every constant
//! and puts the values into the types.

pub mod check;
pub mod consts;
pub mod dump;
pub mod exhaust;
pub mod lower;
pub mod ops;
pub mod ty;

pub use check::check;

use aether_diag::Diagnostic;
use aether_resolve::{Program, Resolution};

/// Runs every stage of this crate: lowering written types, then (if that
/// found no errors) constant evaluation and checking bodies.
pub fn analyse(program: &Program, res: &Resolution) -> (Types, Vec<Diagnostic>) {
    let (mut types, mut errors) = collect(program, res);
    if errors.is_empty() {
        errors.extend(evaluate(program, res, &mut types));
        errors.extend(check(program, res, &mut types));
    }
    (types, errors)
}
pub use consts::{Value, evaluate};
pub use lower::{FnSig, ItemSig, Types, collect};
pub use ty::{Const, FloatTy, IntTy, Overflow, Ty, VarKind};
