//! Attributes (SPEC.md 3.11) and `@derive` (SPEC 5.6): where each
//! attribute may go, which derives a type has, and what supports them.

use std::collections::HashMap;

use aether_diag::Diagnostic;
use aether_resolve::{DefId, DefKind, FileId, Program, Resolution};
use aether_syntax::Span;
use aether_syntax::ast::*;

use crate::lower::{Bound, ItemSig, Types};
use crate::ty::Ty;

/// A system's execution profile (`@profile`, SPEC 7.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    /// Real-time tasks with priorities and deadlines, on a board.
    Realtime,
    /// A web page: tasks run on the browser's event loop.
    WasmBrowser,
    /// A program that owns a computer, or a share of one: servers,
    /// databases, tools. Real-time tasks are allowed, but their timing is
    /// advisory; it adds declared heaps (from M3, sitting 83).
    Native,
}

impl Profile {
    /// As `@profile(...)` writes it.
    pub fn attr_name(self) -> &'static str {
        match self {
            Profile::Realtime => "realtime",
            Profile::WasmBrowser => "wasm_browser",
            Profile::Native => "native",
        }
    }

    /// As messages, reports and `aether.toml` write it.
    pub fn name(self) -> &'static str {
        match self {
            Profile::Realtime => "realtime",
            Profile::WasmBrowser => "wasm-browser",
            Profile::Native => "native",
        }
    }

    fn parse(name: &str) -> Option<Profile> {
        match name {
            "realtime" => Some(Profile::Realtime),
            "wasm_browser" => Some(Profile::WasmBrowser),
            "native" => Some(Profile::Native),
            _ => None,
        }
    }

    /// The profile a system's attributes give it: `realtime` when it has
    /// none or a malformed one, which `check_attributes` reports.
    pub fn of(attrs: &[Attribute]) -> Profile {
        attrs
            .iter()
            .filter(|a| a.name.name == "profile")
            .find_map(|a| match &a.args[..] {
                [Arg { name: None, value }] => match &value.kind {
                    ExprKind::Name(id) => Profile::parse(&id.name),
                    _ => None,
                },
                _ => None,
            })
            .unwrap_or(Profile::Realtime)
    }
}

/// The profile of a program: its first system's (all of them share it).
pub fn program_profile(program: &Program) -> Option<Profile> {
    let system = program
        .files
        .iter()
        .flat_map(|f| &f.ast.items)
        .find_map(|item| match item.kind {
            ItemKind::System { .. } => Some(Profile::of(&item.attrs)),
            _ => None,
        });
    // A program without systems that talks to JavaScript is a module for a
    // web page (SPEC D.5).
    system.or_else(|| uses_js(program).then_some(Profile::WasmBrowser))
}

/// Whether a program declares `extern "js"` functions or `@export(js)`.
pub fn uses_js(program: &Program) -> bool {
    program.files.iter().flat_map(|f| &f.ast.items).any(js_item)
}

/// An `extern "js"` function or an `@export(js)` function.
pub fn js_item(item: &Item) -> bool {
    match &item.kind {
        ItemKind::Fn(f) => f.extern_js || item.attrs.iter().any(|a| a.name.name == "export"),
        _ => false,
    }
}

/// The language's own traits: what `@derive` can give a type, and what a
/// type parameter's built-in bounds promise (SPEC F.7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trait {
    Copy,
    Eq,
    Debug,
    /// For `HashMap` keys (SPEC E.6).
    Hash,
    /// `<`, `<=`, `>` and `>=`: numbers, quantities, characters and
    /// instants. Not derivable.
    Ord,
    /// `+`, `-`, `*`, `/`, `%` and negation, each giving the same type:
    /// integers and floats. Not derivable.
    Numeric,
    /// `T.default()` (SPEC F.7): zero, `false`, `None`, and structs that
    /// derive it or `impl Default`.
    Default,
}

impl Trait {
    pub fn name(self) -> &'static str {
        match self {
            Trait::Copy => "Copy",
            Trait::Eq => "Eq",
            Trait::Debug => "Debug",
            Trait::Hash => "Hash",
            Trait::Ord => "Ord",
            Trait::Numeric => "Numeric",
            Trait::Default => "Default",
        }
    }

    /// The built-in trait a bound names.
    pub fn bound(name: &str) -> Option<Trait> {
        Some(match name {
            "Ord" => Trait::Ord,
            "Numeric" => Trait::Numeric,
            _ => return Trait::parse(name),
        })
    }

    /// What a bound gives besides itself: a number is also `Copy`, `Eq`,
    /// `Ord` and `Debug`.
    pub fn implies(self, other: Trait) -> bool {
        self == other
            || (self == Trait::Numeric
                && matches!(other, Trait::Copy | Trait::Eq | Trait::Ord | Trait::Debug))
    }

    fn parse(name: &str) -> Option<Trait> {
        Some(match name {
            "Copy" => Trait::Copy,
            "Eq" => Trait::Eq,
            "Debug" => Trait::Debug,
            "Hash" => Trait::Hash,
            "Default" => Trait::Default,
            _ => return None,
        })
    }
}

