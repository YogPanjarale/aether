//! Response-time analysis (SPEC.md 10.2) and `aether report schedule`
//! (SPEC 12.3).
//!
//! For each task, `R = C + S + Σ ⌈R / Tⱼ⌉ · (Cⱼ + Sⱼ)` over the tasks with
//! a priority at least as high, iterated in whole nanoseconds until it
//! settles or passes the period. `R > D` is `E0603`.
//!
//! `aether report schedule` can also be given measured times, from the
//! simulator or from the board ([`Schedules::with_estimates`]): a task
//! without `@wcet` then uses its longest measured activation. Estimates
//! appear only in the report, marked `~`, and never make an error. A
//! declared `@wcet` is compared with the same times, and the report says
//! when an activation ran for longer.

use aether_diag::Diagnostic;
use aether_resolve::{FileId, Program, Resolution};
use aether_syntax::Span;
use aether_syntax::ast::{ItemKind, Release, SystemMember, TaskDecl};
use aether_types::Types;

use crate::Timing;
use crate::layout::table;

fn dur(ns: i64) -> String {
    if ns < 0 {
        return format!("-{}", dur(-ns));
    }
    aether_types::consts::duration(ns as f64 / 1e9)
}

/// How long the simulator runs to measure tasks without `@wcet`, as its
/// `--for` takes it, and in nanoseconds.
pub const ESTIMATE_RUN: &str = "10s";
const ESTIMATE_RUN_NS: i64 = 10_000_000_000;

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
    /// Without `@wcet`: the simulator's longest activation, and how many
    /// activations it measured.
    estimate: Option<(i64, u64)>,
    /// With `@wcet`: the longest measured activation, if it was longer
    /// than declared, and how many were measured.
    exceeded: Option<(i64, u64)>,
    /// `None` when the task blocks without a bound (`E0402` reports it).
    blocking: Option<i64>,
}

impl Task<'_> {
    /// `@wcet`, or the estimate.
    fn cost(&self) -> Option<i64> {
        self.wcet.or(self.estimate.map(|e| e.0))
    }

    fn load(&self) -> Option<i64> {
        Some(self.cost()? + self.blocking?)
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
    /// `wasm-browser` systems have no schedule to analyse: no tasks here.
    profile: aether_types::attrs::Profile,
    file: FileId,
    /// In declaration order.
    tasks: Vec<Task<'a>>,
    responses: Vec<Response>,
}

pub(crate) struct Schedules<'a> {
    systems: Vec<System<'a>>,
    /// Where the estimates came from.
    measured_on: Measured,
}

/// Where measured times come from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Measured {
    /// The simulator, running for [`ESTIMATE_RUN`].
    Simulator,
    /// The board, as `aether monitor` recorded them.
    Board,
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
            let profile = aether_types::attrs::Profile::of(&item.attrs);
            if profile == aether_types::attrs::Profile::WasmBrowser {
                systems.push(System {
                    name: name.name.clone(),
                    profile,
                    file: fid,
                    tasks: Vec::new(),
                    responses: Vec::new(),
                });
                continue;
            }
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
                    estimate: None,
                    exceeded: None,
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
                profile,
                file: fid,
                tasks,
                responses,
            });
        }
    }
    Schedules {
        systems,
        measured_on: Measured::Simulator,
    }
}

