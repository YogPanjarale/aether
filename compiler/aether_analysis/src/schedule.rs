//! Response-time analysis (SPEC.md 10.2) and `aether report schedule`
//! (SPEC 12.3).
//!
//! For each task, `R = C + S + Σ ⌈R / Tⱼ⌉ · (Cⱼ + Sⱼ)` over the tasks with
//! a priority at least as high, iterated in whole nanoseconds until it
//! settles or passes the period. `R > D` is `E0603`.

use aether_diag::Diagnostic;
use aether_resolve::{FileId, Program, Resolution};
use aether_syntax::Span;
use aether_syntax::ast::{ItemKind, Release, SystemMember, TaskDecl};
use aether_types::Types;

use crate::layout::table;

fn dur(ns: i64) -> String {
    aether_types::consts::duration(ns as f64 / 1e9)
}

/// A task's priority, ordered: written priorities above defaulted ones,
/// higher numbers first, and defaulted ones deadline-monotonic.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Prio {
    /// Defaulted: the higher the rank, the higher the priority.
    Auto(usize),
    Written(u8),
}

struct Task<'a> {
    decl: &'a TaskDecl,
    period: i64,
    sporadic: bool,
    deadline: i64,
    prio: Prio,
    wcet: Option<i64>,
    /// `None` when the task blocks without a bound (`E0402` reports it).
    blocking: Option<i64>,
}

impl Task<'_> {
    fn load(&self) -> Option<i64> {
        Some(self.wcet? + self.blocking?)
    }
}

/// The result of the analysis for one task.
#[derive(Clone, Debug)]
enum Response {
    /// Not analysed: no `@wcet` here or in a higher-priority task.
    Unknown,
    /// Settled at `r`, with each interfering task's share.
    Exact { r: i64, parts: Vec<(usize, i64, i64)> },
    /// Passed the period before settling.
    MoreThan { r: i64, parts: Vec<(usize, i64, i64)> },
}

struct System<'a> {
    name: String,
    file: FileId,
    /// In declaration order.
    tasks: Vec<Task<'a>>,
    responses: Vec<Response>,
}

pub(crate) struct Schedules<'a> {
    systems: Vec<System<'a>>,
}

pub(crate) fn analyse<'a>(program: &'a Program, res: &Resolution, types: &Types) -> Schedules<'a> {
    let blocking = crate::effects::task_blocking(program, res, types);
    let mut systems = Vec::new();
    for (f, file) in program.files.iter().enumerate() {
        let fid = FileId(f as u32);
        for item in &file.ast.items {
            let ItemKind::System { name, members } = &item.kind else {
                continue;
            };
            let mut tasks = Vec::new();
            for m in members {
                let SystemMember::Task(t) = m else { continue };
                let Some(c) = types.consts.tasks.get(&(fid, t.name.span.lo)) else {
                    continue;
                };
                let (period, sporadic) = match (c.period_ns, c.min_interval_ns) {
                    (Some(p), _) => (p, false),
                    (None, Some(m)) => (m, true),
                    _ => continue,
                };
                if period <= 0 {
                    continue;
                }
                tasks.push(Task {
                    decl: t,
                    period,
                    sporadic,
                    deadline: c.deadline_ns.unwrap_or(period),
                    prio: c.priority.map_or(Prio::Auto(0), Prio::Written),
                    wcet: c.wcet_ns,
                    blocking: blocking.get(&(fid, t.name.span.lo)).copied().flatten(),
                });
            }
            // Deadline-monotonic ranks for tasks without a priority: the
            // shortest deadline ranks highest, ties by declaration order.
            let mut auto: Vec<usize> = (0..tasks.len())
                .filter(|&i| matches!(tasks[i].prio, Prio::Auto(_)))
                .collect();
            auto.sort_by_key(|&i| (tasks[i].deadline, i));
            let n = auto.len();
            for (pos, i) in auto.into_iter().enumerate() {
                tasks[i].prio = Prio::Auto(n - pos);
            }
            let responses = respond(&tasks);
            systems.push(System {
                name: name.name.clone(),
                file: fid,
                tasks,
                responses,
            });
        }
    }
    Schedules { systems }
}