/// A type's derives, with where each was written.
pub type Derives = Vec<(Trait, Span)>;

/// The attributes of M1, and the kinds of item each goes on.
const PLACES: &[(&str, &[&str])] = &[
    ("profile", &["system"]),
    ("budget", &["system"]),
    ("wcet", &["task"]),
    ("executor", &["task"]),
    ("derive", &["struct", "enum"]),
    ("repr", &["enum"]),
    ("fault", &["enum"]),
    ("ccsds", &["packet"]),
    ("js", &["`extern \"js\"` block"]),
    ("export", &["function"]),
];

fn kind_name(kind: &ItemKind) -> &'static str {
    match kind {
        ItemKind::Const { .. } => "constant",
        ItemKind::ComptimeAssert(_) => "`comptime assert`",
        ItemKind::TypeAlias { .. } => "type alias",
        ItemKind::Struct { .. } => "struct",
        ItemKind::Enum { .. } => "enum",
        ItemKind::Fn(f) if f.extern_js => "`extern \"js\"` block",
        ItemKind::Fn(_) => "function",
        ItemKind::System { .. } => "system",
        ItemKind::Device { .. } => "device",
        ItemKind::Board { .. } => "board",
        ItemKind::Packet { .. } => "packet",
        ItemKind::Extend { trait_: Some(_), .. } => "`impl`",
        ItemKind::Extend { .. } => "`extend`",
        ItemKind::Trait { .. } => "trait",
        ItemKind::AssocType { .. } => "associated type",
        ItemKind::Error => "item",
    }
}

fn article(what: &str) -> &'static str {
    if what
        .trim_start_matches('`')
        .starts_with(['a', 'e', 'i', 'o', 'u'])
    {
        "an"
    } else {
        "a"
    }
}

struct Attrs<'a> {
    program: &'a Program,
    file: FileId,
    diags: Vec<Diagnostic>,
}

