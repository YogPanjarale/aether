//! Types (SPEC.md sections 4 and 5).
//!
//! [`ty`] is the representation. [`lower`] turns every written type in a
//! program into it and collects each item's signature; the type checker
//! (sittings 13–19) works from these. [`consts`] evaluates every constant
//! and puts the values into the types.

pub mod consts;
pub mod dump;
pub mod lower;
pub mod ty;

pub use consts::{Value, evaluate};
pub use lower::{FnSig, ItemSig, Types, collect};
pub use ty::{Const, FloatTy, IntTy, Overflow, Ty};
