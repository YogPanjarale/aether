//! Loading a program's modules and resolving its names.
//!
//! [`load`] reads the entry file and every module it imports (SPEC.md 1 and
//! 3.1). [`resolve`] decides what every name refers to (SPEC.md 3.1, 6 and
//! 7) and returns a [`Resolution`], a table from each name's span to its
//! meaning, for the type checker.

pub mod builtins;
pub mod dump;
pub mod program;
pub mod resolve;

pub use program::{FileId, FileSystem, MemoryFs, ModuleId, Program, RealFs, load};
pub use resolve::{
    AssocParam, Def, DefId, DefKind, Impl, Local, LocalId, LocalKind, Res, Resolution, resolve,
};

use aether_diag::Diagnostic;
use aether_syntax::SourceFile;

/// Loads and resolves a program. Resolution runs only if every file parsed
/// without errors, so its errors never repeat a syntax error. Failed imports
/// don't stop it: their names resolve to [`Res::Error`] and stay quiet.
pub fn check(entry: SourceFile, fs: &dyn FileSystem) -> (Program, Option<Resolution>, Vec<Diagnostic>) {
    let (program, mut diags) = load(entry, fs);
    if diags.iter().any(|d| d.code != Some("E0112")) {
        sort(&program, &mut diags);
        return (program, None, diags);
    }
    let (res, more) = resolve(&program);
    diags.extend(more);
    sort(&program, &mut diags);
    (program, Some(res), diags)
}

/// Orders diagnostics by file (in load order), then position (SPEC 12.1
/// rule 6).
pub fn sort(program: &Program, diags: &mut [Diagnostic]) {
    diags.sort_by_key(|d| {
        let file = d.file.as_deref().map_or(usize::MAX, |f| program.file_order(f));
        (file, d.main_label().map(|l| (l.line, l.column)))
    });
}
