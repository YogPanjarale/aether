//! A readable listing of what every name resolved to, for tests and for
//! `aether debug resolve`.
//!
//! ```text
//! --- examples/obc/src/sensors.ae
//! 1:8 types -> module types
//! 9:16 adc -> declares parameter adc
//! 11:15 adc -> parameter adc (9:16)
//! ```

use std::fmt::Write as _;

use crate::builtins::PreludeKind;
use crate::program::Program;
use crate::resolve::{DefKind, Res, Resolution};

pub fn dump(program: &Program, res: &Resolution) -> String {
    let mut out = String::new();
    let mut current = None;
    for (file, span, r) in res.names() {
        let source = &program.file(file).source;
        if current != Some(file) {
            current = Some(file);
            let _ = writeln!(out, "--- {}", source.name);
        }
        let (line, col) = source.line_col(span.lo);
        let _ = writeln!(
            out,
            "{line}:{col} {} -> {}",
            source.slice(span),
            describe(program, res, r, span)
        );
    }
    out
}

fn describe(program: &Program, res: &Resolution, r: Res, at: aether_syntax::Span) -> String {
    match r {
        Res::Def(id) => {
            let def = res.def(id);
            let module = &program.module(def.module).name;
            match def.kind {
                DefKind::Method { owner } => format!("method {module}.{}.{}", res.def(owner).name, def.name),
                kind => format!("{} {module}.{}", kind.describe(), def.name),
            }
        }
        Res::Module(m) => format!("module {}", program.module(m).name),
        Res::Prelude(p) => {
            let kind = match p.kind {
                PreludeKind::Type => "type",
                PreludeKind::Value => "variant",
                PreludeKind::Service => "service",
                PreludeKind::Fn => "function",
            };
            format!("prelude {kind} {}", p.name)
        }
        Res::Local(id) => {
            let local = res.local(id);
            let kind = local.kind.describe();
            if local.span == at {
                format!("declares {kind} {}", local.name)
            } else {
                let (line, col) = program.file(local.file).source.line_col(local.span.lo);
                format!("{kind} {} ({line}:{col})", local.name)
            }
        }
        Res::SelfValue => "self".into(),
        Res::SelfType(id) => format!("Self = {} {}", res.def(id).kind.describe(), res.def(id).name),
        Res::Board => "board".into(),
        Res::Error => "(error)".into(),
    }
}
