//! The checks that run after type checking, on programs with no type
//! errors (SPEC.md sections 8 to 10). They read the AST together with the
//! types the checker recorded for every expression and binding.
//!
//! Sitting 19 added moves (SPEC 9.1), sitting 20 lexical borrows (SPEC
//! 9.2) and sitting 21 peripheral ownership (SPEC 9.3); effects, real-time
//! rules, budgets and the schedule follow
//! (see `sessions/19-moves.md`).

use aether_diag::Diagnostic;
use aether_resolve::{DefId, DefKind, FileId, Program, Resolution};
use aether_syntax::ast::{ItemKind, SystemMember};
use aether_types::Types;

mod assumptions;
mod effects;
pub mod layout;
mod memory;
mod moves;
mod owns;
mod schedule;
mod slots;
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

/// `aether report memory`: one report per system, separated by blank
/// lines (SPEC 12.4). Only meaningful when `check` found no errors.
///
/// `stacks` gives each task's stack as `(system, task, bytes)`, measured by
/// a backend; without them the report says where they come from. `frames`
/// gives each async task's frame the same way, as static memory.
pub fn memory_report(
    program: &Program,
    res: &Resolution,
    types: &Types,
    stacks: Option<&[(String, String, u64)]>,
    frames: &[(String, String, u64)],
) -> String {
    let reports: Vec<String> = memory::systems(program, res, types)
        .into_iter()
        .map(|m| match stacks {
            Some(s) => m.with_stacks(s),
            None => m,
        })
        .map(|m| m.with_frames(frames))
        .map(|m| m.report())
        .collect();
    reports.join("\n")
}

/// `E0501`: a system whose tasks' stacks add up to more than its
/// `@budget(stack = …)`. Runs after code generation, with the stacks a
/// backend measured.
///
/// With async tasks' `frames`, also `E0505`: static memory over its
/// budget once the frames are counted.
pub fn stack_check(
    program: &Program,
    res: &Resolution,
    types: &Types,
    stacks: &[(String, String, u64)],
    frames: &[(String, String, u64)],
) -> Vec<Diagnostic> {
    memory::systems(program, res, types)
        .into_iter()
        .flat_map(|m| m.with_stacks(stacks).with_frames(frames).check_measured(program))
        .collect()
}

/// A task's measured time, from a `timing` line (SPEC 11.1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Timing {
    /// The system, which may be qualified (`main.Obc`).
    pub system: String,
    pub task: String,
    /// Activations finished.
    pub activations: u64,
    /// The longest one's time on the processor, in nanoseconds.
    pub longest: i64,
    /// The same without the time spent blocked, which is what `@wcet`
    /// declares. The simulator gives it; the board doesn't.
    pub own: Option<i64>,
}

/// `aether report schedule`: one report per system, separated by blank
/// lines (SPEC 12.3). Only meaningful when `check` found no errors.
/// `measured` is the times from the simulator's `--timing` or from the
/// board, if there are any: tasks without `@wcet` use them as an estimate,
/// and a declared `@wcet` is compared with them.
pub fn schedule_report(
    program: &Program,
    res: &Resolution,
    types: &Types,
    measured: Option<(&[Timing], Measured)>,
) -> String {
    let s = schedule::analyse(program, res, types);
    match measured {
        Some((m, on)) => s.with_estimates(m, on).report(program),
        None => s.report(program),
    }
}

/// Warnings for a program [`check`] found no errors in: what wasn't
/// checked, where the author may think it was.
pub fn warnings(program: &Program, res: &Resolution, types: &Types) -> Vec<Diagnostic> {
    schedule::analyse(program, res, types).warnings(program)
}

pub use assumptions::assumptions_report;
pub use schedule::{ESTIMATE_RUN, Measured};

/// Runs every analysis and returns its errors.
pub fn check(program: &Program, res: &Resolution, types: &Types) -> Vec<Diagnostic> {
    let mut diags = storage::check(program, res, types);
    diags.extend(slots::check(program, res, types));
    diags.extend(effects::check(program, res, types));
    for m in memory::systems(program, res, types) {
        diags.extend(m.check(program));
    }
    diags.extend(schedule::analyse(program, res, types).check(program));
    for (i, def) in res.defs.iter().enumerate() {
        if !matches!(
            def.kind,
            DefKind::Fn | DefKind::Method { .. } | DefKind::TraitMethod { .. }
        ) {
            continue;
        }
        let Some(path) = def.item else { continue };
        let item = &program.file(path.file).ast.items[path.index];
        let item = match (&item.kind, path.member) {
            (ItemKind::Extend { items, .. } | ItemKind::Trait { items, .. }, Some(m)) => &items[m],
            _ => item,
        };
        // A trait's method is checked where it has a default body.
        if let ItemKind::Fn(decl) = &item.kind
            && decl.has_body
        {
            let id = DefId(i as u32);
            let bounds = match types.items.get(&id) {
                Some(aether_types::ItemSig::Fn(sig)) => sig.bounds.as_slice(),
                _ => &[],
            };
            diags.extend(moves::function(program, res, types, path.file, decl, bounds));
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
