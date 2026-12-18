//! `aether query`: answers an editor's questions about one position in a
//! file (SPEC 12.5). The file may be unsaved (`--stdin`) and may have
//! errors: whatever the resolver and the type checker found is used.
//!
//! - `aether query hover <file> <offset>` prints `{"contents": markdown,
//!   "range": ...}` for the name or expression at byte `offset`, or `null`.
//! - `aether query definition <file> <offset>` prints `{"file": path,
//!   "range": ...}` where the name at `offset` is declared, or `null`.
//!
//! - `aether query complete <file> <offset>` prints a list of
//!   `{"label", "kind", "detail", "docs", "group"}`: what could be typed at
//!   `offset` (in `complete`).
//! - `aether query symbols <file>` prints the file's outline (in
//!   `symbols`).
//!
//! A range is `{"start": [line, column], "end": [line, column]}`, 1-based,
//! with columns in characters.

mod complete;
mod symbols;

pub use symbols::symbols;

use std::panic::{AssertUnwindSafe, catch_unwind};

use aether_diag::json_str;
use aether_resolve::{DefKind, FileId, LocalKind, Program, RealFs, Res, Resolution};
use aether_syntax::ast::{Expr, ExprKind, Ident, Item, ItemKind, SystemMember};
use aether_syntax::token::TokenKind;
use aether_syntax::visit::{self, Visitor};
use aether_syntax::{SourceFile, Span};
use aether_types::{ItemSig, Ty, Types};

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
    let name = file.replace('\\', "/");
    if kind == "complete" {
        return Ok(complete::complete(&name, text, offset));
    }
    let a = analyse(SourceFile::new(name, text));
    let entry = FileId(0);
    Ok(match kind {
        "hover" => hover(&a, entry, offset).unwrap_or_else(|| "null".into()),
        "definition" => definition(&a, entry, offset).unwrap_or_else(|| "null".into()),
        _ => {
            return Err(format!(
                "unknown query `{kind}`: `hover`, `definition` or `complete`"
            ));
        }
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
    let Some((_, r)) = target(a, file, offset) else {
        // A field: where its struct declares it.
        let (at, span) = field_site(a, file, offset)?;
        let source = &a.program.file(at).source;
        return Some(format!(
            "{{\"file\": {}, \"range\": {}}}",
            json_str(&source.name),
            range(source, span)
        ));
    };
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
        None if member_hover(a, file, offset).is_some() => member_hover(a, file, offset)?,
        None if keyword_at(source, offset).is_some() => keyword_at(source, offset)?,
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
        Res::Prelude(p) => {
            let mut out = code(&format!("built-in {}", p.name));
            if let Some(about) = prelude_doc(p.name) {
                out = format!("{out}\n\n---\n\n{about}");
            }
            Some(out)
        }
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

/// What's under the cursor that names a member rather than an item: a
/// method's or field's name after `.`, or a field in a struct literal.
enum Member {
    /// `receiver.name(...)`: the receiver's key.
    Method(Span, Ident),
    /// `base.name`
    Field(Span, Ident),
    /// `Reading { name: ... }`: the literal's key.
    Init(Span, Ident),
}

struct Finder {
    offset: u32,
    found: Option<Member>,
}

impl Visitor for Finder {
    fn visit_expr(&mut self, e: &Expr) {
        let at = |i: &Ident| i.span.lo <= self.offset && self.offset <= i.span.hi;
        match &e.kind {
            ExprKind::MethodCall { receiver, name, .. } if at(name) => {
                self.found = Some(Member::Method(receiver.span, name.clone()));
            }
            ExprKind::Field { base, name } if at(name) => {
                self.found = Some(Member::Field(base.span, name.clone()));
            }
            ExprKind::Struct { fields, .. } => {
                if let Some(f) = fields.iter().find(|f| at(&f.name)) {
                    self.found = Some(Member::Init(e.span, f.name.clone()));
                }
            }
            _ => {}
        }
        visit::walk_expr(self, e);
    }
}

fn walk_items(v: &mut Finder, items: &[Item]) {
    for item in items {
        match &item.kind {
            ItemKind::Fn(decl) => v.visit_block(&decl.body),
            ItemKind::Extend { items, .. } | ItemKind::Trait { items, .. } => walk_items(v, items),
            ItemKind::Const { value, .. } => v.visit_expr(value),
            ItemKind::System { members, .. } => {
                for m in members {
                    match m {
                        SystemMember::Task(t) => {
                            for o in &t.owns {
                                v.visit_expr(&o.value);
                            }
                            for s in &t.state {
                                v.visit_expr(&s.value);
                            }
                            v.visit_block(&t.body);
                        }
                        SystemMember::Board { value, .. } => v.visit_expr(value),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
}

fn member_at(a: &Analysis, file: FileId, offset: u32) -> Option<Member> {
    let mut f = Finder { offset, found: None };
    walk_items(&mut f, &a.program.file(file).ast.items);
    f.found
}

/// The type of the expression with span `span`, through references and
/// owning pointers.
fn value_type(a: &Analysis, file: FileId, span: Span) -> Option<Ty> {
    let mut t = a.types.as_ref()?.exprs.get(&(file, span.lo, span.hi))?.clone();
    while let Ty::Ref { inner, .. } | Ty::Owned(inner) | Ty::Box(inner, _) = t {
        t = *inner;
    }
    Some(t)
}

/// A struct's field: its declared type, where it's declared, and its docs.
fn field(a: &Analysis, t: &Ty, name: &str) -> Option<(String, FileId, Span)> {
    let (res, types) = (a.res.as_ref()?, a.types.as_ref()?);
    let Ty::Adt(id, args) = t else { return None };
    let Some(ItemSig::Struct(fields)) = types.items.get(id) else {
        return None;
    };
    let sig = fields.iter().find(|f| f.name == name)?;
    let path = res.def(*id).item?;
    let ItemKind::Struct { fields: decl, .. } = &a.program.file(path.file).ast.items[path.index].kind else {
        return None;
    };
    let d = decl.iter().find(|f| f.name.name == name)?;
    let shown = format!("{}: {}", name, sig.ty.subst(args).display(res));
    Some((shown, path.file, d.name.span))
}

fn member_hover(a: &Analysis, file: FileId, offset: u32) -> Option<(Span, String)> {
    let res = a.res.as_ref()?;
    let types = a.types.as_ref()?;
    match member_at(a, file, offset)? {
        Member::Method(receiver, name) => {
            let t = value_type(a, file, receiver)?;
            let sig = aether_types::check::Builtins { types, res }.signature(&t, &name.name)?;
            Some((name.span, format!("{}\n\n_on `{}`_", code(&sig), t.display(res))))
        }
        Member::Field(base, name) | Member::Init(base, name) => {
            let t = value_type(a, file, base)?;
            let (shown, at, span) = field(a, &t, &name.name)?;
            let mut out = format!("{}\n\n_field of `{}`_", code(&shown), t.display(res));
            let source = &a.program.file(at).source;
            // A field's own `///` lines, if it starts its line; otherwise
            // they'd be the struct's.
            let start = line_start(source, span.lo as usize);
            let alone = source.text[start..span.lo as usize].trim().is_empty();
            let docs = if alone { docs(source, start) } else { String::new() };
            if !docs.is_empty() {
                out = format!("{out}\n\n---\n\n{docs}");
            }
            Some((name.span, out))
        }
    }
}

fn field_site(a: &Analysis, file: FileId, offset: u32) -> Option<(FileId, Span)> {
    let (Member::Field(base, name) | Member::Init(base, name)) = member_at(a, file, offset)? else {
        return None;
    };
    let t = value_type(a, file, base)?;
    let (_, at, span) = field(a, &t, &name.name)?;
    Some((at, span))
}

fn line_start(source: &SourceFile, at: usize) -> usize {
    source.text[..at].rfind('\n').map_or(0, |i| i + 1)
}

/// A keyword, or one of the words that are keywords only in their place
/// (`every`, `deadline`, ...), under the cursor.
fn keyword_at(source: &SourceFile, offset: u32) -> Option<(Span, String)> {
    let (tokens, _) = aether_syntax::lexer::lex(source);
    let t = tokens
        .iter()
        .find(|t| t.span.lo <= offset && offset < t.span.hi)?;
    let word = match &t.kind {
        TokenKind::Keyword(k) => k.as_str().to_string(),
        TokenKind::Ident(w) => w.clone(),
        _ => return None,
    };
    let about = keyword_doc(&word)?;
    Some((t.span, format!("{}\n\n---\n\n{about}", code(&word))))
}

fn keyword_doc(word: &str) -> Option<&'static str> {
    Some(match word {
        "fn" => "Declares a function. `uses` lists its effects; `async fn` makes one that can wait.",
        "let" => "Binds a name that can't be reassigned.",
        "var" => "Binds a name that can be reassigned and mutably borrowed.",
        "const" => "A value worked out by the compiler.",
        "struct" => "Declares a type with named fields.",
        "enum" => "Declares a type that is one of several variants, each with an optional payload.",
        "trait" => "Declares methods that types implement with `impl`.",
        "impl" => "Implements a trait for a type: `impl Shape for Square { ... }`.",
        "extend" => "Adds methods to a type: `extend Reading { ... }`.",
        "type" => "Names a type (`type Celsius16 = ...`), or declares an associated type in a trait.",
        "system" => "The program's tasks and what they share: channels, pools, heaps and the board.",
        "task" => "Code the scheduler runs: `every 100 ms`, on a channel, or (`async`) on the event loop.",
        "every" => "A periodic task's period: `task t every 100 ms`.",
        "deadline" => "How long after its release a task must finish; a miss is counted and reported.",
        "priority" => "A task's priority, `0` to `255`: a higher number runs first.",
        "owns" => "A peripheral or value that belongs to this task alone.",
        "state" => "A task's value that lives from one activation to the next.",
        "channel" => "A bounded queue between tasks: `Channel<T, capacity = N, overflow = P>`.",
        "pool" => "Fixed slots for values handed between tasks: `Pool<T, N>`.",
        "heap" => "A limited heap for `List`, `Text`, `HashMap` and `Box` (native and web programs).",
        "uses" => "The effects a function may have: `hw`, `io`, `alloc`, `block`, `raise(F)`, ...",
        "raise" => "Raises a fault, which ends the task's activation and is recorded.",
        "async" => "A function or task that can wait with `.await`.",
        "await" => "Waits for a future without blocking the other tasks.",
        "match" => "Chooses by pattern; every case must be covered.",
        "if" => "Runs a block when a condition holds; `if let` matches a pattern.",
        "else" => "The block that runs when the `if` doesn't.",
        "while" => "Repeats while a condition holds; `bound N` caps it for the timing analysis.",
        "for" => "Repeats for each element of a range, array, slice or collection.",
        "loop" => "Repeats until `break`.",
        "bound" => "The most times a loop may run, so its time can be worked out.",
        "break" => "Leaves the innermost loop.",
        "continue" => "Goes to the next turn of the innermost loop.",
        "return" => "Leaves the function with a value.",
        "import" => "Brings a module into scope: `import net.tcp`.",
        "pub" => "Visible to other modules.",
        "packet" => "A CCSDS packet type: fields with wire types, encoded and decoded by the compiler.",
        "device" => "A memory-mapped peripheral's registers.",
        "dyn" => "A trait object: any type that implements the trait, called through a table of its methods.",
        "where" => "Bounds on type parameters, after the signature.",
        "and" | "or" | "not" => "Boolean operators.",
        "as" => "Converts between numeric types when no value can be lost.",
        "in" => "Names the heap a collection uses (`List<T, in main>`), or what a `for` loop runs over.",
        "self" => "The value a method is called on.",
        "Self" => "The type an `impl` or `extend` block is for, or in a trait, the implementing type.",
        "true" | "false" => "The two `Bool` values.",
        "min_interval" => "The shortest time between two releases of a task triggered by a channel.",
        _ => return None,
    })
}

fn prelude_doc(name: &str) -> Option<&'static str> {
    Some(match name {
        "Int8" | "Int16" | "Int32" | "Int64" | "UInt8" | "UInt16" | "UInt32" | "UInt64" => {
            "A fixed-size integer. Overflow is checked and faults (`ArithmeticFault`)."
        }
        "Int" => "The default integer type, `Int32`.",
        "Size" => "An unsigned integer the size of an address, for lengths and indexes.",
        "Float32" | "Float64" | "Float" => "An IEEE 754 float. `Float` is `Float32`.",
        "Bool" => "`true` or `false`.",
        "Char" => "A Unicode scalar value; `as UInt32` gives its code.",
        "Str" => "A borrowed, immutable string; literals live in flash.",
        "Instant" => "A point in time from `clock.now()`.",
        "Option" => "`Some(value)` or `None`. `T?` is short for `Option<T>`.",
        "Result" => "`Ok(value)` or `Err(error)`. `?` passes an `Err` up.",
        "Vec" => {
            "A list with a fixed capacity, `Vec<T, N>`, kept in place. `push` returns `Err(Full(x))` when full."
        }
        "Ring" => "A ring buffer, `Ring<T, N>`: `push_overwrite` drops the oldest when full.",
        "Channel" => "A bounded queue between tasks, declared in a system.",
        "Pool" => {
            "Fixed slots, `Pool<T, N>`; `take(x)` gives an `Owned<T>` that returns its slot when dropped."
        }
        "Owned" => "A value in a pool slot, given back when dropped.",
        "Heap" => "A limited heap, `Heap<limit = 64 KiB, exhausted = raise>`, for native and web programs.",
        "List" => "A growable list in a heap: `List<T, in main>`.",
        "Text" => "A growable string in a heap: `Text<in main>`.",
        "HashMap" => "A hash map in a heap: `HashMap<K, V, in main>`.",
        "Box" => "One value in a heap: `Box<T, in main>`, or `Box<dyn Trait, in main>`.",
        "Slot" => "A trait object kept in place in `N` bytes, with no heap: `Slot<dyn Trait, N>`.",
        "Full" => "What a full `Vec` or channel gives back: the value that didn't fit.",
        "log" => "Log lines: `log.info(\"{x}\")`, `log.warn`, `log.error`, `log.debug`.",
        "clock" => "The system clock: `clock.now()`.",
        "thread" => "Scoped threads on native programs: `thread.scope(|s| { s.spawn(...) })`.",
        _ => return None,
    })
}
