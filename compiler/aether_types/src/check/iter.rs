//! Iterators (SPEC F.10): `xs.iter()` and ranges, the adapters that make
//! new iterators from them, and the consumers that use them up.
//!
//! An iterator is `Iter<T>`, a type that lives only within a chain: each
//! adapter is called on one and gives one, and the chain ends in a
//! consumer or a `for` loop. Code generation turns the chain into one loop
//! that calls the closures for each element.

use aether_syntax::Span;
use aether_syntax::ast::*;

use super::Cx;
use crate::attrs::Trait;
use crate::ty::{Const, IntTy, Ty, VarKind};

/// The methods of `Iter<T>`, for "its methods are".
pub(super) const METHODS: &[&str] = &[
    "map",
    "filter",
    "take_while",
    "take",
    "skip",
    "enumerate",
    "count",
    "sum",
    "min",
    "max",
    "any",
    "all",
    "find",
    "position",
    "fold",
    "for_each",
    "collect_bounded",
];

/// `&fn(params) -> ret`, the type of a closure argument.
fn closure(params: Vec<Ty>, ret: Ty) -> Ty {
    Ty::Ref {
        mutable: false,
        inner: Box::new(Ty::Fn {
            params,
            ret: Box::new(ret),
        }),
    }
}

impl Cx<'_> {
    /// Whether values of `t` are copied: an iterator gives copies of such
    /// elements and borrows of others, and a predicate gets the element
    /// itself or a borrow of it in the same way.
    fn copied(&self, t: &Ty) -> bool {
        match self.shallow(t) {
            Ty::Var(_, VarKind::Int | VarKind::Float) | Ty::Error => true,
            Ty::Var(_, VarKind::Any) => false,
            t => self.supports(&self.resolve(&t), Trait::Copy),
        }
    }

    /// What `xs.iter()` yields for a collection of `elem`.
    pub(super) fn iter_elem(&self, elem: Ty) -> Ty {
        if self.copied(&elem) {
            elem
        } else {
            Ty::Ref {
                mutable: false,
                inner: Box::new(elem),
            }
        }
    }

    /// What a predicate on elements `e` takes.
    fn by_ref(&self, e: &Ty) -> Ty {
        if self.copied(e) {
            e.clone()
        } else {
            Ty::Ref {
                mutable: false,
                inner: Box::new(e.clone()),
            }
        }
    }

    /// A method called on an iterator yielding `e`.
    pub(super) fn iter_method(
        &mut self,
        span: Span,
        e: &Ty,
        name: &Ident,
        args: &[Arg],
        expected: Option<&Ty>,
    ) -> Ty {
        let size = Ty::Int(IntTy::Size);
        let m = name.name.as_str();
        let pred = || closure(vec![self.by_ref(e)], Ty::Bool);
        let iter = |t: Ty| Ty::Iter(Box::new(t));
        match m {
            "map" => {
                let u = self.new_any(span);
                let f = closure(vec![e.clone()], u.clone());
                self.arguments(span, m, &[("f".into(), f)], args);
                iter(u)
            }
            "filter" | "take_while" => {
                let p = pred();
                self.arguments(span, m, &[("p".into(), p)], args);
                iter(e.clone())
            }
            "take" | "skip" => {
                self.arguments(span, m, &[("n".into(), size)], args);
                iter(e.clone())
            }
            "enumerate" => {
                self.arguments(span, m, &[], args);
                iter(Ty::Tuple(vec![size, e.clone()]))
            }
            "count" => {
                self.arguments(span, m, &[], args);
                size
            }
            "sum" => {
                self.arguments(span, m, &[], args);
                self.summable(name.span, e)
            }
            "min" | "max" => {
                self.arguments(span, m, &[], args);
                if !self.require(name.span, e, Trait::Ord, &format!("`{m}` needs")) {
                    return Ty::Error;
                }
                Ty::Option(Box::new(e.clone()))
            }
            "any" | "all" => {
                let p = pred();
                self.arguments(span, m, &[("p".into(), p)], args);
                Ty::Bool
            }
            "find" => {
                let p = pred();
                self.arguments(span, m, &[("p".into(), p)], args);
                Ty::Option(Box::new(e.clone()))
            }
            "position" => {
                let p = pred();
                self.arguments(span, m, &[("p".into(), p)], args);
                Ty::Option(Box::new(size))
            }
            "fold" => {
                let a = self.new_any(span);
                let f = closure(vec![a.clone(), e.clone()], a.clone());
                self.arguments(span, m, &[("init".into(), a.clone()), ("f".into(), f)], args);
                a
            }
            "for_each" => {
                let f = closure(vec![e.clone()], Ty::unit());
                self.arguments(span, m, &[("f".into(), f)], args);
                Ty::unit()
            }
            "collect_bounded" => {
                self.arguments(span, m, &[], args);
                // The capacity comes from where the result goes.
                let n = match self.new_any(span) {
                    Ty::Var(v, _) => {
                        let shown = match self.shallow(e) {
                            Ty::Var(..) => "T".to_string(),
                            t => self.show(&t),
                        };
                        self.vars[v as usize].param = Some((
                            "capacity",
                            "N".into(),
                            "collect_bounded".into(),
                            format!(
                                "write the type on the binding: `Result<Vec<{shown}, 8>, Full<{shown}>>`"
                            ),
                        ));
                        Const::Var(v)
                    }
                    _ => Const::Value(0),
                };
                let t = Ty::Result(
                    Box::new(Ty::Vec(Box::new(e.clone()), n)),
                    Box::new(Ty::Full(Box::new(e.clone()))),
                );
                if let Some(x) = expected {
                    self.unify(&t, x);
                }
                t
            }
            _ => {
                let shown = self.show(&Ty::Iter(Box::new(e.clone())));
                let i = self.error(
                    name.span,
                    "E0204",
                    format!("`{shown}` has no method `{m}`"),
                    "no such method",
                );
                let l = super::list(&METHODS.iter().map(|s| s.to_string()).collect::<Vec<_>>());
                self.add(i, |d| d.note(format!("an iterator's methods are {l}")));
                self.skip_args(args);
                Ty::Error
            }
        }
    }

    /// The type `sum` gives for elements `e`: numbers and quantities add
    /// up; a type parameter needs `Numeric`.
    fn summable(&mut self, at: Span, e: &Ty) -> Ty {
        let t = self.shallow(e);
        match t {
            Ty::Int(_)
            | Ty::Float(_)
            | Ty::Quantity(_)
            | Ty::Var(_, VarKind::Int | VarKind::Float)
            | Ty::Error => t,
            Ty::Param { .. } if self.require(at, &t, Trait::Numeric, "`sum` needs") => t,
            Ty::Param { .. } => Ty::Error,
            _ => {
                let shown = self.show(&t);
                let i = self.error(
                    at,
                    "E0201",
                    format!("`sum` needs numbers or quantities, found `{shown}`"),
                    "these can't be added up",
                );
                if let Ty::Ref { inner, .. } = &t {
                    let inner = self.show(inner);
                    self.add(i, |d| {
                        d.note(format!(
                            "the iterator gives borrows, since `{inner}` isn't `Copy`"
                        ))
                        .help("pick a number out of each with `map`: `.map(|x| x.value).sum()`")
                    });
                } else {
                    self.add(i, |d| {
                        d.help("pick a number out of each with `map`: `.map(|x| x.value).sum()`")
                    });
                }
                Ty::Error
            }
        }
    }
}
