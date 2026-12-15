//! Lexical borrows (SPEC.md 9.2).
//!
//! The walker keeps a stack of live borrows. A borrow passed directly as an
//! argument lasts for the call; one bound with `let` lasts until the end of
//! that block; the borrow in a `for`, `match` or `if let` head lasts for the
//! whole construct; one in an iterator chain lasts until the chain is used
//! up (SPEC F.10); any other lasts for its statement. Every read, borrow,
//! move and assignment of a place is checked against the stack.

use super::*;

/// How long a borrow lasts, for the label at its start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lasts {
    Statement,
    Call,
    Block,
    Loop,
    Match,
    IfLet,
    Chain,
}

impl Lasts {
    fn text(self) -> &'static str {
        match self {
            Lasts::Statement => "lasts for the whole statement",
            Lasts::Call => "lasts for the call",
            Lasts::Block => "lasts until the end of the block",
            Lasts::Loop => "lasts for the whole loop",
            Lasts::Match => "lasts for the whole `match`",
            Lasts::IfLet => "lasts for the whole `if let`",
            Lasts::Chain => "lasts until the iterator is used up",
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Borrow {
    place: Place,
    mutable: bool,
    at: Span,
    lasts: Lasts,
    /// Taken by a closure that uses the place (SPEC F.9).
    closure: bool,
}

/// What an expression does to the place it names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Access {
    Read,
    Shared,
    Exclusive,
    Move,
    Assign,
}

fn contains(outer: Span, inner: Span) -> bool {
    outer.lo <= inner.lo && inner.hi <= outer.hi
}

impl Mv<'_> {
    /// The place a borrow or access reaches: like `place`, but through
    /// borrows, `Owned<T>`, `*` and indexing (an element borrows the whole
    /// array).
    pub(super) fn bplace(&self, e: &Expr) -> Option<Place> {
        match &strip(e).kind {
            ExprKind::Field { base, name } => {
                if self.res.get(self.file, name.span).is_some() {
                    return None;
                }
                let mut p = self.bplace(base)?;
                p.path.push(name.name.clone());
                Some(p)
            }
            ExprKind::Unary {
                op: UnOp::Deref,
                expr,
            } => self.bplace(expr),
            ExprKind::Index { base, .. } => self.bplace(base),
            _ => self.place(e),
        }
    }

    pub(super) fn mark(&self) -> usize {
        self.borrows.len()
    }

    /// Ends the borrows taken since `mark`.
    pub(super) fn release(&mut self, mark: usize) {
        self.borrows.truncate(mark);
    }

    /// Says how long the borrows taken since `mark` last.
    pub(super) fn lasting(&mut self, mark: usize, lasts: Lasts) {
        for b in &mut self.borrows[mark..] {
            b.lasts = lasts;
        }
    }

    /// A closure's borrow of a variable it uses (SPEC F.9), from `at`, the
    /// closure, live until the enclosing construct releases it. `used` is
    /// where the body uses it.
    pub(super) fn capture(&mut self, place: Place, mutable: bool, at: Span, used: Span) {
        let kind = if mutable {
            Access::Exclusive
        } else {
            Access::Shared
        };
        let name = self.place_name(&place);
        self.conflict(&place, kind, used, name);
        self.borrows.push(Borrow {
            place,
            mutable,
            at,
            lasts: Lasts::Statement,
            closure: true,
        });
    }

    /// `&x` or `&var x`: checks the access, then makes the borrow live
    /// until the enclosing construct releases it.
    pub(super) fn borrow(&mut self, whole: &Expr, mutable: bool, inner: &Expr) {
        self.access(
            inner,
            if mutable {
                Access::Exclusive
            } else {
                Access::Shared
            },
        );
        match self.place(inner) {
            Some(p) => self.use_place(inner.span, &p),
            None => self.walk(inner),
        }
        if let Some(place) = self.bplace(inner) {
            self.borrows.push(Borrow {
                place,
                mutable,
                at: whole.span,
                lasts: Lasts::Statement,
                closure: false,
            });
        }
    }

