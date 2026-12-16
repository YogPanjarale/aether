//! `aether query`: answers an editor's questions about one position in a
//! file (SPEC 12.5). The file may be unsaved (`--stdin`) and may have
//! errors: whatever the resolver and the type checker found is used.
//!
//! - `aether query hover <file> <offset>` prints `{"contents": markdown,
//!   "range": ...}` for the name or expression at byte `offset`, or `null`.
//! - `aether query definition <file> <offset>` prints `{"file": path,
//!   "range": ...}` where the name at `offset` is declared, or `null`.
//!
//! A range is `{"start": [line, column], "end": [line, column]}`, 1-based,
//! with columns in characters.

use std::panic::{AssertUnwindSafe, catch_unwind};

use aether_diag::json_str;
use aether_resolve::{DefKind, FileId, LocalKind, Program, RealFs, Res, Resolution};
use aether_syntax::ast::ItemKind;
use aether_syntax::{SourceFile, Span};
use aether_types::Types;

/// What the front end made of the program, as far as it got.
struct Analysis {
    program: Program,
    res: Option<Resolution>,
    types: Option<Types>,
}

/// Loads, resolves and type-checks, keeping what each stage produced even
/// when an earlier one found errors. A stage that can't cope with a
/// broken program is left out rather than taking the answer with it.
fn analyse(file: SourceFile) -> Analysis {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let (program, _) = aether_resolve::load(file, &RealFs);
    let res = catch_unwind(AssertUnwindSafe(|| aether_resolve::resolve(&program).0)).ok();
    let types = res
        .as_ref()
        .and_then(|res| catch_unwind(AssertUnwindSafe(|| aether_types::analyse(&program, res).0)).ok());
    std::panic::set_hook(hook);
    Analysis { program, res, types }
}

fn range(source: &SourceFile, span: Span) -> String {
    let (l1, c1) = source.line_col(span.lo);
    let (l2, c2) = source.line_col(span.hi);
    format!("{{\"start\": [{l1}, {c1}], \"end\": [{l2}, {c2}]}}")
}

/// Runs a query and prints its answer.
pub fn run(kind: &str, file: &str, offset: u32, text: Option<String>) -> Result<String, String> {
    let text = match text {
        Some(t) => t,
        None => std::fs::read_to_string(file).map_err(|e| format!("cannot read `{file}`: {e}"))?,
    };
    let a = analyse(SourceFile::new(file.replace('\\', "/"), text));
    let entry = FileId(0);
    Ok(match kind {
        "hover" => hover(&a, entry, offset).unwrap_or_else(|| "null".into()),
        "definition" => definition(&a, entry, offset).unwrap_or_else(|| "null".into()),
        _ => return Err(format!("unknown query `{kind}`: `hover` or `definition`")),
    })
}

/// What the name at `offset` refers to: a resolved name, or failing that
/// the method a call there reaches.
fn target(a: &Analysis, file: FileId, offset: u32) -> Option<(Span, Res)> {
    let res = a.res.as_ref()?;
    if let Some(found) = res.name_at(file, offset) {
        return Some(found);
    }
    // `x.read()`: the method, from the call the checker recorded.
    let types = a.types.as_ref()?;
    let source = &a.program.file(file).source;
    types
        .calls
        .iter()
        .filter(|(k, _)| k.0 == file && k.1 <= offset && offset <= k.2)
        .min_by_key(|(k, _)| k.2 - k.1)
        .and_then(|(k, d)| {
            let (lo, hi, d) = (k.1, k.2, *d);
            // The method's name: the word around `offset`.
            let name = &res.def(d).name;
            let text = source.slice(Span::new(lo as usize, hi as usize));
            let at = text.match_indices(name.as_str()).find_map(|(i, _)| {
                let start = lo + i as u32;
                (start <= offset && offset <= start + name.len() as u32).then_some(start)
            })?;
            Some((Span::new(at as usize, at as usize + name.len()), Res::Def(d)))
        })
}

fn definition(a: &Analysis, file: FileId, offset: u32) -> Option<String> {
    let res = a.res.as_ref()?;
    let (_, r) = target(a, file, offset)?;
    let (at, span) = match r {
        Res::Def(d) => res.def(d).site?,
        Res::Local(l) => {
            let l = res.local(l);
            (l.file, l.span)
        }
        Res::SelfType(d) => res.def(d).site?,
        _ => return None,
    };
    let source = &a.program.file(at).source;
    // A standard module isn't a file the editor can open.
    if !std::path::Path::new(&source.name).is_file() && at != file {
        return None;
    }
    Some(format!(
        "{{\"file\": {}, \"range\": {}}}",
        json_str(&source.name),
        range(source, span)
    ))
}

