//! Exhaustiveness of patterns (SPEC.md 6.4).
//!
//! Patterns are simplified to constructors and wildcards, and the missing
//! values are found by specialising the pattern matrix one column at a time
//! (the usefulness algorithm of Maranget, "Warnings for pattern matching",
//! 2007). Integers and characters have too many values to list, so only a
//! wildcard or a binding covers them, as SPEC 6.4 says.

/// A constructor of a type with a finite set of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ctor {
    /// The variant with this index: user enums, `Option` (`None` is 0,
    /// `Some` is 1) and `Result` (`Ok` is 0, `Err` is 1).
    Variant(usize),
    Bool(bool),
    /// The only constructor of a tuple, struct or `Full`.
    Single,
}

/// A simplified pattern.
#[derive(Clone, Debug, PartialEq)]
pub enum P {
    /// `_`, a binding, or a pattern that already had an error.
    Wild,
    Ctor(Ctor, Vec<P>),
    /// A literal, range or constant of a type whose values aren't listed.
    Opaque,
    Or(Vec<P>),
}

/// How a constructor is written in a missing pattern.
#[derive(Clone, Debug)]
pub enum Show {
    /// `.Safe`, `Some`, `true`: the name, then its fields in parentheses.
    Name(String),
    Tuple,
    /// `Reading { temp: .., .. }`: the struct and its field names.
    Struct(String, Vec<String>),
}

/// One constructor of a type, with its fields' types.
#[derive(Clone, Debug)]
pub struct CtorInfo<T> {
    pub ctor: Ctor,
    pub fields: Vec<T>,
    pub show: Show,
}

/// At most this many missing patterns are collected.
const LIMIT: usize = 4;

/// The values the rows don't cover, written as patterns. `ctors` lists a
/// type's constructors, or `None` if its values can't be listed.
pub fn missing<T: Clone>(rows: &[P], ty: &T, ctors: &dyn Fn(&T) -> Option<Vec<CtorInfo<T>>>) -> Vec<String> {
    let rows: Vec<Vec<P>> = rows.iter().map(|p| vec![p.clone()]).collect();
    go(&rows, std::slice::from_ref(ty), ctors)
        .into_iter()
        .map(|mut w| w.remove(0))
        .collect()
}

fn go<T: Clone>(
    rows: &[Vec<P>],
    tys: &[T],
    ctors: &dyn Fn(&T) -> Option<Vec<CtorInfo<T>>>,
) -> Vec<Vec<String>> {
    if tys.is_empty() {
        return if rows.is_empty() { vec![vec![]] } else { vec![] };
    }
    let rows = expand_or(rows);
    let rest = &tys[1..];
    let used_ctor = rows.iter().any(|r| matches!(r[0], P::Ctor(..)));
    match ctors(&tys[0]) {
        Some(all) if used_ctor => {
            let mut out = Vec::new();
            for info in all {
                let arity = info.fields.len();
                let spec: Vec<Vec<P>> = rows
                    .iter()
                    .filter_map(|r| {
                        let head: Vec<P> = match &r[0] {
                            P::Wild => vec![P::Wild; arity],
                            P::Ctor(c, subs) if *c == info.ctor => subs.clone(),
                            _ => return None,
                        };
                        Some(head.into_iter().chain(r[1..].iter().cloned()).collect())
                    })
                    .collect();
                let tys2: Vec<T> = info.fields.iter().cloned().chain(rest.iter().cloned()).collect();
                for w in go(&spec, &tys2, ctors) {
                    let shown = render(&info.show, &w[..arity]);
                    out.push(std::iter::once(shown).chain(w[arity..].iter().cloned()).collect());
                    if out.len() >= LIMIT {
                        return out;
                    }
                }
            }
            out
        }
        // Values that can't be listed, or a column with no constructor in
        // it: only wildcards cover them.
        _ => {
            let default: Vec<Vec<P>> = rows
                .iter()
                .filter(|r| r[0] == P::Wild)
                .map(|r| r[1..].to_vec())
                .collect();
            go(&default, rest, ctors)
                .into_iter()
                .map(|w| std::iter::once("_".to_string()).chain(w).collect())
                .collect()
        }
    }
}