    /// Reports an access that conflicts with a live borrow: anything while
    /// an exclusive borrow is live, and anything but a read or a shared
    /// borrow while a shared one is.
    pub(super) fn access(&mut self, e: &Expr, kind: Access) {
        if self.state.is_none() {
            return;
        }
        let Some(p) = self.bplace(e) else { return };
        self.par_use(&p, kind, strip(e).span);
        let name = self.text(strip(e).span);
        self.conflict(&p, kind, strip(e).span, name);
    }

    /// Reports `kind` of access to `p` at `span` if it conflicts with a
    /// live borrow.
    pub(super) fn conflict(&mut self, p: &Place, kind: Access, span: Span, name: String) {
        let p = p.clone();
        let reads = matches!(kind, Access::Read | Access::Shared);
        let Some(b) = self
            .borrows
            .iter()
            .find(|b| (b.place.within(&p) || p.within(&b.place)) && (b.mutable || !reads))
            .cloned()
        else {
            return;
        };
        // `r.f` and its base `r` are one access, reported once.
        if self
            .conflicts
            .iter()
            .any(|&(at, s)| at == b.at && (contains(s, span) || contains(span, s)))
        {
            return;
        }
        self.conflicts.push((b.at, span));
        let (message, label) = match (kind, b.mutable) {
            (Access::Read, _) => (
                format!("cannot use `{name}` while it is borrowed exclusively"),
                "used here",
            ),
            (Access::Shared, _) => (
                format!("cannot borrow `{name}` while it is borrowed exclusively"),
                "shared borrow needed here",
            ),
            (Access::Exclusive, _) => (
                format!("cannot borrow `{name}` exclusively while it is borrowed"),
                "exclusive borrow needed here",
            ),
            (Access::Move, _) => (
                format!("cannot move `{name}` while it is borrowed"),
                "value moved here",
            ),
            (Access::Assign, _) => (
                format!("cannot assign to `{name}` while it is borrowed"),
                "assigned here",
            ),
        };
        let Some(i) = self.error(span, "E0302", message, label) else {
            return;
        };
        let what = if b.mutable { "exclusive" } else { "shared" };
        let text = if b.closure {
            let place = self.place_name(&b.place);
            let how = if b.mutable { " exclusively" } else { "" };
            format!(
                "this closure borrows `{place}`{how}; the borrow {}",
                b.lasts.text()
            )
        } else {
            format!("{what} borrow starts here, {}", b.lasts.text())
        };
        let source = &self.program.file(self.file).source;
        let d = std::mem::replace(&mut self.diags[i], Diagnostic::error(""));
        self.diags[i] = source.secondary(d, b.at, text);
        match b.lasts {
            Lasts::Loop => self.add(i, |d| {
                d.help(format!(
                    "collect what to change during the loop, then change `{name}` after it"
                ))
            }),
            Lasts::Block => self.add(i, |d| {
                d.note("in M1, a borrow bound with `let` lasts until the end of its block, not until its last use")
                    .help("put the borrow and its uses in an inner block `{ ... }`, or borrow again after this point")
            }),
            Lasts::Call => self.add(i, |d| {
                d.note("a borrow passed as an argument lasts for the whole call")
                    .help("copy the value first, or split this into two calls")
            }),
            Lasts::Chain => self.add(i, |d| {
                d.note("an iterator chain runs as one loop: each closure in it is called for each element while the others are live")
                    .help(format!("work out what you need with the iterator first, then change `{name}` after it"))
            }),
            Lasts::Match | Lasts::IfLet => self.add(i, |d| {
                d.help(format!(
                    "copy what you need out of the borrowed value first, then change `{name}` afterwards"
                ))
            }),
            Lasts::Statement => {}
        }
    }
}