impl Attrs<'_> {
    fn error(&mut self, span: Span, code: &'static str, message: String, label: &str) -> usize {
        let diag = Diagnostic::error(message).with_code(code);
        self.diags
            .push(self.program.file(self.file).source.primary(diag, span, label));
        self.diags.len() - 1
    }

    /// Labels `span` in diagnostic `index`, as a secondary place.
    fn label(&mut self, index: usize, span: Span, text: &str) {
        let d = std::mem::replace(&mut self.diags[index], Diagnostic::error(""));
        self.diags[index] = self.program.file(self.file).source.secondary(d, span, text);
    }

    fn add(&mut self, index: usize, f: impl FnOnce(Diagnostic) -> Diagnostic) {
        let d = std::mem::replace(&mut self.diags[index], Diagnostic::error(""));
        self.diags[index] = f(d);
    }

    /// `@default_alloc(h)` (SPEC E.7): once, before the file's first item,
    /// naming a heap.
    fn default_alloc(&mut self, attrs: &[Attribute], first: bool) {
        let mut given = false;
        for a in attrs.iter().filter(|a| a.name.name == "default_alloc") {
            if !first {
                let i = self.error(
                    a.span,
                    "E0115",
                    "`@default_alloc` goes at the top of the file".into(),
                    "not at the top",
                );
                self.add(i, |d| {
                    d.note("it applies to the whole file, so it comes before the first item")
                });
                continue;
            }
            if given {
                self.error(
                    a.span,
                    "E0115",
                    "`@default_alloc` is given twice".into(),
                    "given again here",
                );
                continue;
            }
            given = true;
            let heap = match &a.args[..] {
                [Arg { name: None, value }] => match &value.kind {
                    ExprKind::Name(id) => Some(id),
                    _ => None,
                },
                _ => None,
            };
            match heap {
                Some(h) if crate::lower::heap_policies(self.program).contains_key(&h.name) => {}
                Some(h) => {
                    let i = self.error(
                        h.span,
                        "E0111",
                        format!("there is no heap `{}`", h.name),
                        "not a heap",
                    );
                    self.add(i, |d| {
                        d.help(
                            "declare it in the system: `heap main: Heap<limit = 64 MiB, exhausted = raise>`",
                        )
                    });
                }
                None => {
                    let i = self.error(
                        a.span,
                        "E0202",
                        "`@default_alloc` takes the name of a heap".into(),
                        "expected one heap",
                    );
                    self.add(i, |d| d.help("write it as `@default_alloc(main)`"));
                }
            }
        }
    }

    /// Checks the attributes on one item or task, `what` being its kind.
    fn place(&mut self, attrs: &[Attribute], what: &str) {
        let mut seen: Vec<&str> = Vec::new();
        for a in attrs {
            let name = a.name.name.as_str();
            // It's about the file, not the item it's written before; it's
            // checked in `check_attributes`.
            if name == "default_alloc" {
                continue;
            }
            let Some((_, places)) = PLACES.iter().find(|p| p.0 == name) else {
                let i = self.error(
                    a.name.span,
                    "E0190",
                    format!("the attribute `@{name}` is not supported yet"),
                    "not an attribute yet",
                );
                self.add(i, |d| {
                    d.note("the attributes are `@profile`, `@budget`, `@wcet`, `@derive`, `@repr`, `@fault`, `@ccsds`, `@js`, `@export`, `@executor` and `@default_alloc`")
                });
                continue;
            };
            if !places.contains(&what) {
                let i = self.error(
                    a.span,
                    "E0115",
                    format!("`@{name}` is not allowed on {} {what}", article(what)),
                    "not allowed here",
                );
                let goes = places.join(" or ");
                self.add(i, |d| {
                    d.note(format!("`@{name}` goes on {} {goes}", article(goes.as_str())))
                });
                continue;
            }
            if seen.contains(&name) {
                self.error(
                    a.span,
                    "E0115",
                    format!("`@{name}` is given twice"),
                    "given again here",
                );
                continue;
            }
            seen.push(name);
            match name {
                "profile" => self.profile(a),
                "derive" => self.derive_names(a),
                "js" => self.js_module(a),
                "export" => self.export(a),
                _ => {}
            }
        }
    }

    fn profile(&mut self, a: &Attribute) {
        let value = match &a.args[..] {
            [Arg { name: None, value }] => match &value.kind {
                ExprKind::Name(id) => Some(id),
                _ => None,
            },
            _ => None,
        };
        match value {
            Some(id) if Profile::parse(&id.name).is_some() => {}
            Some(id) => {
                let i = self.error(
                    id.span,
                    "E0190",
                    format!("the profile `{}` is not supported yet", id.name),
                    "not supported",
                );
                self.add(i, |d| {
                    d.note("the profiles are `realtime`, `wasm_browser` and `native`")
                });
            }
            None => {
                self.error(
                    a.span,
                    "E0115",
                    "`@profile` takes one profile name, as in `@profile(realtime)`".into(),
                    "malformed",
                );
            }
        }
    }

    /// `@js(module = "./file.js")`: where an `extern "js"` block's functions
    /// are, relative to the source file.
    fn js_module(&mut self, a: &Attribute) {
        let ok = matches!(&a.args[..], [Arg { name: Some(n), value }]
            if n.name == "module" && matches!(&value.kind, ExprKind::Str(s) if s.ends_with(".js") || s.ends_with(".mjs")));
        if !ok {
            let i = self.error(
                a.span,
                "E0115",
                "`@js` takes the JavaScript module, as in `@js(module = \"./chart.js\")`".into(),
                "malformed",
            );
            self.add(i, |d| {
                d.note("the module is a `.js` or `.mjs` file, relative to this source file")
            });
        }
    }

    /// `@export(js)`.
    fn export(&mut self, a: &Attribute) {
        let ok = matches!(&a.args[..], [Arg { name: None, value }]
            if matches!(&value.kind, ExprKind::Name(id) if id.name == "js"));
        if !ok {
            let i = self.error(
                a.span,
                "E0115",
                "`@export` takes where to export to: `@export(js)`".into(),
                "malformed",
            );
            self.add(i, |d| {
                d.note("JavaScript is the only place functions can be exported to so far")
            });
        }
    }

    /// `E0407`: a system's `ThreadPerCore` executor and the tasks on it
    /// (SPEC E.20). One executor, in a native system, of a valid type;
    /// `@executor(name)` names it, on an async task; and no channels or
    /// pools, since the cores share nothing.
    fn executors(&mut self, profile: Profile, members: &[SystemMember]) {
        let mut declared: Option<&aether_syntax::ast::Ident> = None;
        for m in members {
            let SystemMember::Executor { name, ty, span } = m else {
                continue;
            };
            if profile != Profile::Native {
                let i = self.error(
                    *span,
                    "E1203",
                    format!(
                        "executors are for native programs, but the system's profile is `{}`",
                        profile.name()
                    ),
                    "not in this profile",
                );
                self.add(i, |d| d.help("use `@profile(native)` on the system"));
                continue;
            }
            if let Some(first) = declared {
                let i = self.error(
                    name.span,
                    "E0407",
                    "a system has one executor so far".into(),
                    "a second executor",
                );
                self.label(i, first.span, "the first");
                self.add(i, |d| d.help("put the tasks on every core on the first one"));
                continue;
            }
            if let Err(why) = executor_cores(ty) {
                let i = self.error(ty.span, "E0407", why.into(), "not a `ThreadPerCore` executor");
                self.add(i, |d| {
                    d.help("write `executor cores: ThreadPerCore<cores = all>`, or a number of cores")
                });
            }
            declared = Some(name);
        }
        for m in members {
            if let SystemMember::Task(t) = m {
                for a in t.attrs.iter().filter(|a| a.name.name == "executor") {
                    let named = match a.args.as_slice() {
                        [arg] if arg.name.is_none() => match &arg.value.kind {
                            ExprKind::Name(n) => Some(n),
                            _ => None,
                        },
                        _ => None,
                    };
                    let Some(n) = named else {
                        let i = self.error(
                            a.span,
                            "E0407",
                            "`@executor` takes the executor's name: `@executor(cores)`".into(),
                            "malformed",
                        );
                        self.add(i, |d| {
                            d.note(
                                "the system declares it, as in `executor cores: ThreadPerCore<cores = all>`",
                            )
                        });
                        continue;
                    };
                    match declared {
                        Some(e) if e.name == n.name => {}
                        _ => {
                            let i = self.error(
                                n.span,
                                "E0407",
                                format!("the system has no executor `{}`", n.name),
                                "not an executor of this system",
                            );
                            self.add(i, |d| {
                                d.help(
                                    "declare it in the system: `executor cores: ThreadPerCore<cores = all>`",
                                )
                            });
                            continue;
                        }
                    }
                    if !matches!(t.release, Release::Async) {
                        let i = self.error(
                            a.span,
                            "E0407",
                            format!(
                                "`@executor` is for async tasks, and `{}` is periodic",
                                t.name.name
                            ),
                            "not an async task",
                        );
                        self.add(i, |d| d.help("make it an `async task`"));
                    }
                }
            }
        }
        let named = |ty: &Type, n: &str| matches!(&ty.kind, TypeKind::Path { segments, .. } if segments.len() == 1 && segments[0].name == n);
        let per_core = |ty: &Type| named(ty, "PerCore");
        // `PerCore<Replies<...>>`.
        let replies = |ty: &Type| matches!(&ty.kind, TypeKind::Path { args, .. } if per_core(ty) && matches!(args.first(), Some(GenericArg::Type(t)) if named(t, "Replies")));
        // Reply slots are on every core (SPEC E.22).
        for m in members {
            if let SystemMember::Channel { name, ty, .. } = m
                && matches!(&ty.kind, TypeKind::Path { segments, .. } if segments.len() == 1 && segments[0].name == "Replies")
            {
                let i = self.error(
                    ty.span,
                    "E0407",
                    format!("`{}` is reply slots, which each core has its own of", name.name),
                    "not inside `PerCore`",
                );
                self.add(i, |d| d.help("write `PerCore<Replies<T, slots = N>>`"));
            }
        }
        let Some(exec) = declared else {
            // A channel between cores needs cores.
            for m in members {
                if let SystemMember::Channel { name, ty, .. } = m
                    && per_core(ty)
                {
                    let i = self.error(
                        name.span,
                        "E0407",
                        format!("`{}` is per core, but the system has no executor", name.name),
                        "one for each core",
                    );
                    let help = if replies(ty) {
                        "declare one: `executor cores: ThreadPerCore<cores = all>`"
                    } else {
                        "declare one: `executor cores: ThreadPerCore<cores = all>`, or use a plain `Channel`"
                    };
                    self.add(i, |d| d.help(help));
                }
            }
            return;
        };
        for m in members {
            let (name, what) = match m {
                SystemMember::Channel { ty, .. } if per_core(ty) || named(ty, "Replies") => continue,
                SystemMember::Channel { name, .. } => (name, "channel"),
                SystemMember::Pool { name, .. } => (name, "pool"),
                _ => continue,
            };
            let i = self.error(
                name.span,
                "E0407",
                format!("a system with an executor can't have a {what} yet"),
                "shared between tasks",
            );
            self.label(i, exec.span, "the executor");
            self.add(i, |d| {
                d.note("each core runs in its own process, with its own copy of everything, so a channel or pool can't join tasks on different cores")
                    .help("for a channel, use one per core: `PerCore<Channel<...>>`")
            });
        }
    }

    /// `E0406`: real-time clauses on a task in profile `wasm-browser`,
    /// whose tasks run on the browser's event loop.
    fn browser_task(&mut self, t: &TaskDecl) {
        let wcet = t
            .attrs
            .iter()
            .find(|a| a.name.name == "wcet")
            .map(|a| (a.span, "@wcet"));
        let clauses = [
            t.priority.as_ref().map(|e| (e.span, "priority")),
            t.deadline.as_ref().map(|e| (e.span, "deadline")),
            wcet,
        ];
        for (span, what) in clauses.into_iter().flatten() {
            let i = self.error(
                span,
                "E0406",
                format!("`{what}` is for real-time tasks, which profile `wasm-browser` doesn't have"),
                "not in a web page",
            );
            self.add(i, |d| {
                d.note("in a web page, tasks run one at a time on the browser's event loop, as soon as it gets to them; nothing can promise a deadline")
                    .help(format!("remove `{what}`"))
            });
        }
    }

    /// An async task in a native program runs in the background, below
    /// every real-time task, without a deadline (SPEC E.11).
    fn native_async_task(&mut self, t: &TaskDecl) {
        let wcet = t
            .attrs
            .iter()
            .find(|a| a.name.name == "wcet")
            .map(|a| (a.span, "@wcet"));
        let clauses = [
            t.priority.as_ref().map(|e| (e.span, "priority")),
            t.deadline.as_ref().map(|e| (e.span, "deadline")),
            wcet,
        ];
        for (span, what) in clauses.into_iter().flatten() {
            let i = self.error(
                span,
                "E0406",
                format!(
                    "`{what}` is for real-time tasks; `{}` is an async task",
                    t.name.name
                ),
                "not on an async task",
            );
            self.add(i, |d| {
                d.note("async tasks run in the background, when no real-time task is ready, so nothing can promise a deadline")
                    .help(format!("remove `{what}`, or make the task periodic"))
            });
        }
    }

    fn derive_names(&mut self, a: &Attribute) {
        let mut seen = Vec::new();
        for arg in &a.args {
            let ExprKind::Name(id) = &arg.value.kind else {
                self.error(
                    arg.value.span,
                    "E0115",
                    "`@derive` takes names, as in `@derive(Copy, Eq)`".into(),
                    "not a name",
                );
                continue;
            };
            if Trait::parse(&id.name).is_none() {
                let i = self.error(
                    id.span,
                    "E0190",
                    format!("deriving `{}` is not supported yet", id.name),
                    "not derivable",
                );
                self.add(i, |d| {
                    d.note("types can derive `Copy`, `Eq`, `Debug`, `Hash` and `Default`")
                });
            } else if seen.contains(&id.name) {
                self.error(
                    id.span,
                    "E0115",
                    format!("`{}` is derived twice", id.name),
                    "again here",
                );
            } else {
                seen.push(id.name.clone());
            }
        }
    }
}