/// Splits rows whose first pattern is an or-pattern into one row each.
fn expand_or(rows: &[Vec<P>]) -> Vec<Vec<P>> {
    let mut out = Vec::new();
    for r in rows {
        match &r[0] {
            P::Or(alts) => {
                let split: Vec<Vec<P>> = alts
                    .iter()
                    .map(|a| std::iter::once(a.clone()).chain(r[1..].iter().cloned()).collect())
                    .collect();
                out.extend(expand_or(&split));
            }
            _ => out.push(r.clone()),
        }
    }
    out
}

fn render(show: &Show, fields: &[String]) -> String {
    match show {
        Show::Name(n) if fields.is_empty() => n.clone(),
        Show::Name(n) => format!("{n}({})", fields.join(", ")),
        Show::Tuple => format!("({})", fields.join(", ")),
        Show::Struct(n, names) => {
            let given: Vec<String> = names
                .iter()
                .zip(fields)
                .filter(|(_, f)| *f != "_")
                .map(|(n, f)| format!("{n}: {f}"))
                .collect();
            if given.is_empty() {
                format!("{n} {{ .. }}")
            } else {
                format!("{n} {{ {}, .. }}", given.join(", "))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tiny type language: `B` is Bool, `E` is an enum `.A | .B(B)`,
    /// `I` is an integer, `T` is the tuple `(E, B)`.
    fn ctors(t: &&str) -> Option<Vec<CtorInfo<&'static str>>> {
        let name = |n: &str| Show::Name(n.to_string());
        Some(match *t {
            "B" => vec![
                CtorInfo {
                    ctor: Ctor::Bool(false),
                    fields: vec![],
                    show: name("false"),
                },
                CtorInfo {
                    ctor: Ctor::Bool(true),
                    fields: vec![],
                    show: name("true"),
                },
            ],
            "E" => vec![
                CtorInfo {
                    ctor: Ctor::Variant(0),
                    fields: vec![],
                    show: name(".A"),
                },
                CtorInfo {
                    ctor: Ctor::Variant(1),
                    fields: vec!["B"],
                    show: name(".B"),
                },
            ],
            "T" => vec![CtorInfo {
                ctor: Ctor::Single,
                fields: vec!["E", "B"],
                show: Show::Tuple,
            }],
            _ => return None,
        })
    }

    fn v(i: usize, subs: Vec<P>) -> P {
        P::Ctor(Ctor::Variant(i), subs)
    }

    fn b(x: bool) -> P {
        P::Ctor(Ctor::Bool(x), vec![])
    }

    #[test]
    fn enums_and_nesting() {
        assert_eq!(missing(&[v(0, vec![])], &"E", &ctors), [".B(_)"]);
        assert_eq!(
            missing(&[v(0, vec![]), v(1, vec![b(true)])], &"E", &ctors),
            [".B(false)"]
        );
        assert!(missing(&[v(0, vec![]), v(1, vec![P::Wild])], &"E", &ctors).is_empty());
        assert!(missing(&[P::Or(vec![v(0, vec![]), v(1, vec![P::Wild])])], &"E", &ctors).is_empty());
        assert_eq!(missing(&[], &"E", &ctors), ["_"]);
    }

    #[test]
    fn tuples() {
        let t = |a, b| P::Ctor(Ctor::Single, vec![a, b]);
        assert_eq!(
            missing(&[t(v(0, vec![]), P::Wild), t(P::Wild, b(true))], &"T", &ctors),
            ["(.B(_), false)"]
        );
    }

    #[test]
    fn integers_need_a_wildcard() {
        assert_eq!(missing(&[P::Opaque, P::Opaque], &"I", &ctors), ["_"]);
        assert!(missing(&[P::Opaque, P::Wild], &"I", &ctors).is_empty());
    }
}
