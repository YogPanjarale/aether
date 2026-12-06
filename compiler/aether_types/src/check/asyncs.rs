//! `E0210`: an async function that awaits itself, directly or through
//! others. A call's frame lives in its caller's frame (SPEC D.4), so such
//! a function would need a frame inside its own frame.

use std::collections::HashMap;

use aether_diag::Diagnostic;
use aether_resolve::{DefId, DefKind, FileId, Program, Res, Resolution};
use aether_syntax::Span;
use aether_syntax::ast::*;
use aether_syntax::visit::{self, Visitor};

use crate::lower::{ItemSig, Types};

/// The async functions each async function awaits, with where.
type Graph = HashMap<DefId, Vec<(DefId, FileId, Span)>>;

pub fn cycles(program: &Program, res: &Resolution, types: &Types) -> Vec<Diagnostic> {
    let is_async = |d: DefId| matches!(types.items.get(&d), Some(ItemSig::Fn(s)) if s.is_async);
    let mut graph = Graph::new();
    for i in 0..res.defs.len() {
        let id = DefId(i as u32);
        let def = res.def(id);
        if !matches!(def.kind, DefKind::Fn | DefKind::Method { .. }) || !is_async(id) {
            continue;
        }
        let Some(path) = def.item else { continue };
        let item = &program.file(path.file).ast.items[path.index];
        let item = match (&item.kind, path.member) {
            (ItemKind::Extend { items, .. }, Some(m)) => &items[m],
            _ => item,
        };
        let ItemKind::Fn(decl) = &item.kind else { continue };
        let mut v = Awaits {
            res,
            types,
            file: path.file,
            found: Vec::new(),
        };
        v.visit_block(&decl.body);
        let callees = v.found.into_iter().filter(|(d, _)| is_async(*d));
        graph.insert(id, callees.map(|(d, s)| (d, path.file, s)).collect());
    }
    let mut diags = Vec::new();
    let mut reported: Vec<DefId> = Vec::new();
    let mut ids: Vec<DefId> = graph.keys().copied().collect();
    ids.sort();
    for start in ids {
        if reported.contains(&start) {
            continue;
        }
        let Some(cycle) = find_cycle(&graph, start) else {
            continue;
        };
        reported.extend(cycle.iter().map(|(d, ..)| *d));
        let name = |d: DefId| res.def(d).name.clone();
        let (_, file, span) = cycle[0];
        let path: Vec<String> = std::iter::once(name(start))
            .chain(cycle.iter().map(|(d, ..)| name(*d)))
            .map(|n| format!("`{n}`"))
            .collect();
        let message = if cycle.len() == 1 {
            format!("the async function `{}` awaits itself", name(start))
        } else {
            format!(
                "the async function `{}` awaits itself through other calls",
                name(start)
            )
        };
        let label = format!("awaits `{}`", name(cycle[0].0));
        let d = Diagnostic::error(message).with_code("E0210");
        let d = program
            .file(file)
            .source
            .primary(d, span, &label)
            .note(format!("the awaits go {}", path.join(" → ")))
            .note("an awaited call keeps its state inside its caller's, so an async function can't await itself")
            .help("write the repetition as a loop, or make the inner function an ordinary `fn`");
        diags.push(d);
    }
    diags
}

/// A path of awaits from `start` back to `start`: each step's callee and
/// where it's awaited.
fn find_cycle(graph: &Graph, start: DefId) -> Option<Vec<(DefId, FileId, Span)>> {
    fn go(
        graph: &Graph,
        start: DefId,
        at: DefId,
        path: &mut Vec<(DefId, FileId, Span)>,
        seen: &mut Vec<DefId>,
    ) -> bool {
        for &(next, file, span) in graph.get(&at).into_iter().flatten() {
            path.push((next, file, span));
            if next == start {
                return true;
            }
            if !seen.contains(&next) {
                seen.push(next);
                if go(graph, start, next, path, seen) {
                    return true;
                }
            }
            path.pop();
        }
        false
    }
    let mut path = Vec::new();
    go(graph, start, start, &mut path, &mut Vec::new()).then_some(path)
}

/// The functions a body awaits.
struct Awaits<'a> {
    res: &'a Resolution,
    types: &'a Types,
    file: FileId,
    found: Vec<(DefId, Span)>,
}

impl Visitor for Awaits<'_> {
    fn visit_expr(&mut self, e: &Expr) {
        if let ExprKind::Await(inner) = &e.kind {
            let mut x = inner.as_ref();
            while let ExprKind::Paren(p) = &x.kind {
                x = p;
            }
            let callee = match &x.kind {
                ExprKind::Call { callee, .. } => match &callee.kind {
                    ExprKind::Name(id) => match self.res.get(self.file, id.span) {
                        Some(Res::Def(d)) => Some(d),
                        _ => None,
                    },
                    _ => None,
                },
                ExprKind::MethodCall { .. } => {
                    self.types.calls.get(&(self.file, x.span.lo, x.span.hi)).copied()
                }
                _ => None,
            };
            if let Some(d) = callee {
                self.found.push((d, x.span));
            }
        }
        visit::walk_expr(self, e);
    }
}