/// Checks where every attribute is written, and that each system has
/// `@profile(realtime)`.
pub fn check_attributes(program: &Program) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let mut first_profile: Option<(Profile, String)> = None;
    for (f, file) in program.files.iter().enumerate() {
        let mut cx = Attrs {
            program,
            file: FileId(f as u32),
            diags: Vec::new(),
        };
        for (n, item) in file.ast.items.iter().enumerate() {
            cx.default_alloc(&item.attrs, n == 0);
            cx.place(&item.attrs, kind_name(&item.kind));
            match &item.kind {
                ItemKind::Extend { items, .. } => {
                    for m in items {
                        cx.place(&m.attrs, kind_name(&m.kind));
                    }
                }
                ItemKind::System { name, members } => {
                    let profile = Profile::of(&item.attrs);
                    match first_profile {
                        None => first_profile = Some((profile, name.name.clone())),
                        Some((p, ref other))
                            if p != profile && item.attrs.iter().any(|a| a.name.name == "profile") =>
                        {
                            let i = cx.error(
                                name.span,
                                "E0115",
                                format!(
                                    "the system `{}` has profile `{}`, but `{other}` has `{}`",
                                    name.name,
                                    profile.name(),
                                    p.name()
                                ),
                                "a different profile",
                            );
                            cx.add(i, |d| {
                                d.note("a program is built for one target, so its systems share a profile")
                            });
                        }
                        Some(_) => {}
                    }
                    cx.executors(profile, members);
                    for m in members {
                        match m {
                            SystemMember::Heap { name, .. } if profile == Profile::Realtime => {
                                let i = cx.error(
                                    name.span,
                                    "E0403",
                                    format!("heaps aren't available in profile `{}`", profile.name()),
                                    "a heap",
                                );
                                cx.add(i, |d| {
                                    d.note("heaps can grow without a fixed bound, so they're for `@profile(native)` and `@profile(wasm_browser)`")
                                        .help("in a real-time system, use a `pool` with a fixed number of slots")
                                });
                            }
                            SystemMember::Task(t) if profile == Profile::WasmBrowser => cx.browser_task(t),
                            SystemMember::Task(t)
                                if profile == Profile::Native && matches!(t.release, Release::Async) =>
                            {
                                cx.native_async_task(t)
                            }
                            SystemMember::Task(t) if matches!(t.release, Release::Async) => {
                                let i = cx.error(
                                    t.name.span,
                                    "E0190",
                                    format!(
                                        "async tasks are not supported in profile `{}` yet",
                                        profile.name()
                                    ),
                                    "async task",
                                );
                                cx.add(i, |d| {
                                    d.note("async tasks run in web pages and native programs, `@profile(wasm_browser)` and `@profile(native)`")
                                        .help("in a real-time system, use a periodic task at a low priority")
                                });
                            }
                            _ => {}
                        }
                    }
                    if !item.attrs.iter().any(|a| a.name.name == "profile") {
                        let i = cx.error(
                            name.span,
                            "E0115",
                            format!("the system `{}` needs `@profile(realtime)`", name.name),
                            "no profile",
                        );
                        cx.add(i, |d| {
                            d.help("write `@profile(realtime)` on the line before `system`")
                        });
                    }
                    for m in members {
                        if let SystemMember::Task(t) = m {
                            cx.place(&t.attrs, "task");
                        }
                    }
                }
                _ => {}
            }
        }
        // `E0110`: a web page has no board.
        if program_profile(program) == Some(Profile::WasmBrowser) {
            for import in &file.ast.imports {
                if import.path.first().is_some_and(|p| p.name == "boards") {
                    let module: Vec<&str> = import.path.iter().take(2).map(|p| p.name.as_str()).collect();
                    let span = Span {
                        lo: import.path[0].span.lo,
                        hi: import.path[module.len() - 1].span.hi,
                    };
                    let i = cx.error(
                        span,
                        "E0110",
                        format!(
                            "module `{}` is not available in profile `wasm-browser`",
                            module.join(".")
                        ),
                        "requires profile `realtime`",
                    );
                    cx.add(i, |d| {
                        d.note("a web page has no hardware")
                            .help("share the portable code (types, packets, unit conversions) in a module both programs import")
                    });
                }
            }
        }
        diags.extend(cx.diags);
    }
    diags
}

