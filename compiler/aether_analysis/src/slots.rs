//! `Slot.new(x)` (SPEC F.15): the value must fit in the slot's bytes, at
//! an alignment of at most 8 (`E0506`).

use aether_diag::Diagnostic;
use aether_resolve::{Program, Resolution};
use aether_syntax::Span;
use aether_types::{Ty, Types};

use crate::layout::Layouts;

pub fn check(program: &Program, res: &Resolution, types: &Types) -> Vec<Diagnostic> {
    let layouts = Layouts::new(types);
    let mut diags = Vec::new();
    for &(call, arg) in &types.slots {
        let (Some(slot @ Ty::Slot(inner, n)), Some(value)) = (types.exprs.get(&call), types.exprs.get(&arg))
        else {
            continue;
        };
        let (Some(n), Some(l)) = (layouts.constant(n), layouts.of(value)) else {
            continue;
        };
        if l.size <= n && l.align <= 8 {
            continue;
        }
        let (shown, slot_shown) = (value.display(res), slot.display(res));
        let file = program.file(arg.0);
        let span = Span::new(arg.1 as usize, arg.2 as usize);
        let message = if l.size > n {
            format!("`{shown}` is {} bytes, more than `{slot_shown}` holds", l.size)
        } else {
            format!(
                "`{shown}` needs an alignment of {}, more than a slot's 8",
                l.align
            )
        };
        let d = Diagnostic::error(message).with_code("E0506");
        let d = file
            .source
            .primary(d, span, format!("{} bytes", l.size))
            .note(format!(
                "a slot keeps its value in place, so the value's type must fit in its {n} bytes"
            ))
            .help(format!(
                "make the slot bigger, as in `Slot<{}, {}>`, or keep less in `{shown}`",
                inner.display(res),
                l.size.div_ceil(8) * 8
            ));
        diags.push(d);
    }
    diags
}
