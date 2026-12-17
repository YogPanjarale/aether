//! Systems and tasks (SPEC 7).
//!
//! A task becomes three functions. `setup` takes its `owns` peripherals
//! and returns them as a tuple; it runs once, when the system starts.
//! `init` returns the tuple of its `state` initial values; it runs at
//! start, and again when `on fault restart` restarts the task. `body` runs
//! one activation, with `_1: &var` the `owns` tuple and `_2: &var` the
//! `state` tuple.

use std::collections::HashMap;

use aether_resolve::{FileId, Res};
use aether_syntax::ast::{self, ItemKind, SystemMember};
use aether_types::Ty as SrcTy;

use super::{Cx, Fb, SysItem, TaskEnv};
use crate::*;

impl Cx<'_> {
    pub(super) fn systems(&mut self) {
        let program = self.program;
        for (f, file) in program.files.iter().enumerate() {
            let fid = FileId(f as u32);
            let module = program.module(file.module).name.clone();
            for item in &file.ast.items {
                if let ItemKind::System { name, members } = &item.kind {
                    self.system(fid, &format!("{module}.{}", name.name), members);
                }
            }
        }
    }

    fn system(&mut self, file: FileId, name: &str, members: &[SystemMember]) {
        let s = self.module.systems.len() as u32;
        let mut sys = System {
            name: name.to_string(),
            channels: Vec::new(),
            pools: Vec::new(),
            tasks: Vec::new(),
            core_channels: Vec::new(),
            replies: Vec::new(),
            cores: members
                .iter()
                .find_map(|m| match m {
                    SystemMember::Executor { ty, .. } => match aether_types::attrs::executor_cores(ty) {
                        Ok(aether_types::attrs::Cores::All) => Some(u32::MAX),
                        Ok(aether_types::attrs::Cores::N(n)) => Some(n),
                        Err(_) => None,
                    },
                    _ => None,
                })
                .unwrap_or(0),
        };
        // Channels and pools first, so task bodies can use them.
        for m in members {
            let (SystemMember::Channel { name, .. } | SystemMember::Pool { name, .. }) = m else {
                continue;
            };
            let Some(Res::Local(l)) = self.res.get(file, name.span) else {
                continue;
            };
            match self.types.locals.get(&l).cloned() {
                Some(SrcTy::Channel {
                    elem,
                    capacity,
                    overflow,
                }) => {
                    let id = ChannelId {
                        system: s,
                        index: sys.channels.len() as u32,
                    };
                    self.items.insert(l, SysItem::Channel(id));
                    sys.channels.push(Channel {
                        name: name.name.clone(),
                        elem: self.ty(&elem),
                        capacity: self.constant(&capacity),
                        overflow,
                    });
                }
                Some(SrcTy::PerCore(c)) if matches!(*c, SrcTy::Replies(..)) => {
                    let SrcTy::Replies(elem, slots) = *c else { continue };
                    let id = ChannelId {
                        system: s,
                        index: sys.replies.len() as u32,
                    };
                    self.items.insert(l, SysItem::Replies(id));
                    sys.replies.push(Channel {
                        name: name.name.clone(),
                        elem: self.ty(&elem),
                        capacity: self.constant(&slots),
                        overflow: Overflow::Reject,
                    });
                }
                Some(SrcTy::PerCore(c)) => {
                    let SrcTy::Channel {
                        elem,
                        capacity,
                        overflow,
                    } = *c
                    else {
                        continue;
                    };
                    let id = ChannelId {
                        system: s,
                        index: sys.core_channels.len() as u32,
                    };
                    self.items.insert(l, SysItem::CoreChannel(id));
                    sys.core_channels.push(Channel {
                        name: name.name.clone(),
                        elem: self.ty(&elem),
                        capacity: self.constant(&capacity),
                        overflow,
                    });
                }
                Some(SrcTy::Pool(elem, n)) => {
                    let id = PoolId {
                        system: s,
                        index: sys.pools.len() as u32,
                    };
                    self.items.insert(l, SysItem::Pool(id));
                    sys.pools.push(Pool {
                        name: name.name.clone(),
                        elem: self.ty(&elem),
                        slots: self.constant(&n),
                    });
                }
                _ => {}
            }
        }
        for m in members {
            if let SystemMember::Executor { name, .. } = m
                && let Some(Res::Local(l)) = self.res.get(file, name.span)
            {
                self.items.insert(l, SysItem::Executor);
            }
        }
        // `drain_loop` reads channel types from the module.
        self.module.systems.push(sys);
        let mut tasks = Vec::new();
        for m in members {
            if let SystemMember::Task(t) = m {
                tasks.push(self.task(file, name, t));
            }
        }
        rank(&mut tasks);
        self.module.systems[s as usize].tasks = tasks;
    }

    fn task(&mut self, file: FileId, system: &str, t: &ast::TaskDecl) -> Task {
        let prefix = format!("{system}.{}", t.name.name);
        let local = |cx: &Self, id: &ast::Ident| match cx.res.get(file, id.span) {
            Some(Res::Local(l)) => Some(l),
            _ => None,
        };
        let owns: Vec<_> = t
            .owns
            .iter()
            .filter_map(|o| local(self, &o.name).map(|l| (l, o)))
            .collect();
        let state: Vec<_> = t
            .state
            .iter()
            .filter_map(|s| local(self, &s.name).map(|l| (l, s)))
            .collect();
        let src = |cx: &Self, l| cx.types.locals.get(&l).cloned().unwrap_or(SrcTy::Error);
        let owns_ty = SrcTy::Tuple(owns.iter().map(|(l, _)| src(self, *l)).collect());
        let state_ty = SrcTy::Tuple(state.iter().map(|(l, _)| src(self, *l)).collect());

        // setup: the `owns` peripherals.
        let setup = self.reserve(format!("{prefix}.setup"));
        let ret = self.ty(&owns_ty);
        let mut fb = Fb::new(self, file, format!("{prefix}.setup"), FnKind::TaskSetup, ret);
        fb.declared_at(t.name.span);
        let ops = owns.iter().map(|(_, o)| fb.operand(&o.value)).collect();
        fb.assign(Place::local(Local(0)), Rvalue::Aggregate(Aggregate::Tuple, ops));
        let f = fb.finish();
        self.module.functions[setup.0 as usize] = f;

        // init: the `state` initial values.
        let init = self.reserve(format!("{prefix}.init"));
        let ret = self.ty(&state_ty);
        let mut fb = Fb::new(self, file, format!("{prefix}.init"), FnKind::TaskInit, ret);
        fb.declared_at(t.name.span);
        let ops = state.iter().map(|(_, s)| fb.operand(&s.value)).collect();
        fb.assign(Place::local(Local(0)), Rvalue::Aggregate(Aggregate::Tuple, ops));
        let f = fb.finish();
        self.module.functions[init.0 as usize] = f;

        // body: one activation.
        let body = self.reserve(format!("{prefix}.body"));
        let mut fb = Fb::new(self, file, format!("{prefix}.body"), FnKind::TaskBody, Ty::unit());
        fb.declared_at(t.name.span);
        let by_ref = |t: SrcTy| SrcTy::Ref {
            mutable: true,
            inner: Box::new(t),
        };
        fb.is_async = matches!(t.release, ast::Release::Async);
        fb.param("owns", &by_ref(owns_ty));
        fb.param("state", &by_ref(state_ty));
        fb.task = Some(TaskEnv {
            owns: owns
                .iter()
                .enumerate()
                .map(|(i, (l, _))| (*l, i as u32))
                .collect(),
            state: state
                .iter()
                .enumerate()
                .map(|(i, (l, _))| (*l, i as u32))
                .collect(),
        });
        fb.body(&t.body);
        let f = fb.finish();
        self.module.functions[body.0 as usize] = f;

        let c = self
            .types
            .consts
            .tasks
            .get(&(file, t.name.span.lo))
            .cloned()
            .unwrap_or_default();
        let release = match &t.release {
            ast::Release::Every(_) => Release::Every {
                period_ns: c.period_ns.unwrap_or(0),
            },
            ast::Release::On { source, .. } => {
                let channel = source
                    .first()
                    .and_then(|id| match self.res.get(file, id.span) {
                        Some(Res::Local(l)) => self.items.get(&l).copied(),
                        _ => None,
                    })
                    .and_then(|i| match i {
                        SysItem::Channel(c) => Some(c),
                        _ => None,
                    })
                    .unwrap_or(ChannelId { system: 0, index: 0 });
                Release::On {
                    channel,
                    min_interval_ns: c.min_interval_ns.unwrap_or(0),
                }
            }
            ast::Release::Async => Release::Async,
        };
        let period = c.period_ns.or(c.min_interval_ns).unwrap_or(0);
        Task {
            name: t.name.name.clone(),
            release,
            deadline_ns: c.deadline_ns.unwrap_or(period),
            rank: 0,
            priority: c.priority,
            wcet_ns: c.wcet_ns,
            on_fault: t.on_fault.map(|p| match p {
                ast::FaultPolicy::Restart => FaultPolicy::Restart,
                ast::FaultPolicy::Ignore => FaultPolicy::Ignore,
            }),
            owns: owns.iter().map(|(_, o)| o.name.name.clone()).collect(),
            state: state.iter().map(|(_, s)| s.name.name.clone()).collect(),
            setup,
            init,
            body,
            every_core: t.attrs.iter().any(|a| a.name.name == "executor"),
        }
    }
}

/// Ranks tasks, higher first (SPEC 7.1): written priorities above assigned
/// ones, which are deadline-monotonic with ties by declaration order. Each
/// written priority `p` ranks `1000 + p`; assigned ones rank `1 … n`.
///
/// Async tasks rank 0: they run in the background, when no real-time task
/// is ready (SPEC E.11).
fn rank(tasks: &mut [Task]) {
    let mut auto: Vec<usize> = (0..tasks.len())
        .filter(|&i| tasks[i].priority.is_none() && !matches!(tasks[i].release, Release::Async))
        .collect();
    auto.sort_by_key(|&i| (tasks[i].deadline_ns, i));
    let n = auto.len() as u32;
    let ranks: HashMap<usize, u32> = auto
        .into_iter()
        .enumerate()
        .map(|(pos, i)| (i, n - pos as u32))
        .collect();
    for (i, t) in tasks.iter_mut().enumerate() {
        t.rank = match t.priority {
            Some(p) => 1000 + u32::from(p),
            None => ranks.get(&i).copied().unwrap_or(0),
        };
    }
}
