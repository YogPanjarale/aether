//! The checks that run after type checking, on programs with no type
//! errors (SPEC.md sections 8 to 10). They read the AST together with the
//! types the checker recorded for every expression and binding.
//!
//! Sitting 19 added moves (SPEC 9.1), sitting 20 lexical borrows (SPEC
//! 9.2) and sitting 21 peripheral ownership (SPEC 9.3); effects, real-time
//! rules, budgets and the schedule follow
//! (see `sessions/19-moves.md`).

use aether_diag::Diagnostic;
use aether_resolve::{DefKind, FileId, Program, Resolution};
use aether_syntax::ast::{ItemKind, SystemMember};
use aether_types::Types;

mod effects;
mod moves;
mod owns;
mod storage;

/// Each task's total blocking bound in nanoseconds, or `None` when it has
/// no bound, by file and the start of the task's name (SPEC 8.2).
pub fn task_blocking(
    program: &Program,
    res: &Resolution,
    types: &Types,
) -> std::collections::HashMap<(FileId, u32), Option<i64>> {
    effects::task_blocking(program, res, types)
}

/// Runs every analysis and returns its errors.
pub fn check(program: &Program, res: &Resolution, types: &Types) -> Vec<Diagnostic> {
    let mut diags = storage::check(program, res, types);
    diags.extend(effects::check(program, res, types));
    for def in &res.defs {
        if !matches!(def.kind, DefKind::Fn | DefKind::Method { .. }) {
            continue;
        }
        let Some(path) = def.item else { continue };
        let item = &program.file(path.file).ast.items[path.index];
        let item = match (&item.kind, path.member) {
            (ItemKind::Extend { items, .. }, Some(m)) => &items[m],
            _ => item,
        };
        if let ItemKind::Fn(decl) = &item.kind {
            diags.extend(moves::function(program, res, types, path.file, decl));
        }
    }
    for (f, file) in program.files.iter().enumerate() {
        for item in &file.ast.items {
            if let ItemKind::System { members, .. } = &item.kind {
                diags.extend(owns::system(program, res, types, FileId(f as u32), members));
                for m in members {
                    if let SystemMember::Task(task) = m {
                        diags.extend(moves::task(program, res, types, FileId(f as u32), task));
                    }
                }
            }
        }
    }
    diags
}
