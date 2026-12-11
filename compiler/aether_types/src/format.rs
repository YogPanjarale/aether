//! Format strings, as `log` and `Text.write` take them (SPEC 9.4).

use aether_syntax::Span;
use aether_syntax::ast::{Expr, ExprKind, Ident};

/// The paths the `{path}` and `{path:?}` placeholders of a string literal
/// name, as expressions with the spans they have in the source. `raw` is
/// the literal's text, quotes included, starting at `lo`. Placeholders
/// that aren't paths are left out; the type checker reports them.
pub fn placeholders(raw: &str, lo: usize) -> Vec<Expr> {
    let bytes = raw.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b'{' if bytes.get(i + 1) == Some(&b'{') => i += 2,
            b'{' => {
                let Some(len) = raw[i..].find('}') else { break };
                let inner = &raw[i + 1..i + len];
                let path = inner.strip_suffix(":?").unwrap_or(inner);
                if let Some(e) = path_expr(path, lo + i + 1) {
                    out.push(e);
                }
                i += len + 1;
            }
            _ => i += 1,
        }
    }
    out
}

/// `a.b.c` starting at `lo`, or `None` if it isn't a path.
fn path_expr(path: &str, lo: usize) -> Option<Expr> {
    let mut offset = lo;
    let mut expr: Option<Expr> = None;
    for s in path.split('.') {
        if s.is_empty() || !s.bytes().all(|b| b == b'_' || b.is_ascii_alphanumeric()) {
            return None;
        }
        let id = Ident {
            name: s.to_string(),
            span: Span::new(offset, offset + s.len()),
        };
        expr = Some(match expr {
            None if s.as_bytes()[0].is_ascii_digit() => return None,
            None => Expr {
                kind: ExprKind::Name(id.clone()),
                span: id.span,
            },
            Some(base) => Expr {
                span: Span::new(lo, offset + s.len()),
                kind: ExprKind::Field {
                    base: Box::new(base),
                    name: id,
                },
            },
        });
        offset += s.len() + 1;
    }
    expr
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_are_paths_at_their_offsets() {
        let es = placeholders("\"a {x} {{b}} {r.temp:?} {1+2}\"", 10);
        assert_eq!(es.len(), 2);
        assert_eq!(es[0].span, Span::new(14, 15));
        assert_eq!(es[1].span, Span::new(24, 30));
    }
}
