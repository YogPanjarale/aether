//! Peripheral ownership (SPEC.md 9.3): each peripheral path of `board` is
//! taken by at most one `owns`, across all of a system's tasks (`E0702`).

use aether_diag::Diagnostic;
use aether_resolve::{FileId, Program, Res, Resolution};
use aether_syntax::Span;
use aether_syntax::ast::*;
use aether_types::{Ty, Types};

/// A path taken out of `board`, as field names after `board`.
struct Taken {
    path: Vec<String>,
    at: Span,
    task: String,
}

struct Owns<'a> {
    res: &'a Resolution,
    types: &'a Types,
    file: FileId,
    /// Paths taken by the current `owns`, with their spans.
    found: Vec<(Vec<String>, Span)>,
}

impl Owns<'_> {
    /// `board.a.b` as `["a", "b"]`.
    fn board_path(&self, e: &Expr) -> Option<Vec<String>> {
        match &e.kind {
            ExprKind::Paren(x) => self.board_path(x),
            ExprKind::Name(id) => matches!(self.res.get(self.file, id.span), Some(Res::Board)).then(Vec::new),
            ExprKind::Field { base, name } => {
                let mut p = self.board_path(base)?;
                p.push(name.name.clone());
                Some(p)
            }
            _ => None,
        }
    }

    /// Finds the board paths an expression takes. `taken` is false where
    /// the value is only borrowed (`&x`, or a receiver taken as `&self` or
    /// `&var self`).
    fn expr(&mut self, e: &Expr, taken: bool) {
        if let Some(p) = self.board_path(e) {
            if taken {
                self.found.push((p, e.span));
            }
            return;
        }
        match &e.kind {
            ExprKind::Paren(x) | ExprKind::Cast { expr: x, .. } | ExprKind::Try(x) => self.expr(x, taken),
            ExprKind::Borrow { expr, .. } | ExprKind::Unary { expr, .. } => self.expr(expr, false),
            ExprKind::Field { base, .. } => self.expr(base, false),
            ExprKind::MethodCall { receiver, args, .. } => {
                let consumes = self.types.consumes.contains(&(self.file, e.span.lo, e.span.hi));
                self.expr(receiver, consumes);
                for a in args {
                    self.expr(&a.value, true);
                }
            }
            ExprKind::Call { callee, args } => {
                self.expr(callee, false);
                for a in args {
                    self.expr(&a.value, true);
                }
            }
            ExprKind::Struct { fields, .. } => {
                for f in fields {
                    if let Some(v) = &f.value {
                        self.expr(v, true);
                    }
                }
            }
            ExprKind::Tuple(xs) | ExprKind::Array(xs) => {
                for x in xs {
                    self.expr(x, true);
                }
            }
            ExprKind::Binary { lhs, rhs, .. } => {
                self.expr(lhs, false);
                self.expr(rhs, false);
            }
            ExprKind::Index { base, index } => {
                self.expr(base, false);
                self.expr(index, false);
            }
            _ => {}
        }
    }

    /// What to call a peripheral in the help, from its type.
    fn noun(&self, at: Span) -> &'static str {
        match self.types.exprs.get(&(self.file, at.lo, at.hi)) {
            Some(Ty::Builtin(d)) => match self.res.defs[d.0 as usize].name.as_str() {
                "Pin" | "OutputPin" => "the pin",
                "Adc" => "the ADC",
                "Uart" => "the UART",
                "Gpio" => "the pins",
                _ => "the peripheral",
            },
            _ => "the peripheral",
        }
    }
}

fn show(path: &[String]) -> String {
    std::iter::once("board")
        .chain(path.iter().map(String::as_str))
        .collect::<Vec<_>>()
        .join(".")
}

pub(crate) fn system(
    program: &Program,
    res: &Resolution,
    types: &Types,
    file: FileId,
    members: &[SystemMember],
) -> Vec<Diagnostic> {
    let source = &program.file(file).source;
    let mut o = Owns {
        res,
        types,
        file,
        found: Vec::new(),
    };
    let mut taken: Vec<Taken> = Vec::new();
    let mut diags = Vec::new();
    for m in members {
        let SystemMember::Task(task) = m else { continue };
        for owns in &task.owns {
            o.found.clear();
            o.expr(&owns.value, true);
            for (path, at) in std::mem::take(&mut o.found) {
                let name = show(&path);
                let task_name = &task.name.name;
                if let Some(first) = taken
                    .iter()
                    .find(|t| path.starts_with(&t.path) || t.path.starts_with(&path))
                {
                    let message = if first.path == path {
                        format!("peripheral `{name}` is already owned")
                    } else if path.starts_with(&first.path) {
                        format!(
                            "peripheral `{name}` is already owned, as part of `{}`",
                            show(&first.path)
                        )
                    } else {
                        format!("peripheral `{name}` is already partly owned")
                    };
                    let d = Diagnostic::error(message).with_code("E0702");
                    let label = if first.path.starts_with(&path) && first.path != path {
                        format!("taken whole by task `{task_name}`")
                    } else {
                        format!("taken again by task `{task_name}`")
                    };
                    let d = source.primary(d, at, label);
                    let first_label = if first.path == path {
                        format!("first taken by task `{}`", first.task)
                    } else {
                        format!("`{}` taken by task `{}`", show(&first.path), first.task)
                    };
                    let d = source.secondary(d, first.at, first_label);
                    let noun = o.noun(at);
                    diags.push(d.help(format!(
                        "give {noun} to one task, and send that task commands through a channel"
                    )));
                    continue;
                }
                taken.push(Taken {
                    path,
                    at,
                    task: task_name.clone(),
                });
            }
        }
    }
    diags
}
