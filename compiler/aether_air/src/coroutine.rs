//! Async functions and task bodies as state machines (SPEC D.4).
//!
//! Lowering leaves an async function as ordinary AIR with a
//! [`Terminator::Suspend`] at each point where it waits. This pass decides
//! the rest of the state machine: which locals must live in the frame, so
//! that they keep their values from one poll to the next, and which block
//! each state resumes at.
//!
//! A local goes in the frame when its value may be needed after a
//! suspension: it is live where some state resumes. So do `_0`, the
//! parameters, the frames of awaited calls, and every local that is
//! borrowed, since a reference to it may be used after a suspension. The
//! rest are temporaries on the stack of a single poll. Frames are never
//! moved while a call runs, so a reference into one stays valid.

use std::collections::HashSet;

use crate::*;

/// The frame of an async function: what it keeps, and its resume points.
pub fn frame(f: &Function) -> Frame {
    let n = f.locals.len();
    let mut keep = vec![false; n];
    for k in keep.iter_mut().take(f.params as usize + 1) {
        *k = true;
    }
    for (i, l) in f.locals.iter().enumerate() {
        if matches!(l.ty, Ty::Frame(_)) {
            keep[i] = true;
        }
    }
    // Each block's reads before any write (`gen`) and whole writes
    // (`kill`), then liveness by the usual backward fixed point.
    let mut gens = Vec::new();
    let mut kills = Vec::new();
    let mut resumes = Vec::new();
    for block in &f.blocks {
        let mut uses = Uses {
            written: HashSet::new(),
            read: HashSet::new(),
            keep: &mut keep,
        };
        for s in &block.stmts {
            match s {
                Stmt::Assign(place, rv) => {
                    uses.rvalue(rv);
                    uses.write(place);
                }
                Stmt::Drop { place, flag } => {
                    uses.place(place);
                    if let Some(flag) = flag {
                        uses.read(*flag);
                    }
                }
            }
        }
        match &block.term {
            Terminator::If { cond: o, .. } | Terminator::Switch { value: o, .. } => uses.operand(o),
            Terminator::Assert { cond, .. } => uses.operand(cond),
            Terminator::Raise { value, .. } => uses.operand(value),
            Terminator::Call {
                callee, args, dest, ..
            } => {
                if let Callee::Value(o) = callee {
                    uses.operand(o);
                }
                for a in args {
                    uses.operand(a);
                }
                uses.write(dest);
            }
            Terminator::Suspend { resume } => {
                if !resumes.contains(resume) {
                    resumes.push(*resume);
                }
            }
            Terminator::Goto(_) | Terminator::Resume | Terminator::Return | Terminator::Unreachable => {}
        }
        gens.push(uses.read);
        kills.push(uses.written);
    }
    let succ: Vec<Vec<BlockId>> = f
        .blocks
        .iter()
        .map(|b| crate::build::successors(&b.term))
        .collect();
    let mut live_in: Vec<HashSet<Local>> = vec![HashSet::new(); f.blocks.len()];
    loop {
        let mut changed = false;
        for b in (0..f.blocks.len()).rev() {
            let mut live: HashSet<Local> = succ[b]
                .iter()
                .flat_map(|s| live_in[s.0 as usize].iter().copied())
                .collect();
            live.retain(|l| !kills[b].contains(l));
            live.extend(gens[b].iter().copied());
            if live.len() != live_in[b].len() {
                live_in[b] = live;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    for r in &resumes {
        for l in &live_in[r.0 as usize] {
            keep[l.0 as usize] = true;
        }
    }
    Frame {
        locals: (0..n).filter(|&i| keep[i]).map(|i| Local(i as u32)).collect(),
        resumes,
    }
}

/// The uses of locals in one block.
struct Uses<'a> {
    /// Locals written whole in this block so far.
    written: HashSet<Local>,
    /// Locals read before this block writes them.
    read: HashSet<Local>,
    keep: &'a mut [bool],
}

impl Uses<'_> {
    fn read(&mut self, l: Local) {
        if !self.written.contains(&l) {
            self.read.insert(l);
        }
    }

    /// A place used as a value or a location: its local and its index
    /// locals are read.
    fn place(&mut self, p: &Place) {
        self.read(p.local);
        for proj in &p.proj {
            if let Proj::Index(i) = proj {
                self.read(*i);
            }
        }
    }

    /// A write: whole, it defines the local; in part, the rest of the
    /// local is kept, so it counts as a read.
    fn write(&mut self, p: &Place) {
        if p.proj.is_empty() {
            self.written.insert(p.local);
        } else {
            self.place(p);
        }
    }

    fn operand(&mut self, o: &Operand) {
        if let Operand::Copy(p) | Operand::Move(p) = o {
            self.place(p);
        }
    }

    fn rvalue(&mut self, rv: &Rvalue) {
        match rv {
            Rvalue::Use(o) | Rvalue::Unary(_, o) | Rvalue::Cast(o, _) | Rvalue::FloatToInt(_, o, _) => {
                self.operand(o)
            }
            Rvalue::Repeat(o, _) | Rvalue::DynBox { value: o, .. } | Rvalue::DynSlot { value: o, .. } => {
                self.operand(o)
            }
            Rvalue::Closure { env, .. } => {
                if let Some(o) = env {
                    self.operand(o);
                }
            }
            // A borrowed local may be reached through the reference after a
            // suspension.
            Rvalue::Ref { place, .. } | Rvalue::DynRef { place, .. } => {
                self.place(place);
                self.keep[place.local.0 as usize] = true;
            }
            Rvalue::Subslice { place, lo, hi, .. } => {
                self.place(place);
                self.keep[place.local.0 as usize] = true;
                self.operand(lo);
                self.operand(hi);
            }
            Rvalue::Binary(_, a, b) | Rvalue::Checked(_, a, b) => {
                self.operand(a);
                self.operand(b);
            }
            Rvalue::Aggregate(_, ops) => {
                for o in ops {
                    self.operand(o);
                }
            }
            Rvalue::Variant(p) | Rvalue::Len(p) => self.place(p),
        }
    }
}
