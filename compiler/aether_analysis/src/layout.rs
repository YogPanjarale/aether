//! Sizes and alignments of types (SPEC.md 4), for the memory budgets and
//! reports. Struct fields stay in declaration order, with natural alignment
//! and tail padding.
//!
//! An enum (and `Option`, `Result`) is its tag followed by its largest
//! payload, at the payload's alignment. The tag is the `@repr` type, or
//! `UInt8` (`UInt16` past 256 variants).

use aether_syntax::units::QuantityKind;
use aether_types::{Const, FloatTy, IntTy, ItemSig, Ty, Types};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub size: u64,
    pub align: u64,
}

impl Layout {
    const fn new(size: u64, align: u64) -> Layout {
        Layout { size, align }
    }
}

fn round_up(n: u64, align: u64) -> u64 {
    n.div_ceil(align.max(1)) * align.max(1)
}

/// Fields in order, each at its alignment, then tail padding.
fn record(fields: impl IntoIterator<Item = Layout>) -> Layout {
    let (mut size, mut align) = (0, 1);
    for f in fields {
        size = round_up(size, f.align) + f.size;
        align = align.max(f.align);
    }
    Layout::new(round_up(size, align), align)
}

/// A tag, then the largest of the payloads.
fn tagged(tag: Layout, payloads: impl IntoIterator<Item = Layout>) -> Layout {
    let mut union = Layout::new(0, 1);
    for p in payloads {
        union.size = union.size.max(p.size);
        union.align = union.align.max(p.align);
    }
    union.size = round_up(union.size, union.align);
    record([tag, union])
}

pub struct Layouts<'a> {
    types: &'a Types,
}

