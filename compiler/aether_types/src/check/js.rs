//! The JavaScript boundary (SPEC D.5): `extern "js"` functions and
//! `@export(js)` functions.
//!
//! - `E1201`: a type that can't cross, because JavaScript could keep it
//!   after the call (`&var`, `Owned<T>`, a returned borrow) or because its
//!   meaning would be lost (a quantity, whose unit must be written).
//! - `E1202`: JavaScript in a program that isn't for a web page.
//! - `E0190`: types that will cross later (structs, enums, `Option`, ...).
//!
//! Also `extern "rt"`, the runtime's functions: only standard modules may
//! declare them (`E0190` elsewhere), and `net.tcp`, which has them, is for
//! native programs (`E1203`, SPEC E.12).

use std::collections::HashMap;

use aether_diag::Diagnostic;
use aether_resolve::builtins::is_standard_source;
use aether_resolve::{DefId, DefKind, FileId, Program, Resolution};
use aether_syntax::Span;
use aether_syntax::ast::*;

use crate::attrs::{Profile, program_profile};
use crate::lower::{ItemSig, Types};
use crate::ty::{IntTy, Ty};

/// Which side of the boundary a function is on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    /// Implemented in JavaScript, called from Aether.
    Import,
    /// Implemented in Aether, called from JavaScript.
    Export,
}

/// The standard modules for native programs only (`E1203`).
const NATIVE_MODULES: &[&[&str]] = &[&["net", "tcp"], &["net", "ws_server"], &["io", "fs"]];

pub fn check(program: &Program, res: &Resolution, types: &Types) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let profile = program_profile(program);
    let mut exported: HashMap<String, (FileId, Span)> = HashMap::new();
    let mut wrong_profile = false;
    // `import web.dom` outside a web page: said at the import rather than in
    // the module's own `extern "js"` block. `net.tcp` is the other way round.
    let mut tcp_said = false;
    for file in &program.files {
        if is_standard_source(&file.source.name) {
            continue;
        }
        for import in &file.ast.imports {
            let (Some(first), Some(last)) = (import.path.first(), import.path.last()) else {
                continue;
            };
            let dotted: Vec<&str> = import.path.iter().map(|s| s.name.as_str()).collect();
            let span = Span::new(first.span.lo as usize, last.span.hi as usize);
            if NATIVE_MODULES.contains(&dotted.as_slice()) {
                // A file with no system is checked on its own: nothing
                // runs it yet.
                if let Some(p) = profile
                    && p != Profile::Native
                    && !tcp_said
                {
                    tcp_said = true;
                    let d = Diagnostic::error(format!(
                        "`{}` is for native programs, but the program's profile is `{}`",
                        dotted.join("."),
                        p.name()
                    ))
                    .with_code("E1203");
                    let (label, help) = if first.name == "io" {
                        (
                            "files need an operating system",
                            "use `@profile(native)` on the system",
                        )
                    } else {
                        (
                            "sockets need an operating system",
                            "use `@profile(native)` on the system; a web page talks to servers with `net.ws`",
                        )
                    };
                    diags.push(file.source.primary(d, span, label).help(help));
                }
                continue;
            }
            if let Some(p) = profile
                && p != Profile::WasmBrowser
            {
                if !matches!(first.name.as_str(), "web" | "net") || wrong_profile {
                    continue;
                }
                wrong_profile = true;
                let d = Diagnostic::error(format!(
                    "`{}` is for web pages, but the program is for profile `{}`",
                    dotted.join("."),
                    p.name()
                ))
                .with_code("E1202");
                diags.push(
                    file.source
                        .primary(d, span, "JavaScript runs only in a web page")
                        .help("use `@profile(wasm_browser)` on the system, or move this to a program for a web page"),
                );
            }
        }
    }
    for i in 0..res.defs.len() {
        let id = DefId(i as u32);
        let def = res.def(id);
        if !matches!(def.kind, DefKind::Fn | DefKind::Method { .. }) {
            continue;
        }
        let Some(path) = def.item else { continue };
        let file = path.file;
        let item = &program.file(file).ast.items[path.index];
        let item = match (&item.kind, path.member) {
            (ItemKind::Extend { items, .. }, Some(m)) => &items[m],
            _ => item,
        };
        let ItemKind::Fn(decl) = &item.kind else { continue };
        if decl.extern_rt {
            let source = &program.file(file).source;
            if !is_standard_source(&source.name) {
                let d = Diagnostic::error(format!(
                    "`{}` is in an `extern \"rt\"` block, which only the standard library may have",
                    decl.name.name
                ))
                .with_code("E0190");
                diags.push(
                    source.primary(d, decl.name.span, "a runtime function").help(
                        "the runtime's functions are reached through standard modules, such as `net.tcp`",
                    ),
                );
            }
            continue;
        }
        let export = item.attrs.iter().find(|a| a.name.name == "export");
        let side = match (decl.extern_js, export) {
            (true, _) => Side::Import,
            (false, Some(_)) => Side::Export,
            _ => continue,
        };
        let source = &program.file(file).source;
        let mut error =
            |span: Span, code: &'static str, message: String, label: &str, help: Option<String>| {
                let d = source.primary(Diagnostic::error(message).with_code(code), span, label);
                diags.push(match help {
                    Some(h) => d.help(h),
                    None => d,
                });
            };
        let what = match side {
            Side::Import => "an `extern \"js\"` function",
            Side::Export => "an `@export(js)` function",
        };
        if let Some(p) = profile
            && p != Profile::WasmBrowser
        {
            // Once: the rest would say the same.
            if wrong_profile {
                continue;
            }
            wrong_profile = true;
            error(
                decl.name.span,
                "E1202",
                format!(
                    "`{}` is {what}, but the program is for profile `{}`",
                    decl.name.name,
                    p.name()
                ),
                "JavaScript runs only in a web page",
                Some(
                    "use `@profile(wasm_browser)` on the system, or move this to a program for a web page"
                        .into(),
                ),
            );
            continue;
        }
        if side == Side::Export {
            if let DefKind::Method { .. } = def.kind {
                error(
                    export.map_or(decl.name.span, |a| a.span),
                    "E0115",
                    "`@export(js)` goes on a function, not a method in `extend`".into(),
                    "on a method",
                    Some("write a top-level function that calls the method, and export that".into()),
                );
                continue;
            }
            if decl.is_async {
                error(
                    decl.name.span,
                    "E0190",
                    "exporting an async function to JavaScript is not supported yet".into(),
                    "async",
                    None,
                );
                continue;
            }
            if let Some((f, at)) = exported.get(&decl.name.name) {
                let other = &program.file(*f).source;
                let (line, col) = other.line_col(at.lo);
                let help = format!("the other is at {}:{line}:{col}; rename one of them", other.name);
                error(
                    decl.name.span,
                    "E0113",
                    format!("two functions are exported to JavaScript as `{}`", decl.name.name),
                    "exported again",
                    Some(help),
                );
            } else {
                exported.insert(decl.name.name.clone(), (file, decl.name.span));
            }
        }
        let Some(ItemSig::Fn(sig)) = types.items.get(&id) else {
            continue;
        };
        // A standard module may lend JavaScript a buffer to fill during the
        // call (`net.ws`'s `recv`).
        let standard = is_standard_source(&source.name);
        for (p, (_, t)) in decl.params.iter().zip(&sig.params) {
            if standard && side == Side::Import && numbers_var(t) {
                continue;
            }
            if let Some((code, message, help)) = crossing(res, t, side, false) {
                error(p.ty.span, code, message, "can't cross to JavaScript", help);
            }
        }
        if let Some((code, message, help)) = crossing(res, &sig.ret, side, true) {
            let at = decl.ret.as_ref().map_or(decl.name.span, |r| r.span);
            error(at, code, message, "can't cross to JavaScript", help);
        }
    }
    diags
}