/// The tasks that can delay task `i`: every other task with a priority at
/// least as high (equal priorities included, which is pessimistic).
fn interferers(tasks: &[Task], i: usize) -> Vec<usize> {
    (0..tasks.len())
        .filter(|&j| j != i && tasks[j].prio >= tasks[i].prio)
        .collect()
}

fn respond(tasks: &[Task]) -> Vec<Response> {
    let mut out = vec![Response::Unknown; tasks.len()];
    for i in 0..tasks.len() {
        let hp = interferers(tasks, i);
        let (Some(own), Some(loads)) = (
            tasks[i].load(),
            hp.iter().map(|&j| tasks[j].load()).collect::<Option<Vec<_>>>(),
        ) else {
            continue;
        };
        let parts_at = |r: i64| -> Vec<(usize, i64, i64)> {
            hp.iter()
                .zip(&loads)
                .map(|(&j, &load)| {
                    let releases = (r + tasks[j].period - 1) / tasks[j].period;
                    (j, releases, releases.saturating_mul(load))
                })
                .collect()
        };
        let mut r = own;
        out[i] = loop {
            let next = own.saturating_add(parts_at(r).iter().map(|p| p.2).sum::<i64>());
            if next > tasks[i].period || r > tasks[i].period {
                break Response::MoreThan {
                    r: next,
                    parts: parts_at(r),
                };
            }
            if next == r {
                break Response::Exact {
                    r,
                    parts: parts_at(r),
                };
            }
            r = next;
        };
    }
    out
}