/// The derives written on each struct and enum.
pub fn derives(program: &Program, res: &Resolution) -> HashMap<DefId, Derives> {
    let mut out = HashMap::new();
    for (i, def) in res.defs.iter().enumerate() {
        if !matches!(def.kind, DefKind::Struct | DefKind::Enum) {
            continue;
        }
        let Some(path) = def.item else { continue };
        let item = &program.file(path.file).ast.items[path.index];
        let mut list = Vec::new();
        for a in item.attrs.iter().filter(|a| a.name.name == "derive") {
            for arg in &a.args {
                if let ExprKind::Name(id) = &arg.value.kind
                    && let Some(t) = Trait::parse(&id.name)
                {
                    list.push((t, id.span));
                }
            }
        }
        out.insert(DefId(i as u32), list);
    }
    out
}

/// Does a type support `Copy`, `Eq`, `Debug` or `Hash` (SPEC 5.6, E.6)?
/// Outside generic code: a type parameter supports nothing.
pub fn supports(types: &Types, res: &Resolution, t: &Ty, tr: Trait) -> bool {
    supports_in(types, res, &[], t, tr)
}

/// [`supports`] in a generic function, whose type parameters promise what
/// `params` (its signature's bounds) says (SPEC F.7).
pub fn supports_in(types: &Types, res: &Resolution, params: &[Vec<Bound>], t: &Ty, tr: Trait) -> bool {
    let supports = |t: &Ty, tr: Trait| supports_in(types, res, params, t, tr);
    let all = |ts: &[Ty]| ts.iter().all(|t| supports(t, tr));
    // Only numbers and the like are ordered or numeric.
    match tr {
        Trait::Ord => {
            return match t {
                Ty::Int(_)
                | Ty::Float(_)
                | Ty::Char
                | Ty::Quantity(_)
                | Ty::Instant
                | Ty::Range { .. }
                | Ty::Never
                | Ty::Var(..)
                | Ty::Error => true,
                Ty::Param { index, .. } => bounded(params, *index, tr),
                _ => false,
            };
        }
        Trait::Numeric => {
            return match t {
                Ty::Int(_) | Ty::Float(_) | Ty::Never | Ty::Var(..) | Ty::Error => true,
                Ty::Param { index, .. } => bounded(params, *index, tr),
                _ => false,
            };
        }
        // Zero, `false`, `'\0'`, `None`, and what's made of them.
        Trait::Default => {
            return match t {
                Ty::Int(_)
                | Ty::Float(_)
                | Ty::Bool
                | Ty::Char
                | Ty::Quantity(_)
                | Ty::Option(_)
                | Ty::Never
                | Ty::Var(..)
                | Ty::Error
                | Ty::Value(_) => true,
                Ty::Tuple(ts) => all(ts),
                Ty::Array(x, _) => supports(x, tr),
                // Empty, which allocates nothing (SPEC F.7).
                Ty::Vec(..) | Ty::Ring(..) | Ty::List(..) | Ty::Text(_) | Ty::Map(..) => true,
                Ty::Adt(id, args) => {
                    res.default_impls.contains_key(id)
                        || (types
                            .derives
                            .get(id)
                            .is_some_and(|d| d.iter().any(|(x, _)| *x == tr))
                            && all(args))
                }
                Ty::Param { index, .. } => bounded(params, *index, tr),
                _ => false,
            };
        }
        _ => {}
    }
    match t {
        // Floats aren't keys: `NaN` isn't equal to itself.
        Ty::Float(_) | Ty::Quantity(_) if tr == Trait::Hash => false,
        Ty::Int(_)
        | Ty::Float(_)
        | Ty::Bool
        | Ty::Char
        | Ty::Str
        | Ty::Instant
        | Ty::Quantity(_)
        | Ty::Range { .. }
        | Ty::Std(_)
        | Ty::Never
        | Ty::Var(..)
        | Ty::Error => true,
        Ty::Tuple(ts) => all(ts),
        Ty::Array(x, _) | Ty::Option(x) | Ty::Full(x) | Ty::OutOfMemory(x) => supports(x, tr),
        Ty::Result(a, b) => supports(a, tr) && supports(b, tr),
        Ty::Ref { mutable, inner } => match tr {
            Trait::Copy => !mutable,
            _ => supports(inner, tr),
        },
        Ty::Slice(x) | Ty::Vec(x, _) | Ty::Ring(x, _) | Ty::Owned(x) | Ty::Box(x, _) => {
            tr == Trait::Debug && supports(x, tr)
        }
        // A generic type's derive holds for an instance when each type
        // argument supports the trait too.
        Ty::Adt(id, args) => {
            types
                .derives
                .get(id)
                .is_some_and(|d| d.iter().any(|(x, _)| *x == tr))
                && all(args)
        }
        // The SimSat error enums derive all three (Appendix B); peripherals
        // and the board derive nothing.
        Ty::Builtin(id) => matches!(res.def(*id).name.as_str(), "AdcError" | "UartError"),
        Ty::Channel { .. }
        | Ty::Pool(..)
        | Ty::Heap { .. }
        | Ty::TaskGroup(_)
        | Ty::PerCore(_)
        | Ty::Replies(..)
        | Ty::Executor
        | Ty::Endpoint { .. }
        | Ty::Drain(_)
        | Ty::Iter(_)
        | Ty::Scope
        | Ty::Dyn(_)
        | Ty::Slot(..) => false,
        // A list owns its buffer, so it moves; printing one comes later.
        Ty::Text(_) => matches!(tr, Trait::Eq | Trait::Hash),
        Ty::List(..) | Ty::Map(..) => false,
        // A function is a code address: it copies, but two functions
        // can't be compared or printed.
        Ty::Fn { .. } => tr == Trait::Copy,
        // A type parameter promises what its bounds say: without them its
        // values move, and can't be compared or printed.
        Ty::Param { index, .. } => bounded(params, *index, tr),
        // A constant argument isn't a value's type.
        Ty::Value(_) => true,
    }
}

