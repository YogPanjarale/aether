//! Memory budgets (SPEC.md 10.1) and `aether report memory` (SPEC 12.4).
//!
//! Static memory is every channel buffer (N × size(T) + 16 bytes) and every
//! task's `state`, laid out as a struct. Pool memory is every pool's slots
//! and its free-slot bitmap (N × size(T) + 8 × ceil(N / 64) bytes).
//!
//! Stack sizes come from the backend, after code generation: each task's
//! deepest call path, summed over the system's tasks (`E0501`).

use aether_diag::Diagnostic;
use aether_resolve::{FileId, LocalId, Program, Resolution};
use aether_syntax::Span;
use aether_syntax::ast::{Item, ItemKind, SystemMember};
use aether_types::{Ty, Types};

use crate::layout::{Layouts, bytes, table};

struct PoolRow {
    name: String,
    slots: u64,
    slot: u64,
    bitmap: u64,
    at: Span,
}

impl PoolRow {
    fn total(&self) -> u64 {
        self.slots * self.slot + self.bitmap
    }
}

/// The static row of an async task's frame.
const FRAME: &str = "async frame";

struct StaticRow {
    /// `channel`, `task state` or `async frame`.
    kind: &'static str,
    name: String,
    size: u64,
    at: Span,
}

struct StackRow {
    task: String,
    size: u64,
    at: Span,
}