/// `&var [T]`, `T` a sized number type.
fn numbers_var(t: &Ty) -> bool {
    matches!(t, Ty::Ref { mutable: true, inner } if matches!(&**inner,
        Ty::Slice(e) if matches!(**e, Ty::Int(i) if i != IntTy::Size) || matches!(**e, Ty::Float(_))))
}

/// Why a parameter (or, with `ret`, the result) of type `t` can't cross
/// the boundary: its code, message and help. `None` if it can.
fn crossing(
    res: &Resolution,
    t: &Ty,
    side: Side,
    ret: bool,
) -> Option<(&'static str, String, Option<String>)> {
    // A generic export is its own error (`E0201`), so its type parameters
    // aren't reported again here.
    if t.has_params() {
        return None;
    }
    let shown = t.display(res);
    let later = |what: &str| {
        let help = if ret && side == Side::Import {
            "a JavaScript function can return a number, `Bool` or nothing so far"
        } else {
            "numbers, `Bool` and `Str` cross, and so do slices of numbers as parameters"
        };
        Some((
            "E0190",
            format!("{what} `{shown}` to JavaScript is not supported yet"),
            Some(help.into()),
        ))
    };
    match t {
        Ty::Int(IntTy::Size)
        | Ty::Range {
            base: IntTy::Size, ..
        } => Some((
            "E1201",
            format!("`{shown}` is the size of things in memory, so it doesn't cross to JavaScript"),
            Some("use a sized integer such as `UInt32`".into()),
        )),
        Ty::Int(_) | Ty::Range { .. } | Ty::Float(_) | Ty::Bool => None,
        Ty::Tuple(ts) if ts.is_empty() && ret => None,
        Ty::Str if !(ret && side == Side::Import) => None,
        Ty::Str => later("returning"),
        Ty::Quantity(_) => Some((
            "E1201",
            format!("the quantity `{shown}` can't cross to JavaScript without its unit"),
            Some(
                "pass a number in a unit you name, such as `x.value_in(mV)` with a `Float64` parameter"
                    .into(),
            ),
        )),
        Ty::Ref { mutable: true, .. } => Some((
            "E1201",
            format!(
                "`{shown}` can't cross to JavaScript: it could keep the reference and change the value later"
            ),
            Some("pass the value, or return what changed".into()),
        )),
        Ty::Owned(_) => Some((
            "E1201",
            format!("`{shown}` can't cross to JavaScript: it holds a pool slot that Aether must give back"),
            None,
        )),
        Ty::Slot(..) => Some((
            "E1201",
            format!("`{shown}` can't cross to JavaScript: it holds a trait object"),
            None,
        )),
        Ty::Box(..) => Some((
            "E1201",
            format!("`{shown}` can't cross to JavaScript: it holds heap memory that Aether must free"),
            None,
        )),
        Ty::Ref { inner, .. } => match &**inner {
            Ty::Slice(e) if matches!(**e, Ty::Int(i) if i != IntTy::Size) || matches!(**e, Ty::Float(_)) => {
                if ret {
                    Some((
                        "E1201",
                        format!(
                            "returning `{shown}` to JavaScript would let it keep a borrow after the call"
                        ),
                        None,
                    ))
                } else {
                    None
                }
            }
            _ => later("passing"),
        },
        _ => later(if ret { "returning" } else { "passing" }),
    }
}