/// Whether the `index`th type parameter's bounds give `tr`.
fn bounded(params: &[Vec<Bound>], index: u32, tr: Trait) -> bool {
    params
        .get(index as usize)
        .is_some_and(|b| b.iter().any(|b| matches!(b, Bound::Builtin(x) if x.implies(tr))))
}

/// `E0304`: a derive on a type with a field that doesn't support it.
pub fn check_derives(program: &Program, res: &Resolution, types: &Types) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for (id, list) in &types.derives {
        let def = res.def(*id);
        let Some(path) = def.item else { continue };
        let file = program.file(path.file);
        // Each field or payload: its description, written type span and type.
        let mut fields: Vec<(String, Span, Ty)> = Vec::new();
        match (&file.ast.items[path.index].kind, types.items.get(id)) {
            (ItemKind::Struct { fields: fs, .. }, Some(ItemSig::Struct(sigs))) => {
                for (f, s) in fs.iter().zip(sigs) {
                    fields.push((format!("its field `{}`", f.name.name), f.ty.span, s.ty.clone()));
                }
            }
            (ItemKind::Enum { variants, .. }, Some(ItemSig::Enum(sigs))) => {
                for (v, s) in variants.iter().zip(sigs) {
                    for (t, ty) in v.payload.iter().zip(&s.payload) {
                        fields.push((
                            format!("its variant `{}` carries", v.name.name),
                            t.span,
                            ty.clone(),
                        ));
                    }
                }
            }
            _ => continue,
        }
        // Type parameters are checked where the type is used, with its
        // arguments; here they support everything, as `Ty::Error` does.
        let anything = vec![Ty::Error; crate::lower::type_params(program, res, *id).len()];
        let is_enum = matches!(file.ast.items[path.index].kind, ItemKind::Enum { .. });
        for (tr, at) in list {
            // No variant is the obvious default.
            if *tr == Trait::Default && is_enum {
                let diag = Diagnostic::error(format!("the enum `{}` can't derive `Default`", def.name))
                    .with_code("E0304");
                let diag = file
                    .source
                    .primary(diag, *at, "an enum has no default variant")
                    .help(format!(
                        "implement it, choosing the variant: `impl Default for {} {{ fn default() -> {} {{ ... }} }}`",
                        def.name, def.name
                    ));
                diags.push(diag);
                continue;
            }
            for (what, span, ty) in &fields {
                if supports(types, res, &ty.subst(&anything), *tr) {
                    continue;
                }
                let shown = ty.display(res);
                let n = tr.name();
                let message = if what.ends_with("carries") {
                    format!("`{}` derives `{n}`, but {what} `{shown}`", def.name)
                } else {
                    format!("`{}` derives `{n}`, but {what} is `{shown}`", def.name)
                };
                let diag = Diagnostic::error(message).with_code("E0304");
                let mut diag = file
                    .source
                    .primary(diag, *span, format!("`{shown}` is not `{n}`"));
                diag = file.source.secondary(diag, *at, format!("`{n}` derived here"));
                diag = match ty {
                    Ty::Adt(inner, _) if res.def(*inner).item.is_some() => {
                        diag.help(format!("add `{n}` to the `@derive` of `{shown}`"))
                    }
                    _ => diag.note(format!(
                        "every field of a type that derives `{n}` must be `{n}` too"
                    )),
                };
                diags.push(diag);
            }
        }
    }
    diags
}