/// One system's memory.
pub(crate) struct Memory {
    pub(crate) system: String,
    profile: aether_types::attrs::Profile,
    file: FileId,
    pools: Vec<PoolRow>,
    /// Each heap: its name, its limit in bytes and its `exhausted` policy.
    heaps: Vec<(String, u64, &'static str)>,
    statics: Vec<StaticRow>,
    /// Every task, for the stack table.
    tasks: Vec<(String, Span)>,
    /// Each task's stack, once the backend has measured them.
    stacks: Option<Vec<StackRow>>,
    stack_budget: Option<u64>,
    pool_budget: Option<u64>,
    static_budget: Option<u64>,
    /// The `@budget` attribute, for the secondary label.
    budget_at: Option<Span>,
}

fn local_at(res: &Resolution, file: FileId, span: Span) -> Option<LocalId> {
    res.locals
        .iter()
        .position(|l| l.file == file && l.span == span)
        .map(|i| LocalId(i as u32))
}

pub(crate) fn systems(program: &Program, res: &Resolution, types: &Types) -> Vec<Memory> {
    let layouts = Layouts::new(types);
    let mut out = Vec::new();
    for (f, file) in program.files.iter().enumerate() {
        let fid = FileId(f as u32);
        for item in &file.ast.items {
            if let ItemKind::System { name, members } = &item.kind {
                out.push(system(
                    res, types, &layouts, fid, item, &name.name, name.span, members,
                ));
            }
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn system(
    res: &Resolution,
    types: &Types,
    layouts: &Layouts,
    file: FileId,
    item: &Item,
    name: &str,
    name_span: Span,
    members: &[SystemMember],
) -> Memory {
    let ty = |span: Span| local_at(res, file, span).and_then(|l| types.locals.get(&l));
    let mut pools = Vec::new();
    let mut heaps = Vec::new();
    let mut statics = Vec::new();
    let tasks = members
        .iter()
        .filter_map(|m| match m {
            SystemMember::Task(t) => Some((t.name.name.clone(), t.name.span)),
            _ => None,
        })
        .collect();
    for m in members {
        match m {
            SystemMember::Channel { name, .. } => {
                if let Some(Ty::Channel { elem, capacity, .. }) = ty(name.span)
                    && let (Some(e), Some(n)) = (layouts.of(elem), layouts.constant(capacity))
                {
                    statics.push(StaticRow {
                        kind: "channel",
                        name: name.name.clone(),
                        size: n * e.size + 16,
                        at: name.span,
                    });
                }
            }
            SystemMember::Pool { name, .. } => {
                if let Some(Ty::Pool(elem, n)) = ty(name.span)
                    && let (Some(e), Some(n)) = (layouts.of(elem), layouts.constant(n))
                {
                    pools.push(PoolRow {
                        name: name.name.clone(),
                        slots: n,
                        slot: e.size,
                        bitmap: 8 * n.div_ceil(64),
                        at: name.span,
                    });
                }
            }
            SystemMember::Heap { name, .. } => {
                if let Some(Ty::Heap { exhausted, .. }) = ty(name.span)
                    && let Some(&limit) = types.consts.heaps.get(&(file, name.span.lo))
                {
                    heaps.push((name.name.clone(), limit, exhausted.name()));
                }
            }
            SystemMember::Task(task) if !task.state.is_empty() => {
                // A task's state is laid out like a struct of its names.
                let state: Option<Vec<Ty>> = task.state.iter().map(|s| ty(s.name.span).cloned()).collect();
                if let Some(size) = state.and_then(|ts| layouts.of(&Ty::Tuple(ts))).map(|l| l.size) {
                    statics.push(StaticRow {
                        kind: "task state",
                        name: task.name.name.clone(),
                        size,
                        at: task.name.span,
                    });
                }
            }
            _ => {}
        }
    }
    let budget = res
        .def_at(file, name_span)
        .and_then(|d| types.consts.budgets.get(&d));
    Memory {
        system: name.to_string(),
        profile: aether_types::attrs::Profile::of(&item.attrs),
        file,
        pools,
        heaps,
        statics,
        tasks,
        stacks: None,
        stack_budget: budget.and_then(|b| b.stack),
        pool_budget: budget.and_then(|b| b.pool),
        static_budget: budget.and_then(|b| b.static_),
        budget_at: item
            .attrs
            .iter()
            .find(|a| a.name.name == "budget")
            .map(|a| a.span),
    }
}

impl Memory {
    /// Fills in the stack table from `(system, task, bytes)` triples.
    pub(crate) fn with_stacks(mut self, stacks: &[(String, String, u64)]) -> Memory {
        let rows = self
            .tasks
            .iter()
            .filter_map(|(task, at)| {
                let (_, _, size) = stacks.iter().find(|(s, t, _)| *s == self.system && t == task)?;
                Some(StackRow {
                    task: task.clone(),
                    size: *size,
                    at: *at,
                })
            })
            .collect();
        self.stacks = Some(rows);
        self
    }

    fn stack_total(&self) -> u64 {
        self.stacks.iter().flatten().map(|s| s.size).sum()
    }

    fn stack_rows(&self, header: bool) -> Vec<Vec<String>> {
        let mut rows = Vec::new();
        if header {
            rows.push(["stack", "size"].map(String::from).to_vec());
        }
        for s in self.stacks.iter().flatten() {
            rows.push(vec![s.task.clone(), bytes(s.size)]);
        }
        rows
    }

    fn pool_total(&self) -> u64 {
        self.pools.iter().map(PoolRow::total).sum()
    }

    fn static_total(&self) -> u64 {
        self.statics.iter().map(|s| s.size).sum()
    }

    fn pool_rows(&self, header: bool) -> Vec<Vec<String>> {
        let mut rows = Vec::new();
        if header {
            rows.push(
                ["pools", "slots", "slot size", "bitmap", "total"]
                    .map(String::from)
                    .to_vec(),
            );
        }
        for p in &self.pools {
            rows.push(vec![
                p.name.clone(),
                p.slots.to_string(),
                bytes(p.slot),
                bytes(p.bitmap),
                bytes(p.total()),
            ]);
        }
        rows
    }

    fn static_rows(&self, header: bool) -> Vec<Vec<String>> {
        let mut rows = Vec::new();
        if header {
            rows.push(["static", "item", "size"].map(String::from).to_vec());
        }
        for s in &self.statics {
            rows.push(vec![s.kind.to_string(), s.name.clone(), bytes(s.size)]);
        }
        rows
    }

    /// The report for this system (SPEC 12.4).
    pub(crate) fn report(&self) -> String {
        let of = |total: u64, budget: Option<u64>| match budget {
            Some(b) => format!("{} of {}", bytes(total), bytes(b)),
            None => bytes(total),
        };
        let mut out = format!(
            "Memory report · system {} · profile {}\n",
            self.system,
            self.profile.name()
        );
        match &self.stacks {
            None => out.push_str("\n  stack: computed by `aether build` from the compiled code\n"),
            Some(rows) if rows.is_empty() => {}
            Some(_) => {
                let mut rows = self.stack_rows(true);
                rows.push(vec!["total".into(), of(self.stack_total(), self.stack_budget)]);
                out.push('\n');
                out.push_str(&table(&rows, 2));
                out.push_str(
                    "  (debug build, compiled Aether code only; the runtime's own frames aren't counted)\n",
                );
            }
        }
        if !self.pools.is_empty() {
            let mut rows = self.pool_rows(true);
            rows.push(vec![
                "total".into(),
                String::new(),
                String::new(),
                String::new(),
                of(self.pool_total(), self.pool_budget),
            ]);
            out.push('\n');
            out.push_str(&table(&rows, 2));
        }
        if !self.heaps.is_empty() {
            let mut rows = vec![["heaps", "limit", "when full"].map(String::from).to_vec()];
            for (name, limit, exhausted) in &self.heaps {
                rows.push(vec![
                    name.clone(),
                    bytes(*limit),
                    format!("exhausted = {exhausted}"),
                ]);
            }
            out.push('\n');
            out.push_str(&table(&rows, 2));
            out.push_str("  (heaps aren't analysed for a worst case: their size depends on the data)\n");
        }
        if !self.statics.is_empty() {
            let mut rows = self.static_rows(true);
            rows.push(vec![
                "total".into(),
                String::new(),
                of(self.static_total(), self.static_budget),
            ]);
            out.push('\n');
            out.push_str(&table(&rows, 2));
        }
        out
    }

    /// What only compiled code can show: `E0501`, the stack over its
    /// budget, and `E0505` when async frames were counted (without them,
    /// `aether check` has already reported it).
    pub(crate) fn check_measured(&self, program: &Program) -> Vec<Diagnostic> {
        let frames = self.statics.iter().any(|s| s.kind == FRAME);
        let mut diags = self.check(program);
        diags.retain(|d| d.code == Some("E0501") || (frames && d.code == Some("E0505")));
        diags
    }

    /// Adds each async task's frame, measured by a backend, to the static
    /// memory.
    pub(crate) fn with_frames(mut self, frames: &[(String, String, u64)]) -> Memory {
        for (task, at) in &self.tasks {
            if let Some((_, _, size)) = frames.iter().find(|(s, t, _)| *s == self.system && t == task) {
                self.statics.push(StaticRow {
                    kind: FRAME,
                    name: task.clone(),
                    size: *size,
                    at: *at,
                });
            }
        }
        self
    }

    /// `E0501`, `E0502` and `E0505`: stack (once measured), pool or static
    /// memory over its budget.
    pub(crate) fn check(&self, program: &Program) -> Vec<Diagnostic> {
        let source = &program.file(self.file).source;
        let mut diags = Vec::new();
        let mut over = |code: &'static str,
                        what: &str,
                        total: u64,
                        budget: Option<u64>,
                        largest: Option<(Span, String, u64)>,
                        rows: Vec<Vec<String>>,
                        help: &str| {
            let (Some(budget), Some((at, name, size))) = (budget, largest) else {
                return;
            };
            if total <= budget {
                return;
            }
            let d = Diagnostic::error(format!(
                "{what} memory of system `{}` exceeds its budget",
                self.system
            ))
            .with_code(code);
            let mut d = source.primary(d, at, format!("`{name}` is the largest part: {}", bytes(size)));
            if let Some(b) = self.budget_at {
                d = source.secondary(d, b, format!("budget: {} {what}", bytes(budget)));
            }
            let listed = table(&rows, 2);
            // Rounded sizes can print the same; then give exact bytes.
            let (t, b) = match (bytes(total), bytes(budget)) {
                (t, b) if t == b => (format!("{total} B"), format!("{budget} B")),
                pair => pair,
            };
            diags.push(
                d.note(format!(
                    "{what} memory is {t}, over the budget of {b}:\n{}",
                    listed.trim_end()
                ))
                .help(help),
            );
        };
        over(
            "E0501",
            "stack",
            self.stack_total(),
            self.stack_budget,
            self.stacks
                .iter()
                .flatten()
                .rev()
                .max_by_key(|s| s.size)
                .map(|s| (s.at, s.task.clone(), s.size)),
            self.stack_rows(false),
            "make the deepest task's locals smaller or its calls shallower, or raise `stack` in `@budget`",
        );
        over(
            "E0502",
            "pool",
            self.pool_total(),
            self.pool_budget,
            self.pools
                .iter()
                .rev()
                .max_by_key(|p| p.total())
                .map(|p| (p.at, p.name.clone(), p.total())),
            self.pool_rows(false)
                .into_iter()
                .map(|r| vec![r[0].clone(), r[4].clone()])
                .collect(),
            "use fewer or smaller slots, or raise `pool` in `@budget`",
        );
        over(
            "E0505",
            "static",
            self.static_total(),
            self.static_budget,
            self.statics
                .iter()
                .rev()
                .max_by_key(|s| s.size)
                .map(|s| (s.at, s.name.clone(), s.size)),
            self.static_rows(false),
            "reduce a channel's capacity or a task's state, or raise `static` in `@budget`",
        );
        diags
    }
}