impl Schedules<'_> {
    /// `E0603` for every task whose response can pass its deadline.
    pub(crate) fn check(&self, program: &Program) -> Vec<Diagnostic> {
        let mut diags = Vec::new();
        for sys in &self.systems {
            let source = &program.file(sys.file).source;
            let at = |span: Span| format!("{}:{}", source.name, source.line_col(span.lo).0);
            for (i, t) in sys.tasks.iter().enumerate() {
                let (r, parts, more) = match &sys.responses[i] {
                    Response::Exact { r, parts } if *r > t.deadline => (*r, parts, false),
                    Response::MoreThan { r, parts } => (*r, parts, true),
                    _ => continue,
                };
                let name = &t.decl.name.name;
                let (span, label) = header_span(source, t);
                let d = Diagnostic::error(format!("task `{name}` can miss its deadline")).with_code("E0603");
                let d = source.primary(d, span, label);
                let mut rows = vec![];
                if let Some(c) = t.wcet {
                    let wcet_at = t
                        .decl
                        .attrs
                        .iter()
                        .find(|a| a.name.name == "wcet")
                        .map_or_else(|| at(t.decl.name.span), |a| at(a.span));
                    rows.push(vec![
                        "own execution".into(),
                        dur(c),
                        format!("(@wcet, {wcet_at})"),
                    ]);
                }
                if let Some(s) = t.blocking.filter(|s| *s > 0) {
                    rows.push(vec![
                        "own blocking".into(),
                        dur(s),
                        format!("(uses block({}))", dur(s)),
                    ]);
                }
                for &(j, releases, amount) in parts {
                    if amount == 0 {
                        continue;
                    }
                    let other = &sys.tasks[j];
                    let why = if other.prio > t.prio {
                        "higher priority"
                    } else {
                        "same priority"
                    };
                    let n = if releases == 1 {
                        "1 release".to_string()
                    } else {
                        format!("{releases} releases")
                    };
                    rows.push(vec![
                        format!("interference {}", other.decl.name.name),
                        dur(amount),
                        format!("({why}, {n})"),
                    ]);
                }
                let headline = if more {
                    format!("worst-case response time is more than {}:", dur(t.period))
                } else {
                    format!("worst-case response time is {}:", dur(r))
                };
                let help = if more {
                    format!(
                        "reduce the execution time of `{name}` or of higher-priority tasks; at this load it can't finish within its period"
                    )
                } else {
                    format!(
                        "relax the deadline to at least {}, or reduce the execution time of `{name}` or of higher-priority tasks",
                        dur(r)
                    )
                };
                diags.push(
                    d.note(format!("{headline}\n{}", table(&rows, 2).trim_end()))
                        .help(help),
                );
            }
        }
        diags
    }

    /// The report for every system (SPEC 12.3), separated by blank lines.
    pub(crate) fn report(&self, program: &Program) -> String {
        let mut reports = Vec::new();
        for sys in &self.systems {
            let source = &program.file(sys.file).source;
            let at = |span: Span| format!("{}:{}", source.name, source.line_col(span.lo).0);
            let mut out = format!("Schedule report · system {} · profile realtime\n", sys.name);
            if !sys.tasks.is_empty() {
                let mut order: Vec<usize> = (0..sys.tasks.len()).collect();
                order.sort_by_key(|&i| (std::cmp::Reverse(sys.tasks[i].prio), i));
                let mut rows = vec![
                    [
                        "task", "prio", "period", "deadline", "wcet", "blocking", "response", "slack",
                    ]
                    .map(String::from)
                    .to_vec(),
                ];
                let mut utilisation = 0.0;
                let mut unknown = 0;
                for &i in &order {
                    let t = &sys.tasks[i];
                    let r = match &sys.responses[i] {
                        Response::Exact { r, .. } => Some(*r),
                        _ => None,
                    };
                    match (r, t.load()) {
                        (Some(_), Some(load)) => utilisation += load as f64 / t.period as f64,
                        _ => unknown += 1,
                    }
                    let q = |x: Option<i64>| x.map_or("?".to_string(), dur);
                    rows.push(vec![
                        t.decl.name.name.clone(),
                        match t.prio {
                            Prio::Written(p) => p.to_string(),
                            Prio::Auto(_) => "auto".into(),
                        },
                        if t.sporadic {
                            format!("≥ {}", dur(t.period))
                        } else {
                            dur(t.period)
                        },
                        dur(t.deadline),
                        q(t.wcet),
                        q(t.blocking),
                        q(r),
                        q(r.map(|r| t.deadline - r)),
                    ]);
                }
                out.push('\n');
                out.push_str(&table(&rows, 2));
                let end = match unknown {
                    0 => "all deadlines met".to_string(),
                    1 => "1 task not analysed".to_string(),
                    n => format!("{n} tasks not analysed"),
                };
                out.push_str(&format!("\n  utilisation {:.1} % · {end}\n", utilisation * 100.0));
                let assumptions: Vec<Vec<String>> = sys
                    .tasks
                    .iter()
                    .map(
                        |t| match (t.wcet, t.decl.attrs.iter().find(|a| a.name.name == "wcet")) {
                            (Some(c), Some(a)) => {
                                vec![t.decl.name.name.clone(), format!("@wcet({})", dur(c)), at(a.span)]
                            }
                            _ => vec![t.decl.name.name.clone(), "no @wcet".into(), at(t.decl.name.span)],
                        },
                    )
                    .collect();
                out.push_str(&format!("\n  assumptions ({}):\n", assumptions.len()));
                out.push_str(&table(&assumptions, 4));
            }
            reports.push(out);
        }
        reports.join("\n")
    }
}

/// Where `E0603` points: `deadline …` in the header, or the period when
/// no deadline is written.
fn header_span(source: &aether_syntax::source::SourceFile, t: &Task) -> (Span, String) {
    let text = &source.text;
    let find = |word: &str, end: Span| -> Span {
        let start = t.decl.span.lo as usize;
        let lo = text[start..end.lo as usize]
            .rfind(word)
            .map_or(end.lo, |i| (start + i) as u32);
        Span { lo, hi: end.hi }
    };
    match (&t.decl.deadline, &t.decl.release) {
        (Some(d), _) => (find("deadline", d.span), format!("deadline {}", dur(t.deadline))),
        (None, Release::Every(e)) => (
            find("every", e.span),
            format!("deadline {} (the period)", dur(t.deadline)),
        ),
        (None, Release::On { min_interval, .. }) => (
            find("min_interval", min_interval.span),
            format!("deadline {} (the minimum interval)", dur(t.deadline)),
        ),
    }
}