/// How many cores a `ThreadPerCore` executor runs on (SPEC E.20).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cores {
    /// `cores = all`: one per processor the program may use.
    All,
    N(u32),
}

/// The cores of `executor name: ThreadPerCore<cores = N>`, with `N` a
/// whole number from 1 to 1024 or `all`; what's wrong otherwise.
pub fn executor_cores(ty: &aether_syntax::ast::Type) -> Result<Cores, &'static str> {
    use aether_syntax::ast::{GenericArg, TypeKind};
    let TypeKind::Path { segments, args } = &ty.kind else {
        return Err("an executor's type is `ThreadPerCore<cores = N>`");
    };
    if segments.len() != 1 || segments[0].name != "ThreadPerCore" {
        return Err("the only executor so far is `ThreadPerCore<cores = N>`");
    }
    let [GenericArg::Named { name, value }] = args.as_slice() else {
        return Err("`ThreadPerCore` takes one argument, `cores = N` or `cores = all`");
    };
    if name.name != "cores" {
        return Err("`ThreadPerCore` takes one argument, `cores = N` or `cores = all`");
    }
    let mut value = value;
    while let ExprKind::Paren(inner) = &value.kind {
        value = inner;
    }
    match &value.kind {
        ExprKind::Name(n) if n.name == "all" => Ok(Cores::All),
        ExprKind::Number(aether_syntax::token::Number::Int(v @ 1..=1024)) => Ok(Cores::N(*v as u32)),
        _ => Err("`cores` is a whole number from 1 to 1024, or `all`"),
    }
}