impl<'a> Layouts<'a> {
    pub fn new(types: &'a Types) -> Layouts<'a> {
        Layouts { types }
    }

    /// A constant inside a type, such as an array length.
    pub fn constant(&self, c: &Const) -> Option<u64> {
        let v = match c {
            Const::Value(v) => *v,
            Const::Expr { file, span, .. } => *self.types.consts.exprs.get(&(*file, span.lo, span.hi))?,
            // Known per instance of a generic item.
            Const::Param { .. } | Const::Var(_) => return None,
        };
        u64::try_from(v).ok()
    }

    /// A type's layout; `None` when a size isn't known (an error was
    /// reported already).
    pub fn of(&self, t: &Ty) -> Option<Layout> {
        self.layout(t, 0)
    }

    fn layout(&self, t: &Ty, depth: u32) -> Option<Layout> {
        // A type can't contain itself; this only guards against a mistake.
        if depth > 64 {
            return None;
        }
        let of = |t: &Ty| self.layout(t, depth + 1);
        let int = |i: IntTy| {
            let b = u64::from(i.bytes());
            Layout::new(b, b)
        };
        Some(match t {
            Ty::Int(i) | Ty::Range { base: i, .. } => int(*i),
            Ty::Float(FloatTy::F32) => Layout::new(4, 4),
            Ty::Float(FloatTy::F64) => Layout::new(8, 8),
            Ty::Bool => Layout::new(1, 1),
            Ty::Char => Layout::new(4, 4),
            Ty::Str => Layout::new(16, 8),
            Ty::Instant | Ty::Quantity(QuantityKind::Duration) => Layout::new(8, 8),
            // A handle to the runtime's scope.
            Ty::Scope => Layout::new(8, 8),
            Ty::Quantity(_) => Layout::new(4, 4),
            Ty::Tuple(ts) => record(ts.iter().map(of).collect::<Option<Vec<_>>>()?),
            Ty::Array(x, n) => {
                let e = of(x)?;
                Layout::new(e.size.checked_mul(self.constant(n)?)?, e.align)
            }
            Ty::Ref { inner, .. } => match **inner {
                // The value's address and its vtable's (SPEC F.12).
                Ty::Slice(_) | Ty::Fn { .. } | Ty::Dyn(_) => Layout::new(16, 8),
                _ => Layout::new(8, 8),
            },
            Ty::Slice(_) | Ty::Dyn(_) => return None,
            Ty::Option(x) => tagged(Layout::new(1, 1), [of(x)?]),
            Ty::Result(a, b) => tagged(Layout::new(1, 1), [of(a)?, of(b)?]),
            Ty::Full(x) | Ty::OutOfMemory(x) => of(x)?,
            // N × size(T) + 8 (SPEC 4), aligned for the length.
            Ty::Vec(x, n) | Ty::Ring(x, n) => {
                let e = of(x)?;
                let align = e.align.max(8);
                Layout::new(round_up(e.size.checked_mul(self.constant(n)?)? + 8, align), align)
            }
            Ty::Owned(_) => Layout::new(8, 8),
            // A `dyn` box is the address and the vtable's (SPEC F.13).
            Ty::Box(x, _) if matches!(**x, Ty::Dyn(_)) => Layout::new(16, 8),
            Ty::Box(..) => Layout::new(8, 8),
            // The vtable's address, then the value's bytes (SPEC F.15).
            Ty::Slot(_, n) => Layout::new(8 + round_up(self.constant(n)?, 8), 8),
            // The function's address and its environment's (SPEC F.9).
            Ty::Fn { .. } => Layout::new(16, 8),
            // A pointer to the buffer, the length and the capacity.
            Ty::List(..) | Ty::Text(_) => Layout::new(24, 8),
            // The entries' pointer, length and capacity, then the index's
            // pointer and size.
            Ty::Map(..) => Layout::new(40, 8),
            // The address of the runtime's record of the group, null
            // until its first `spawn`.
            Ty::TaskGroup(_) => Layout::new(8, 8),
            // Peripherals are handles to the simulated hardware.
            Ty::Builtin(_) => Layout::new(8, 8),
            Ty::Std(_) => Layout::new(1, 1),
            Ty::Never => Layout::new(0, 1),
            Ty::Adt(d, args) => match self.types.items.get(d)? {
                ItemSig::Struct(fields) => record(
                    fields
                        .iter()
                        .map(|f| of(&f.ty.subst(args)))
                        .collect::<Option<Vec<_>>>()?,
                ),
                ItemSig::Packet(fields) => {
                    record(fields.iter().map(|f| of(&f.ty)).collect::<Option<Vec<_>>>()?)
                }
                ItemSig::Enum(variants) => {
                    let tag = match self.types.consts.reprs.get(d) {
                        Some(r) => int(*r),
                        None if variants.len() > 256 => int(IntTy::U16),
                        None => int(IntTy::U8),
                    };
                    let payloads = variants
                        .iter()
                        .map(|v| {
                            v.payload
                                .iter()
                                .map(|t| of(&t.subst(args)))
                                .collect::<Option<Vec<_>>>()
                                .map(record)
                        })
                        .collect::<Option<Vec<_>>>()?;
                    tagged(tag, payloads)
                }
                // Devices and boards aren't values a program stores.
                _ => return None,
            },
            Ty::Channel { .. }
            | Ty::PerCore(_)
            | Ty::Replies(..)
            | Ty::Executor
            | Ty::Pool(..)
            | Ty::Heap { .. }
            | Ty::Endpoint { .. }
            | Ty::Drain(_)
            | Ty::Iter(_)
            | Ty::Var(..)
            | Ty::Param { .. }
            | Ty::Value(_)
            | Ty::Error => {
                return None;
            }
        })
    }
}

/// A size as reports print it (SPEC 12.2): `N B` below 1 KiB, otherwise
/// KiB or MiB with one decimal.
pub fn bytes(n: u64) -> String {
    const KIB: f64 = 1024.0;
    if n < 1024 {
        format!("{n} B")
    } else if (n as f64) < KIB * KIB {
        format!("{:.1} KiB", n as f64 / KIB)
    } else {
        format!("{:.1} MiB", n as f64 / (KIB * KIB))
    }
}

/// A table as reports print it (SPEC 12.2): left-aligned columns padded to
/// their widest cell, two spaces between columns, each row indented by
/// `indent`, trailing spaces removed.
pub fn table(rows: &[Vec<String>], indent: usize) -> String {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    let widths: Vec<usize> = (0..columns)
        .map(|c| {
            rows.iter()
                .filter_map(|r| r.get(c))
                .map(|s| s.chars().count())
                .max()
                .unwrap_or(0)
        })
        .collect();
    let mut out = String::new();
    for r in rows {
        let mut line = " ".repeat(indent);
        for (c, cell) in r.iter().enumerate() {
            line.push_str(cell);
            if c + 1 < r.len() {
                line.push_str(&" ".repeat(widths[c] - cell.chars().count() + 2));
            }
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_print_as_reports_need() {
        assert_eq!(bytes(148), "148 B");
        assert_eq!(bytes(1032), "1.0 KiB");
        assert_eq!(bytes(16 * 1024 + 300), "16.3 KiB");
        assert_eq!(bytes(3 * 1024 * 1024), "3.0 MiB");
    }

    #[test]
    fn records_pad_fields_and_tails() {
        assert_eq!(record([Layout::new(1, 1), Layout::new(8, 8)]), Layout::new(16, 8));
        assert_eq!(
            record([Layout::new(120, 1), Layout::new(8, 8)]),
            Layout::new(128, 8)
        );
        assert_eq!(record([Layout::new(8, 8), Layout::new(1, 1)]), Layout::new(16, 8));
        assert_eq!(tagged(Layout::new(1, 1), [Layout::new(4, 4)]), Layout::new(8, 4));
    }

    #[test]
    fn tables_align_columns() {
        let rows = vec![
            vec!["pools".into(), "slots".into(), "total".into()],
            vec!["frames".into(), "8".into(), "1.0 KiB".into()],
            vec!["total".into(), String::new(), "1.0 KiB of 4.0 KiB".into()],
        ];
        assert_eq!(
            table(&rows, 2),
            "  pools   slots  total\n  frames  8      1.0 KiB\n  total          1.0 KiB of 4.0 KiB\n"
        );
    }
}
