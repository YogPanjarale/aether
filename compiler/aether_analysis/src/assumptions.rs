//! `aether report assumptions` (SPEC E.15): the places a program states
//! something the compiler takes on trust instead of checking. For now that
//! is durability by policy: each `fs.Durable.by_policy(pending, policy)`,
//! a write counted as durable without a sync.

use aether_resolve::builtins::is_standard_source;
use aether_resolve::{FileId, Program, Resolution};
use aether_syntax::ast::ItemKind;
use aether_types::Types;

/// The report: a heading for each system, then every assumption in source
/// order, as `file:line:col  <the call's text>`.
pub fn assumptions_report(program: &Program, res: &Resolution, types: &Types) -> String {
    // `T.f()` calls are resolved by the type checker, keyed by the call's
    // span.
    let mut calls: Vec<(FileId, u32)> = types
        .calls
        .iter()
        .filter(|((file, ..), d)| {
            let def = res.def(**d);
            def.name == "by_policy"
                && !is_standard_source(&program.file(*file).source.name)
                && def
                    .site
                    .is_some_and(|(home, _)| program.file(home).source.name == "<std>/io/fs.ae")
        })
        .map(|(&(file, lo, _), _)| (file, lo))
        .collect();
    calls.sort();
    let mut sites = Vec::new();
    for (file, lo) in calls {
        let source = &program.file(file).source;
        let (line, col) = source.line_col(lo);
        let text = source.text.lines().nth(line as usize - 1).unwrap_or("").trim();
        sites.push(format!("    {}:{line}:{col}  {text}", source.name));
    }
    let mut out = String::new();
    let systems: Vec<String> = program
        .files
        .iter()
        .filter(|f| !is_standard_source(&f.source.name))
        .flat_map(|f| &f.ast.items)
        .filter_map(|item| match &item.kind {
            ItemKind::System { name, .. } => Some(format!(
                "Assumptions · system {} · profile {}\n",
                name.name,
                aether_types::attrs::Profile::of(&item.attrs).name()
            )),
            _ => None,
        })
        .collect();
    if systems.is_empty() {
        out.push_str("Assumptions\n");
    } else {
        out.push_str(&systems.join(""));
    }
    out.push('\n');
    if sites.is_empty() {
        out.push_str("  none: nothing is taken on trust\n");
        return out;
    }
    out.push_str(
        "  durability by policy (`fs.Durable.by_policy`): writes counted as durable without a sync\n",
    );
    for s in &sites {
        out.push_str(s);
        out.push('\n');
    }
    let n = sites.len();
    out.push_str(&format!("\n  {n} assumption{}\n", if n == 1 { "" } else { "s" }));
    out
}