fn hover(a: &Analysis, file: FileId, offset: u32) -> Option<String> {
    let source = &a.program.file(file).source;
    let (span, text) = match target(a, file, offset) {
        Some((span, r)) => (span, describe(a, r)?),
        None => {
            // An expression without a name: its type.
            let types = a.types.as_ref()?;
            let res = a.res.as_ref()?;
            let (k, t) = types
                .exprs
                .iter()
                .filter(|(k, _)| k.0 == file && k.1 <= offset && offset < k.2)
                .min_by_key(|(k, _)| k.2 - k.1)?;
            (Span::new(k.1 as usize, k.2 as usize), code(&t.display(res)))
        }
    };
    Some(format!(
        "{{\"contents\": {}, \"range\": {}}}",
        json_str(&text),
        range(source, span)
    ))
}

fn code(text: &str) -> String {
    format!("```aether\n{}\n```", text.trim_end())
}

/// The hover text for what a name refers to.
fn describe(a: &Analysis, r: Res) -> Option<String> {
    let res = a.res.as_ref()?;
    match r {
        Res::Def(d) | Res::SelfType(d) => {
            let def = res.def(d);
            let Some(path) = def.item else {
                return Some(code(&format!("{} {}", def.kind.describe(), def.name)));
            };
            let f = a.program.file(path.file);
            let mut item = &f.ast.items[path.index];
            if let (ItemKind::Extend { items, .. } | ItemKind::Trait { items, .. }, Some(m)) =
                (&item.kind, path.member)
            {
                item = &items[m];
            }
            let text = f.source.slice(item.span);
            let shown = match def.kind {
                // Functions: the signature, without the body.
                DefKind::Fn | DefKind::Method { .. } | DefKind::TraitMethod { .. } => {
                    signature(text).to_string()
                }
                // Short declarations whole; long ones as their first line.
                _ if text.lines().count() <= 12 => text.to_string(),
                _ => format!("{} ... }}", signature(text).trim_end()),
            };
            let mut out = code(&shown);
            if let Some(owner) = owner_of(res, def.kind) {
                out = format!("{}\n\n_in `{owner}`_", out);
            }
            let docs = docs(&f.source, item.span.lo as usize);
            if !docs.is_empty() {
                out = format!("{out}\n\n---\n\n{docs}");
            }
            Some(out)
        }
        Res::Local(l) => {
            let local = res.local(l);
            let ty = a
                .types
                .as_ref()
                .and_then(|t| t.locals.get(&l))
                .map(|t| t.display(res));
            let kind = match local.kind {
                LocalKind::Binding { mutable: true } => "var",
                LocalKind::Binding { mutable: false } => "let",
                LocalKind::Param => "parameter",
                LocalKind::Channel => "channel",
                LocalKind::Pool => "pool",
                LocalKind::Heap => "heap",
                LocalKind::Owns => "owns",
                LocalKind::State => "state",
                LocalKind::TypeParam { .. } => return Some(code(&format!("type parameter {}", local.name))),
                _ => "",
            };
            let text = match ty {
                Some(t) => format!("{kind} {}: {t}", local.name),
                None => format!("{kind} {}", local.name),
            };
            Some(code(text.trim_start()))
        }
        Res::Prelude(p) => Some(code(&format!("built-in {}", p.name))),
        Res::Module(m) => Some(code(&format!("module {}", a.program.modules[m.0 as usize].name))),
        _ => None,
    }
}

fn owner_of(res: &Resolution, kind: DefKind) -> Option<String> {
    match kind {
        DefKind::Method { owner } => Some(res.def(owner).name.clone()),
        DefKind::TraitMethod { trait_ } => Some(res.def(trait_).name.clone()),
        _ => None,
    }
}

/// A function's text up to its body's `{`.
fn signature(text: &str) -> &str {
    let mut depth = 0i32;
    for (i, c) in text.char_indices() {
        match c {
            '(' | '[' | '<' => depth += 1,
            ')' | ']' | '>' => depth -= 1,
            '{' if depth <= 0 => return text[..i].trim_end(),
            _ => {}
        }
    }
    text.trim_end()
}

/// The `///` lines just above byte `at`, without their slashes.
fn docs(source: &SourceFile, at: usize) -> String {
    let before = &source.text[..at.min(source.text.len())];
    let mut lines: Vec<&str> = Vec::new();
    for line in before.lines().rev().skip(usize::from(!before.ends_with('\n'))) {
        let t = line.trim();
        if let Some(doc) = t.strip_prefix("///") {
            lines.push(doc.strip_prefix(' ').unwrap_or(doc));
        } else if t.starts_with('@') {
            continue;
        } else {
            break;
        }
    }
    lines.reverse();
    lines.join("\n")
}
