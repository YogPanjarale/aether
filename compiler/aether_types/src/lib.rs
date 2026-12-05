//! Types (SPEC.md sections 4 and 5).
//!
//! [`ty`] is the representation. [`lower`] turns every written type in a
//! program into it and collects each item's signature; the type checker
//! (sittings 13–19) works from these.

pub mod dump;
pub mod lower;
pub mod ty;

pub use lower::{FnSig, ItemSig, Types, collect};
pub use ty::{Const, FloatTy, IntTy, Overflow, Ty};