impl System<'_> {
    /// Whether task `i`'s response rests on an estimate: its own or an
    /// interfering task's.
    fn estimated(&self, i: usize) -> bool {
        let est = |j: usize| self.tasks[j].wcet.is_none() && self.tasks[j].estimate.is_some();
        est(i) || interferers(&self.tasks, i).into_iter().any(est)
    }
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
    /// Gives tasks without `@wcet` the measured times as estimates, and
    /// analyses again; compares each `@wcet` with its task's. The system
    /// is matched by its unqualified name.
    pub(crate) fn with_estimates(mut self, measured: &[Timing], on: Measured) -> Self {
        self.measured_on = on;
        for sys in &mut self.systems {
            for t in &mut sys.tasks {
                let Some(m) = measured.iter().find(|m| {
                    m.system.rsplit('.').next() == Some(sys.name.as_str())
                        && m.task == t.decl.name.name
                        && m.activations > 0
                }) else {
                    continue;
                };
                let Some(wcet) = t.wcet else {
                    t.estimate = Some((m.longest, m.activations));
                    continue;
                };
                // `@wcet` leaves out blocking. Where only the whole time is
                // known, it's over for certain once it passes the two
                // together.
                let (ran, limit) = match m.own {
                    Some(own) => (own, wcet),
                    None => (m.longest, wcet.saturating_add(t.blocking.unwrap_or(0))),
                };
                if ran > limit {
                    t.exceeded = Some((ran, m.activations));
                }
            }
            sys.responses = respond(&sys.tasks);
        }
        self
    }

    /// `E0603` for every task whose response can pass its deadline.
    pub(crate) fn check(&self, program: &Program) -> Vec<Diagnostic> {
        let mut diags = Vec::new();
        for sys in &self.systems {
            let source = &program.file(sys.file).source;
            let at = |span: Span| format!("{}:{}", source.name, source.line_col(span.lo).0);
            for (i, t) in sys.tasks.iter().enumerate() {
                // A deadline past the period (or the minimum interval):
                // the next release could come while this one still runs
                // (SPEC 7.1).
                if t.decl.deadline.is_some() && t.deadline > t.period {
                    let (span, label) = header_span(source, t);
                    let what = if matches!(t.decl.release, Release::On { .. }) {
                        "minimum interval"
                    } else {
                        "period"
                    };
                    let d = Diagnostic::error(format!(
                        "task `{}`'s deadline is longer than its {what}",
                        t.decl.name.name
                    ))
                    .with_code("E0605");
                    let d = source
                        .primary(d, span, label)
                        .help(format!("make the deadline at most {}, the {what}", dur(t.period)));
                    diags.push(d);
                    continue;
                }
                // An estimate is no proof, so it never makes an error.
                if sys.estimated(i) {
                    continue;
                }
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

    /// `W0606`, at most once per system: some of its tasks have `@wcet`, so
    /// its schedule is meant to be checked, and others don't, so part of
    /// it wasn't. A system with no `@wcet` at all gets no warning.
    pub(crate) fn warnings(&self, program: &Program) -> Vec<Diagnostic> {
        let mut diags = Vec::new();
        for sys in &self.systems {
            let source = &program.file(sys.file).source;
            let missing: Vec<&Task> = sys.tasks.iter().filter(|t| t.wcet.is_none()).collect();
            let Some(first) = missing.first().filter(|_| missing.len() < sys.tasks.len()) else {
                continue;
            };
            let names = |tasks: &[&Task]| -> String {
                let names: Vec<String> = tasks.iter().map(|t| format!("`{}`", t.decl.name.name)).collect();
                match names.split_last() {
                    Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
                    _ => names.concat(),
                }
            };
            let d = Diagnostic::warning(format!(
                "the deadlines of system `{}` are only partly checked: {} {} no `@wcet`",
                sys.name,
                names(&missing),
                if missing.len() == 1 { "has" } else { "have" }
            ))
            .with_code("W0606");
            let mut d = source.primary(d, first.decl.name.span, "not analysed".to_string());
            for t in &missing[1..] {
                d = source.secondary(d, t.decl.name.span, "not analysed".to_string());
            }
            // Those with `@wcet` that a task without one can delay.
            let blocked: Vec<&Task> = sys
                .tasks
                .iter()
                .zip(&sys.responses)
                .filter(|(t, r)| t.wcet.is_some() && matches!(r, Response::Unknown))
                .map(|(t, _)| t)
                .collect();
            if !blocked.is_empty() {
                d = d.note(format!(
                    "{} {} analysed either: a task without `@wcet` can delay {}",
                    names(&blocked),
                    if blocked.len() == 1 { "isn't" } else { "aren't" },
                    if blocked.len() == 1 { "it" } else { "them" }
                ));
            }
            diags.push(d.help(
                "give every task a `@wcet`; `aether report schedule` estimates the missing ones on the simulator",
            ));
        }
        diags
    }

    /// The report for every system (SPEC 12.3), separated by blank lines.
    pub(crate) fn report(&self, program: &Program) -> String {
        let mut reports = Vec::new();
        for sys in &self.systems {
            let source = &program.file(sys.file).source;
            let at = |span: Span| format!("{}:{}", source.name, source.line_col(span.lo).0);
            let mut out = format!(
                "Schedule report · system {} · profile {}\n",
                sys.name,
                sys.profile.name()
            );
            if sys.profile == aether_types::attrs::Profile::WasmBrowser {
                out.push_str(
                    "\n  not applicable: tasks run on the browser's event loop, with no priorities or deadlines\n",
                );
            } else if !sys.tasks.is_empty() {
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
                let mut missed = 0;
                for &i in &order {
                    let t = &sys.tasks[i];
                    // A response that passed the period: only an estimate
                    // gets here, since otherwise it's `E0603`.
                    let (r, more) = match &sys.responses[i] {
                        Response::Exact { r, .. } => (Some(*r), false),
                        Response::MoreThan { r, .. } => (Some(*r), true),
                        Response::Unknown => (None, false),
                    };
                    match (r, t.load()) {
                        (Some(_), Some(load)) => utilisation += load as f64 / t.period as f64,
                        _ => unknown += 1,
                    }
                    if r.is_some_and(|r| more || r > t.deadline) {
                        missed += 1;
                    }
                    let mark = if sys.estimated(i) { "~" } else { "" };
                    let q = |x: Option<i64>| x.map_or("?".to_string(), |x| format!("{mark}{}", dur(x)));
                    let wcet = match (t.wcet, t.estimate) {
                        (Some(c), _) => dur(c),
                        (None, Some((c, _))) => format!("~{}", dur(c)),
                        (None, None) => "?".into(),
                    };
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
                        wcet,
                        t.blocking.map_or("?".to_string(), dur),
                        match (r, more) {
                            (Some(r), true) => format!("> {mark}{}", dur(r)),
                            _ => q(r),
                        },
                        match (r, more) {
                            (Some(_), true) => "< 0".into(),
                            _ => q(r.map(|r| t.deadline - r)),
                        },
                    ]);
                }
                out.push('\n');
                out.push_str(&table(&rows, 2));
                let plural = |n: usize, one: &str, many: &str| {
                    if n == 1 {
                        format!("1 {one}")
                    } else {
                        format!("{n} {many}")
                    }
                };
                let mut end = Vec::new();
                if missed > 0 {
                    end.push(plural(
                        missed,
                        "deadline missed by estimate",
                        "deadlines missed by estimate",
                    ));
                }
                if unknown > 0 {
                    end.push(plural(unknown, "task not analysed", "tasks not analysed"));
                }
                // The responses rest on figures a run has shown to be wrong.
                let exceeded = sys.tasks.iter().filter(|t| t.exceeded.is_some()).count();
                if exceeded > 0 {
                    end.push(plural(
                        exceeded,
                        "@wcet exceeded, so the responses don't hold",
                        "@wcets exceeded, so the responses don't hold",
                    ));
                }
                if end.is_empty() {
                    end.push("all deadlines met".into());
                }
                let estimates = sys
                    .tasks
                    .iter()
                    .filter(|t| t.wcet.is_none() && t.estimate.is_some())
                    .count();
                if estimates > 0 {
                    end.push(plural(
                        estimates,
                        "execution time estimated",
                        "execution times estimated",
                    ));
                }
                out.push_str(&format!(
                    "\n  utilisation {:.1} % · {}\n",
                    utilisation * 100.0,
                    end.join(" · ")
                ));
                let assumptions: Vec<Vec<String>> = sys
                    .tasks
                    .iter()
                    .map(|t| {
                        match (
                            t.wcet,
                            t.decl.attrs.iter().find(|a| a.name.name == "wcet"),
                            t.estimate,
                        ) {
                            (Some(c), Some(a), _) => vec![
                                t.decl.name.name.clone(),
                                match t.exceeded {
                                    None => format!("@wcet({})", dur(c)),
                                    Some((ran, n)) => format!(
                                        "@wcet({}) exceeded: {} measured{}, the longest of {n} activations{}",
                                        dur(c),
                                        dur(ran),
                                        match self.measured_on {
                                            Measured::Simulator => "",
                                            Measured::Board => " on the board",
                                        },
                                        match self.measured_on {
                                            Measured::Simulator => format!(" in {}", dur(ESTIMATE_RUN_NS)),
                                            Measured::Board => String::new(),
                                        }
                                    ),
                                },
                                at(a.span),
                            ],
                            (_, _, Some((c, n))) => vec![
                                t.decl.name.name.clone(),
                                match self.measured_on {
                                    Measured::Simulator => format!(
                                        "no @wcet; ~{} measured, the longest of {n} activations in {}",
                                        dur(c),
                                        dur(ESTIMATE_RUN_NS)
                                    ),
                                    Measured::Board => format!(
                                        "no @wcet; ~{} measured on the board, the longest of {n} activations",
                                        dur(c)
                                    ),
                                },
                                at(t.decl.name.span),
                            ],
                            _ => vec![t.decl.name.name.clone(), "no @wcet".into(), at(t.decl.name.span)],
                        }
                    })
                    .collect();
                out.push_str(&format!("\n  assumptions ({}):\n", assumptions.len()));
                out.push_str(&table(&assumptions, 4));
                if estimates > 0 {
                    out.push_str(match self.measured_on {
                        Measured::Simulator => {
                            "  (~: from the simulator's cost model, not a bound; add @wcet for a proof)\n"
                        }
                        Measured::Board => {
                            "  (~: measured on the board, not a bound; add @wcet for a proof)\n"
                        }
                    });
                }
                if exceeded > 0 {
                    out.push_str(match self.measured_on {
                        Measured::Simulator => {
                            "  (exceeded: by the simulator's cost model; raise the @wcet, or make the task faster)\n"
                        }
                        Measured::Board => {
                            "  (exceeded: as measured on the board; raise the @wcet, or make the task faster)\n"
                        }
                    });
                }
                if sys.profile == aether_types::attrs::Profile::Native {
                    out.push_str(
                        "  (advisory: on a general-purpose operating system, other programs and the kernel can delay any task)\n",
                    );
                }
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
        (None, Release::Async) => (t.decl.name.span, "an async task".into()),
    }
}
