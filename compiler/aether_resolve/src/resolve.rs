//! Name resolution: what every name in a program refers to.
//!
//! Four passes over the loaded program:
//!
//! 1. collect each module's items;
//! 2. bind imports;
//! 3. attach `extend` functions to their types;
//! 4. walk every item, resolving names in types, expressions and patterns
//!    with a stack of local scopes.
//!
//! What a name *after a dot* means usually depends on types (`r.temp`,
//! `adc.read`, `Mode.Nominal`, `Ring.new`), so that is left to the type
//! checker. The one exception is a module: `sensors.read` is resolved here.

use std::collections::{BTreeMap, HashMap};

use aether_diag::Diagnostic;
use aether_syntax::Span;
use aether_syntax::ast::*;

use crate::builtins::{self, BuiltinItemKind, Prelude, PreludeKind};
use crate::program::{FileId, ModuleId, ModuleSource, Program};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DefId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LocalId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefKind {
    Const,
    TypeAlias,
    Struct,
    Enum,
    Fn,
    /// A function in `extend owner { ... }`.
    Method {
        owner: DefId,
    },
    System,
    Device,
    Board,
    Packet,
    /// `trait Shape { ... }`.
    Trait,
    /// A method signature in a trait.
    TraitMethod {
        trait_: DefId,
    },
    /// A member of a standard module.
    Builtin(BuiltinItemKind),
}

impl DefKind {
    pub fn describe(self) -> &'static str {
        match self {
            DefKind::Const => "constant",
            DefKind::TypeAlias => "type alias",
            DefKind::Struct => "struct",
            DefKind::Enum => "enum",
            DefKind::Fn => "function",
            DefKind::Method { .. } => "method",
            DefKind::System => "system",
            DefKind::Device => "device",
            DefKind::Board => "board",
            DefKind::Packet => "packet",
            DefKind::Trait => "trait",
            DefKind::TraitMethod { .. } => "trait method",
            DefKind::Builtin(BuiltinItemKind::Type) => "built-in type",
            DefKind::Builtin(BuiltinItemKind::Fn) => "built-in function",
        }
    }

    fn is_type(self) -> bool {
        matches!(
            self,
            DefKind::TypeAlias
                | DefKind::Struct
                | DefKind::Enum
                | DefKind::Device
                | DefKind::Board
                | DefKind::Packet
                | DefKind::Builtin(BuiltinItemKind::Type)
        )
    }
}

/// Where an item is in the AST: `files[file].ast.items[index]`, and for a
/// method, `items[member]` of that `extend`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemPath {
    pub file: FileId,
    pub index: usize,
    pub member: Option<usize>,
}

/// An `impl Trait for Type` block.
#[derive(Clone, Copy, Debug)]
pub struct Impl {
    pub trait_: DefId,
    pub owner: DefId,
    pub file: FileId,
    /// The block's index in the file's items.
    pub index: usize,
}

/// `T.Output` in a function: the associated type `name` that `trait_`
/// declares, for the type parameter `param`. Each is a hidden type
/// parameter of the function, after its written ones.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssocParam {
    pub param: u32,
    pub trait_: DefId,
    pub name: String,
}

/// A module-level definition.
#[derive(Clone, Debug)]
pub struct Def {
    pub name: String,
    pub kind: DefKind,
    pub module: ModuleId,
    pub is_pub: bool,
    /// The declaring file and the name's span; `None` for built-ins.
    pub site: Option<(FileId, Span)>,
    pub item: Option<ItemPath>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalKind {
    /// A `let`, `var` or pattern binding.
    Binding {
        mutable: bool,
    },
    Param,
    /// A system's channel or pool.
    Channel,
    Pool,
    /// A system's heap (profile `native`).
    Heap,
    /// A system's executor (SPEC E.20): `cores.id()`.
    Executor,
    /// A task's `owns` or `state` name. Both are mutable in the body.
    Owns,
    State,
    /// A function's type parameter: `T` in `fn first<T>(...)`, the
    /// `index`th. It names a type, not a value.
    TypeParam {
        index: u32,
    },
    /// A constant parameter: `N` in `fn sum<const N: Size>(...)`, the
    /// `index`th of the item's parameters. It's a value, and can stand
    /// where a constant goes in a type.
    ConstParam {
        index: u32,
    },
}

impl LocalKind {
    pub fn describe(self) -> &'static str {
        match self {
            LocalKind::Binding { mutable: false } => "let",
            LocalKind::Binding { mutable: true } => "var",
            LocalKind::Param => "parameter",
            LocalKind::Channel => "channel",
            LocalKind::Pool => "pool",
            LocalKind::Heap => "heap",
            LocalKind::Executor => "executor",
            LocalKind::Owns => "owns",
            LocalKind::State => "state",
            LocalKind::TypeParam { .. } => "type parameter",
            LocalKind::ConstParam { .. } => "constant parameter",
        }
    }
}

/// A name declared inside an item: a binding, a parameter, or a system's
/// or task's name.
#[derive(Clone, Debug)]
pub struct Local {
    pub name: String,
    pub kind: LocalKind,
    pub file: FileId,
    pub span: Span,
}

/// What a name refers to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Res {
    Def(DefId),
    Module(ModuleId),
    Prelude(Prelude),
    Local(LocalId),
    /// `self` in a method.
    SelfValue,
    /// `Self` in `extend T`: the type `T`.
    SelfType(DefId),
    /// `board` in a system's `owns` clause or `board =` item.
    Board,
    /// A name whose definition had an error (a failed import). It's
    /// compatible with everything, so nothing else is reported about it.
    Error,
}

/// One entry in a module's namespace.
#[derive(Clone, Copy, Debug)]
pub struct Binding {
    pub res: Res,
    /// Where the name was bound: the item's name, or the name in an import.
    pub site: Option<(FileId, Span)>,
}

/// The result of name resolution.
#[derive(Default)]
pub struct Resolution {
    pub defs: Vec<Def>,
    pub locals: Vec<Local>,
    /// Each module's own items, by name. Other modules see the `pub` ones.
    pub items: Vec<HashMap<String, DefId>>,
    /// Each module's namespace: its items plus its imports.
    pub scopes: Vec<HashMap<String, Binding>>,
    /// Functions added to a type with `extend` or `impl`, and a trait's
    /// method signatures.
    pub methods: HashMap<DefId, Vec<DefId>>,
    /// Each `impl Trait for Type` block.
    pub impls: Vec<Impl>,
    /// `impl Default for Type`, the one built-in trait a type implements
    /// with `impl` (SPEC F.7): its methods are the type's, like `extend`'s.
    /// Keyed by the type.
    pub default_impls: HashMap<DefId, (FileId, usize)>,
    /// Each trait's associated types (`type Output`), by name.
    pub trait_types: HashMap<DefId, Vec<String>>,
    /// Each `impl`'s `type Output = Celsius`, keyed by trait and type: type
    /// aliases whose item is a member of the block.
    pub impl_types: HashMap<(DefId, DefId), Vec<DefId>>,
    /// Each function's associated types of its type parameters (`T.Output`),
    /// which are its last type parameters, in order (SPEC F.8).
    pub assoc_params: HashMap<DefId, Vec<AssocParam>>,
    /// Every resolved name, keyed by file and span. Declarations of locals
    /// are included: a local's own span maps to itself.
    names: BTreeMap<(FileId, u32, u32), Res>,
}

impl Resolution {
    pub fn def(&self, id: DefId) -> &Def {
        &self.defs[id.0 as usize]
    }

    pub fn local(&self, id: LocalId) -> &Local {
        &self.locals[id.0 as usize]
    }

    /// The innermost resolved name whose span holds byte `offset` of
    /// `file`, for an editor's hover and go to definition.
    pub fn name_at(&self, file: FileId, offset: u32) -> Option<(Span, Res)> {
        self.names
            .range((file, 0, 0)..=(file, offset, u32::MAX))
            .filter(|(k, _)| k.1 <= offset && offset <= k.2)
            .min_by_key(|(k, _)| k.2 - k.1)
            .map(|(k, r)| (Span::new(k.1 as usize, k.2 as usize), *r))
    }

    /// The definition declared with its name at `span` in `file`.
    pub fn def_at(&self, file: FileId, span: Span) -> Option<DefId> {
        self.defs
            .iter()
            .position(|d| d.site == Some((file, span)))
            .map(|i| DefId(i as u32))
    }

    /// What the name at `span` in `file` refers to.
    pub fn get(&self, file: FileId, span: Span) -> Option<Res> {
        self.names.get(&(file, span.lo, span.hi)).copied()
    }

    /// Every resolved name in source order.
    pub fn names(&self) -> impl Iterator<Item = (FileId, Span, Res)> + '_ {
        self.names
            .iter()
            .map(|(&(f, lo, hi), &r)| (f, Span::new(lo as usize, hi as usize), r))
    }

    /// Every resolved name inside `span` in `file`, in source order.
    pub fn names_in(&self, file: FileId, span: Span) -> impl Iterator<Item = (Span, Res)> + '_ {
        self.names
            .range((file, span.lo, 0)..=(file, span.hi, u32::MAX))
            .filter(move |(k, _)| k.2 <= span.hi)
            .map(|(&(_, lo, hi), &r)| (Span::new(lo as usize, hi as usize), r))
    }

    fn record(&mut self, file: FileId, span: Span, res: Res) {
        self.names.insert((file, span.lo, span.hi), res);
    }

    fn new_def(&mut self, def: Def) -> DefId {
        self.defs.push(def);
        DefId(self.defs.len() as u32 - 1)
    }
}

/// Resolves every name in a loaded program.
pub fn resolve(program: &Program) -> (Resolution, Vec<Diagnostic>) {
    let mut cx = Ctx {
        program,
        res: Resolution::default(),
        diags: Vec::new(),
        extend_owner: HashMap::new(),
    };
    cx.collect_items();
    cx.bind_imports();
    cx.collect_methods();
    for (i, file) in program.files.iter().enumerate() {
        let mut w = Walker::new(&mut cx, FileId(i as u32), file.module);
        for (index, item) in file.ast.items.iter().enumerate() {
            w.item(item, index);
        }
    }
    (cx.res, cx.diags)
}

struct Ctx<'p> {
    program: &'p Program,
    res: Resolution,
    diags: Vec<Diagnostic>,
    /// The type each `extend` item attaches to, by (file, item index).
    extend_owner: HashMap<(FileId, usize), Option<DefId>>,
}

/// The name an item declares, and its kind.
fn item_name(kind: &ItemKind) -> Option<(&Ident, DefKind)> {
    Some(match kind {
        ItemKind::Const { name, .. } => (name, DefKind::Const),
        ItemKind::TypeAlias { name, .. } => (name, DefKind::TypeAlias),
        ItemKind::Struct { name, .. } => (name, DefKind::Struct),
        ItemKind::Enum { name, .. } => (name, DefKind::Enum),
        ItemKind::Fn(f) => (&f.name, DefKind::Fn),
        ItemKind::System { name, .. } => (name, DefKind::System),
        ItemKind::Device { name, .. } => (name, DefKind::Device),
        ItemKind::Board { name, .. } => (name, DefKind::Board),
        ItemKind::Packet { name, .. } => (name, DefKind::Packet),
        ItemKind::Trait { name, .. } => (name, DefKind::Trait),
        ItemKind::ComptimeAssert(_)
        | ItemKind::Extend { .. }
        | ItemKind::AssocType { .. }
        | ItemKind::Error => {
            return None;
        }
    })
}

impl Ctx<'_> {
    fn error(&mut self, file: FileId, span: Span, code: &'static str, message: String, label: &str) -> usize {
        let diag = Diagnostic::error(message).with_code(code);
        let diag = self.program.file(file).source.primary(diag, span, label);
        self.diags.push(diag);
        self.diags.len() - 1
    }

    fn secondary(&mut self, index: usize, file: FileId, span: Span, label: &str) {
        let diag = std::mem::replace(&mut self.diags[index], Diagnostic::error(""));
        self.diags[index] = self.program.file(file).source.secondary(diag, span, label);
    }

    /// Reports `name` declared twice. The later of the two sites gets the
    /// primary label.
    fn duplicate(&mut self, file: FileId, first: Span, again: Span, what: &str, name: &str) {
        let (first, again) = if again.lo < first.lo {
            (again, first)
        } else {
            (first, again)
        };
        let i = self.error(
            file,
            again,
            "E0113",
            format!("{what} `{name}` is defined more than once"),
            "defined again here",
        );
        self.secondary(i, file, first, "first defined here");
    }

    /// Adds a name to a module's namespace, reporting a clash.
    fn bind(&mut self, module: ModuleId, name: &str, binding: Binding) {
        let scope = &mut self.res.scopes[module.0 as usize];
        match scope.get(name) {
            Some(old) => {
                if let (Some((file, first)), Some((_, again))) = (old.site, binding.site) {
                    self.duplicate(file, first, again, "the name", name);
                }
            }
            None => {
                scope.insert(name.to_string(), binding);
            }
        }
    }

    fn collect_items(&mut self) {
        let program = self.program;
        self.res.items = vec![HashMap::new(); program.modules.len()];
        self.res.scopes = vec![HashMap::new(); program.modules.len()];
        for (m, module) in program.modules.iter().enumerate() {
            let module_id = ModuleId(m as u32);
            match module.source {
                ModuleSource::Builtin(b) => {
                    for &(name, kind) in b.items {
                        let id = self.res.new_def(Def {
                            name: name.to_string(),
                            kind: DefKind::Builtin(kind),
                            module: module_id,
                            is_pub: true,
                            site: None,
                            item: None,
                        });
                        self.res.items[m].insert(name.to_string(), id);
                        self.res.scopes[m].insert(
                            name.to_string(),
                            Binding {
                                res: Res::Def(id),
                                site: None,
                            },
                        );
                    }
                }
                ModuleSource::File(file) => {
                    for (index, item) in program.file(file).ast.items.iter().enumerate() {
                        let Some((name, kind)) = item_name(&item.kind) else {
                            continue;
                        };
                        if name.name.is_empty() {
                            continue;
                        }
                        let id = self.res.new_def(Def {
                            name: name.name.clone(),
                            kind,
                            module: module_id,
                            is_pub: item.is_pub,
                            site: Some((file, name.span)),
                            item: Some(ItemPath {
                                file,
                                index,
                                member: None,
                            }),
                        });
                        let site = Some((file, name.span));
                        if self.res.scopes[m].contains_key(&name.name) {
                            self.bind(
                                module_id,
                                &name.name,
                                Binding {
                                    res: Res::Def(id),
                                    site,
                                },
                            );
                        } else {
                            self.res.items[m].insert(name.name.clone(), id);
                            self.bind(
                                module_id,
                                &name.name,
                                Binding {
                                    res: Res::Def(id),
                                    site,
                                },
                            );
                        }
                    }
                }
            }
        }
    }

    /// The `pub`-checked member `name` of another module, reporting errors.
    fn member(&mut self, file: FileId, from: ModuleId, target: ModuleId, name: &Ident) -> Res {
        let program = self.program;
        let module_name = &program.module(target).name;
        match self.res.items[target.0 as usize].get(&name.name).copied() {
            Some(id) => {
                let def = self.res.def(id);
                if !def.is_pub && target != from {
                    let kind = def.kind.describe();
                    let i = self.error(
                        file,
                        name.span,
                        "E0114",
                        format!("{kind} `{}` is private", name.name),
                        &format!("private to module `{module_name}`"),
                    );
                    let diag = std::mem::replace(&mut self.diags[i], Diagnostic::error(""));
                    self.diags[i] = diag.help(format!(
                        "mark it `pub` in `{module_name}` to use it from other modules"
                    ));
                }
                Res::Def(id)
            }
            None => {
                let candidates: Vec<String> = self.res.items[target.0 as usize].keys().cloned().collect();
                let i = self.error(
                    file,
                    name.span,
                    "E0111",
                    format!("cannot find `{}` in module `{module_name}`", name.name),
                    "not found",
                );
                if let Some(s) = similar(&name.name, candidates.iter().map(String::as_str)) {
                    let diag = std::mem::replace(&mut self.diags[i], Diagnostic::error(""));
                    self.diags[i] = diag.help(format!("a similar name exists: `{s}`"));
                }
                Res::Error
            }
        }
    }

    fn bind_imports(&mut self) {
        let program = self.program;
        for (f, file) in program.files.iter().enumerate() {
            let file_id = FileId(f as u32);
            for (import, target) in file.ast.imports.iter().zip(&file.imports) {
                if import.names.is_empty() {
                    let Some(last) = import.path.last() else { continue };
                    let res = target.map_or(Res::Error, Res::Module);
                    self.res.record(file_id, last.span, res);
                    self.bind(
                        file.module,
                        &last.name,
                        Binding {
                            res,
                            site: Some((file_id, last.span)),
                        },
                    );
                    continue;
                }
                for name in &import.names {
                    if name.name.is_empty() {
                        continue;
                    }
                    let res = match *target {
                        Some(t) => {
                            let r = self.member(file_id, file.module, t, name);
                            // In an import list, a missing item is an
                            // import error (SPEC 3.1).
                            if r == Res::Error
                                && let Some(d) = self.diags.last_mut()
                            {
                                d.code = Some("E0112");
                            }
                            r
                        }
                        None => Res::Error,
                    };
                    self.res.record(file_id, name.span, res);
                    self.bind(
                        file.module,
                        &name.name,
                        Binding {
                            res,
                            site: Some((file_id, name.span)),
                        },
                    );
                }
            }
        }
    }

    fn collect_methods(&mut self) {
        let program = self.program;
        for (f, file) in program.files.iter().enumerate() {
            let file_id = FileId(f as u32);
            for (index, item) in file.ast.items.iter().enumerate() {
                if let ItemKind::Trait { name, items, .. } = &item.kind {
                    self.trait_methods(file_id, file.module, index, name, items);
                    continue;
                }
                let ItemKind::Extend {
                    ty, items, trait_, ..
                } = &item.kind
                else {
                    continue;
                };
                let block = if trait_.is_some() { "impl" } else { "extend" };
                let owner = self.extend_target(file_id, file.module, ty, block);
                self.extend_owner.insert((file_id, index), owner);
                let Some(owner) = owner else { continue };
                self.res.record(file_id, ty.span, Res::Def(owner));
                // `impl Default for T`: the language's trait, unless the
                // module declares its own.
                let default = trait_.as_ref().is_some_and(|t| {
                    t.name == "Default" && !self.res.scopes[file.module.0 as usize].contains_key("Default")
                });
                if default {
                    if self.res.default_impls.contains_key(&owner) {
                        let t = trait_.as_ref().expect("an `impl`");
                        self.error(
                            file_id,
                            t.span,
                            "E0113",
                            format!("`Default` is implemented for `{}` more than once", ty.name),
                            "implemented again",
                        );
                        continue;
                    }
                    self.res.default_impls.insert(owner, (file_id, index));
                }
                let implements = trait_
                    .as_ref()
                    .filter(|_| !default)
                    .and_then(|t| self.impl_trait(file_id, file.module, t));
                // An `impl`'s methods are as visible as the trait, and
                // `Default`'s as the type.
                let trait_pub = implements.is_some_and(|t| self.res.def(t).is_pub)
                    || (default && self.res.def(owner).is_pub);
                if let (Some(t), Some(trait_)) = (trait_, implements) {
                    if let Some(prev) = self
                        .res
                        .impls
                        .iter()
                        .find(|i| i.trait_ == trait_ && i.owner == owner)
                        .copied()
                    {
                        let first = match &program.file(prev.file).ast.items[prev.index].kind {
                            ItemKind::Extend { trait_: Some(t), .. } => t.span,
                            _ => t.span,
                        };
                        let i = self.error(
                            file_id,
                            t.span,
                            "E0113",
                            format!("`{}` is implemented for `{}` more than once", t.name, ty.name),
                            "implemented again",
                        );
                        if prev.file == file_id {
                            self.secondary(i, file_id, first, "first implemented here");
                        }
                        // `impl Into<Int32>` and `impl Into<Bool>` (SPEC
                        // F.14).
                        if let ItemKind::Trait { generics, .. } =
                            &self.res.def(trait_).item.map_or(&ItemKind::Error, |p| {
                                &program.file(p.file).ast.items[p.index].kind
                            })
                            && !generics.is_empty()
                        {
                            let d = std::mem::replace(&mut self.diags[i], Diagnostic::error(""));
                            self.diags[i] = d.note(
                                "a type implements a generic trait once for now, whatever its arguments",
                            );
                        }
                        // Its methods would only repeat the error.
                        continue;
                    } else {
                        self.res.impls.push(Impl {
                            trait_,
                            owner,
                            file: file_id,
                            index,
                        });
                    }
                }
                for (member, m) in items.iter().enumerate() {
                    if let (ItemKind::TypeAlias { name, .. }, Some(trait_)) = (&m.kind, implements) {
                        let list = self.res.impl_types.entry((trait_, owner)).or_default();
                        let earlier = list
                            .iter()
                            .map(|&d| &self.res.defs[d.0 as usize])
                            .find(|d| d.name == name.name)
                            .and_then(|d| d.site);
                        if let Some((_, first)) = earlier {
                            self.duplicate(file_id, first, name.span, "the associated type", &name.name);
                            continue;
                        }
                        let id = self.res.new_def(Def {
                            name: name.name.clone(),
                            kind: DefKind::TypeAlias,
                            module: file.module,
                            is_pub: trait_pub,
                            site: Some((file_id, name.span)),
                            item: Some(ItemPath {
                                file: file_id,
                                index,
                                member: Some(member),
                            }),
                        });
                        self.res.impl_types.entry((trait_, owner)).or_default().push(id);
                        continue;
                    }
                    let ItemKind::Fn(decl) = &m.kind else { continue };
                    if decl.name.name.is_empty() {
                        continue;
                    }
                    // Across every `extend` and `impl` of the type.
                    let earlier = self.res.methods.get(&owner).and_then(|ms| {
                        ms.iter()
                            .map(|&m| self.res.def(m))
                            .find(|d| d.name == decl.name.name)
                            .and_then(|d| d.site)
                    });
                    if let Some((first_file, first)) = earlier {
                        if first_file == file_id {
                            self.duplicate(file_id, first, decl.name.span, "the method", &decl.name.name);
                        } else {
                            self.error(
                                file_id,
                                decl.name.span,
                                "E0113",
                                format!("the method `{}` is defined more than once", decl.name.name),
                                "defined again",
                            );
                        }
                        continue;
                    }
                    let id = self.res.new_def(Def {
                        name: decl.name.name.clone(),
                        kind: DefKind::Method { owner },
                        module: file.module,
                        is_pub: m.is_pub || trait_pub,
                        site: Some((file_id, decl.name.span)),
                        item: Some(ItemPath {
                            file: file_id,
                            index,
                            member: Some(member),
                        }),
                    });
                    self.res.methods.entry(owner).or_default().push(id);
                }
            }
        }
    }

    /// A trait's method signatures, as definitions listed under the trait
    /// in `methods`.
    fn trait_methods(
        &mut self,
        file_id: FileId,
        module: ModuleId,
        index: usize,
        name: &Ident,
        items: &[Item],
    ) {
        let Some(trait_) = self.res.def_at(file_id, name.span) else {
            return;
        };
        let mut seen: HashMap<String, Span> = HashMap::new();
        let mut types: HashMap<String, Span> = HashMap::new();
        for (member, m) in items.iter().enumerate() {
            if let ItemKind::AssocType { name, .. } = &m.kind {
                if let Some(&first) = types.get(&name.name) {
                    self.duplicate(file_id, first, name.span, "the associated type", &name.name);
                } else {
                    types.insert(name.name.clone(), name.span);
                    self.res
                        .trait_types
                        .entry(trait_)
                        .or_default()
                        .push(name.name.clone());
                }
                continue;
            }
            let ItemKind::Fn(decl) = &m.kind else { continue };
            if decl.name.name.is_empty() {
                continue;
            }
            if let Some(&first) = seen.get(&decl.name.name) {
                self.duplicate(file_id, first, decl.name.span, "the method", &decl.name.name);
                continue;
            }
            seen.insert(decl.name.name.clone(), decl.name.span);
            let id = self.res.new_def(Def {
                name: decl.name.name.clone(),
                kind: DefKind::TraitMethod { trait_ },
                module,
                is_pub: self.res.def(trait_).is_pub,
                site: Some((file_id, decl.name.span)),
                item: Some(ItemPath {
                    file: file_id,
                    index,
                    member: Some(member),
                }),
            });
            self.res.methods.entry(trait_).or_default().push(id);
        }
    }

    /// The trait of `impl Trait for T`. The language's own traits are
    /// derived or hold by themselves, so they can't be implemented.
    fn impl_trait(&mut self, file: FileId, module: ModuleId, t: &Ident) -> Option<DefId> {
        let known = self.res.scopes[module.0 as usize].contains_key(&t.name);
        let name = t.name.as_str();
        if !known && (BOUND_TRAITS.contains(&name) || LATER_TRAITS.contains(&name)) {
            let i = self.error(
                file,
                t.span,
                "E0190",
                format!("the built-in trait `{name}` can't be implemented with `impl`"),
                "a built-in trait",
            );
            let help = match name {
                "Copy" | "Eq" | "Debug" | "Hash" => format!("derive it: write `@derive({name})` on the type"),
                "Ord" => "`Ord` holds for numbers, quantities, characters and instants; other types can't have it yet".into(),
                "Numeric" => "`Numeric` holds for integers and floats; other types can't have it yet".into(),
                _ => format!("`{name}` isn't in the language yet"),
            };
            let diag = std::mem::replace(&mut self.diags[i], Diagnostic::error(""));
            self.diags[i] = diag.help(help);
            return None;
        }
        self.trait_name(file, module, t)
    }

    fn trait_name(&mut self, file: FileId, module: ModuleId, t: &Ident) -> Option<DefId> {
        if t.name.is_empty() {
            return None;
        }
        match self.res.scopes[module.0 as usize].get(&t.name).map(|b| b.res) {
            Some(Res::Def(id)) if self.res.def(id).kind == DefKind::Trait => {
                self.res.record(file, t.span, Res::Def(id));
                Some(id)
            }
            Some(Res::Def(id)) => {
                let kind = self.res.def(id).kind.describe();
                self.error(
                    file,
                    t.span,
                    "E0111",
                    format!("`{}` is a {kind}, not a trait", t.name),
                    "not a trait",
                );
                None
            }
            Some(_) => None,
            None => {
                let i = self.error(
                    file,
                    t.span,
                    "E0111",
                    format!("cannot find trait `{}` in this module", t.name),
                    "not found",
                );
                let traits: Vec<String> = self.res.scopes[module.0 as usize]
                    .iter()
                    .filter(|(_, b)| matches!(b.res, Res::Def(d) if self.res.def(d).kind == DefKind::Trait))
                    .map(|(n, _)| n.clone())
                    .collect();
                if let Some(s) = similar(&t.name, traits.iter().map(String::as_str)) {
                    let diag = std::mem::replace(&mut self.diags[i], Diagnostic::error(""));
                    self.diags[i] = diag.help(format!("a similar name exists: `{s}`"));
                }
                None
            }
        }
    }

    /// The struct or enum `extend ty` (or `impl ... for ty`, with `block`
    /// "impl") adds to; it must be declared in the same module (SPEC 3.7).
    fn extend_target(&mut self, file: FileId, module: ModuleId, ty: &Ident, block: &str) -> Option<DefId> {
        if ty.name.is_empty() {
            return None;
        }
        let binding = self.res.scopes[module.0 as usize].get(&ty.name).copied();
        let res = binding
            .map(|b| b.res)
            .or_else(|| builtins::prelude(&ty.name).map(Res::Prelude));
        match res {
            Some(Res::Def(id)) if self.res.def(id).module == module => {
                let kind = self.res.def(id).kind;
                if matches!(kind, DefKind::Struct | DefKind::Enum) {
                    return Some(id);
                }
                self.error(
                    file,
                    ty.span,
                    "E0190",
                    format!("`{block}` on a {} is not supported yet", kind.describe()),
                    "only structs and enums can have methods added",
                );
                None
            }
            Some(Res::Prelude(_)) => {
                self.error(
                    file,
                    ty.span,
                    "E0190",
                    format!("`{block}` on a built-in type is not supported yet"),
                    "a built-in type",
                );
                None
            }
            Some(Res::Def(_)) => {
                self.error(
                    file,
                    ty.span,
                    "E0190",
                    format!("`{block}` on a type from another module is not supported yet"),
                    "declared outside this module",
                );
                None
            }
            Some(Res::Error) => None,
            Some(_) | None => {
                let i = self.error(
                    file,
                    ty.span,
                    "E0111",
                    format!("cannot find type `{}` in this module", ty.name),
                    "not found",
                );
                let candidates: Vec<String> = self.res.scopes[module.0 as usize].keys().cloned().collect();
                if let Some(s) = similar(&ty.name, candidates.iter().map(String::as_str)) {
                    let diag = std::mem::replace(&mut self.diags[i], Diagnostic::error(""));
                    self.diags[i] = diag.help(format!("a similar name exists: `{s}`"));
                }
                None
            }
        }
    }
}

/// The language's own traits that can be bounds (SPEC F.7). The type
/// checker gives them their meaning.
const BOUND_TRAITS: &[&str] = &["Copy", "Eq", "Ord", "Debug", "Hash", "Numeric", "Default"];

/// The language's own traits that can't be bounds yet.
const LATER_TRAITS: &[&str] = &["Clone", "Encode", "Decode", "Drop", "Send", "Share"];

/// Where `board` may be used (SPEC 7.1).
#[derive(Clone, Copy, PartialEq, Eq)]
enum BoardUse {
    /// In `board = ...` and `owns x = ...`.
    Allowed,
    /// In a task body: `E0190` in M1.
    TaskBody,
    Outside,
}

/// A name a pattern declares, before it becomes a local.
struct PatBind {
    name: String,
    span: Span,
    mutable: bool,
}

struct Walker<'c, 'p> {
    cx: &'c mut Ctx<'p>,
    file: FileId,
    module: ModuleId,
    /// Local scopes, innermost last.
    scopes: Vec<Vec<(String, LocalId)>>,
    self_value: bool,
    self_type: Option<DefId>,
    board: BoardUse,
    /// The system has no `board` item, and whether that was reported.
    no_board: Option<bool>,
    /// The function's associated types (`T.Output`): the type parameter's
    /// index, the type's name, and the hidden parameter standing for it.
    assoc: Vec<(u32, String, LocalId)>,
    /// In `impl Trait for T`: the trait, for `Self.Output`.
    impl_of: Option<DefId>,
}

impl<'c, 'p> Walker<'c, 'p> {
    fn new(cx: &'c mut Ctx<'p>, file: FileId, module: ModuleId) -> Self {
        Walker {
            cx,
            file,
            module,
            scopes: Vec::new(),
            self_value: false,
            self_type: None,
            board: BoardUse::Outside,
            no_board: None,
            assoc: Vec::new(),
            impl_of: None,
        }
    }

    fn error(&mut self, span: Span, code: &'static str, message: String, label: &str) -> usize {
        self.cx.error(self.file, span, code, message, label)
    }

    fn add_help(&mut self, index: usize, help: String) {
        let diag = std::mem::replace(&mut self.cx.diags[index], Diagnostic::error(""));
        self.cx.diags[index] = diag.help(help);
    }

    fn record(&mut self, span: Span, res: Res) {
        self.cx.res.record(self.file, span, res);
    }

    // ---- scopes ------------------------------------------------------------

    fn push(&mut self) {
        self.scopes.push(Vec::new());
    }

    fn pop(&mut self) {
        self.scopes.pop();
    }

    fn declare(&mut self, name: &str, span: Span, kind: LocalKind) -> LocalId {
        self.cx.res.locals.push(Local {
            name: name.to_string(),
            kind,
            file: self.file,
            span,
        });
        let id = LocalId(self.cx.res.locals.len() as u32 - 1);
        self.record(span, Res::Local(id));
        if let Some(scope) = self.scopes.last_mut() {
            scope.push((name.to_string(), id));
        }
        id
    }

    /// Declares an item's type and constant parameters, in order, in the
    /// current scope. `offset` is the number of parameters before them:
    /// those of a method's `extend` block.
    fn type_params(&mut self, generics: &[GenericParam], offset: u32) {
        let params: Vec<_> = generics
            .iter()
            .enumerate()
            .map(|(i, g)| {
                let index = offset + i as u32;
                let kind = if g.is_const() {
                    LocalKind::ConstParam { index }
                } else {
                    LocalKind::TypeParam { index }
                };
                (&g.name, kind)
            })
            .collect();
        self.declare_distinct(&params, "the parameter");
        // After the names: a bound can use another parameter, as in
        // `<T, C: Convert<T>>` (SPEC F.14).
        for g in generics {
            if let Some(t) = &g.ty {
                self.ty(t);
            }
            for b in &g.bounds {
                self.bound(b);
            }
        }
    }

    /// A trait a type parameter is bounded by.
    fn bound(&mut self, b: &TraitRef) {
        for t in &b.args {
            self.ty(t);
        }
        let b = &b.name;
        let known = self.cx.res.scopes[self.module.0 as usize].contains_key(&b.name);
        if !known && BOUND_TRAITS.contains(&b.name.as_str()) {
            return;
        }
        if !known && LATER_TRAITS.contains(&b.name.as_str()) {
            let i = self.error(
                b.span,
                "E0190",
                format!("the built-in trait `{}` can't be a bound yet", b.name),
                "a built-in trait",
            );
            self.add_help(
                i,
                "the built-in bounds are `Copy`, `Eq`, `Ord`, `Debug`, `Hash`, `Numeric` and `Default`"
                    .into(),
            );
            return;
        }
        self.cx.trait_name(self.file, self.module, b);
    }

    /// `E0190` for bounds where they aren't supported: `what` names the
    /// place.
    fn no_bounds(&mut self, generics: &[GenericParam], what: &str, help: &str) {
        if let Some(b) = generics.iter().flat_map(|g| &g.bounds).next() {
            let i = self.error(
                b.name.span,
                "E0190",
                format!("bounds on {what} are not supported yet"),
                "a bound",
            );
            self.add_help(i, help.into());
        }
    }

    /// Declares a group of names that must be distinct (parameters, a
    /// task's `owns` and `state`), reporting repeats.
    fn declare_distinct(&mut self, names: &[(&Ident, LocalKind)], what: &str) {
        let mut seen: HashMap<&str, Span> = HashMap::new();
        for (ident, kind) in names {
            if ident.name.is_empty() {
                continue;
            }
            if let Some(&first) = seen.get(ident.name.as_str()) {
                self.cx.duplicate(self.file, first, ident.span, what, &ident.name);
                continue;
            }
            seen.insert(&ident.name, ident.span);
            self.declare(&ident.name, ident.span, *kind);
        }
    }

    fn lookup_local(&self, name: &str) -> Option<Res> {
        self.scopes
            .iter()
            .rev()
            .flat_map(|s| s.iter().rev())
            .find(|(n, _)| n == name)
            .map(|&(_, id)| Res::Local(id))
    }

    /// The module namespace, then the prelude.
    fn lookup_global(&self, name: &str) -> Option<Res> {
        let file = &self.cx.program.file(self.file).source.name;
        self.cx.res.scopes[self.module.0 as usize]
            .get(name)
            .map(|b| b.res)
            .or_else(|| builtins::prelude_in(name, file).map(Res::Prelude))
    }

    /// Like [`Self::lookup_global`], but where a value is expected `Full`
    /// is the variant rather than the type.
    fn lookup_global_value(&self, name: &str) -> Option<Res> {
        self.cx.res.scopes[self.module.0 as usize]
            .get(name)
            .map(|b| b.res)
            .or_else(|| builtins::prelude_value(name).map(Res::Prelude))
            .or_else(|| {
                builtins::prelude_in(name, &self.cx.program.file(self.file).source.name).map(Res::Prelude)
            })
    }

    fn lookup(&self, name: &str) -> Option<Res> {
        self.lookup_local(name).or_else(|| self.lookup_global(name))
    }

    /// Every name visible here, for suggestions.
    fn visible_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.scopes.iter().flatten().map(|(n, _)| n.clone()).collect();
        // Names from failed imports are already reported; suggesting them
        // would point at the mistake.
        names.extend(
            self.cx.res.scopes[self.module.0 as usize]
                .iter()
                .filter(|(_, b)| b.res != Res::Error)
                .map(|(n, _)| n.clone()),
        );
        names.extend(builtins::prelude_names().map(str::to_string));
        names
    }

    fn not_found(&mut self, ident: &Ident, what: &str) {
        let i = self.error(
            ident.span,
            "E0111",
            format!("cannot find {what}`{}` in this scope", ident.name),
            "not found",
        );
        let names = self.visible_names();
        if let Some(s) = similar(&ident.name, names.iter().map(String::as_str)) {
            self.add_help(i, format!("a similar name exists: `{s}`"));
        }
    }

    // ---- names -------------------------------------------------------------

    /// A name used as a value.
    fn value_name(&mut self, ident: &Ident) -> Option<Res> {
        if ident.name.is_empty() {
            return None;
        }
        let res = match ident.name.as_str() {
            "board" => match self.board {
                BoardUse::Allowed => {
                    if self.no_board == Some(false) {
                        self.no_board = Some(true);
                        let i = self.error(
                            ident.span,
                            "E0704",
                            "this system has no `board`".into(),
                            "no `board` to take peripherals from",
                        );
                        self.add_help(
                            i,
                            "add `board = SimSat.take()` as the first item of the system".into(),
                        );
                        return None;
                    }
                    Res::Board
                }
                BoardUse::TaskBody => {
                    let i = self.error(
                        ident.span,
                        "E0190",
                        "using `board` in a task body is not supported yet".into(),
                        "not available in M1",
                    );
                    self.add_help(i, "take the peripheral with `owns` in the task header".into());
                    return None;
                }
                BoardUse::Outside => {
                    self.error(
                        ident.span,
                        "E0111",
                        "`board` is only available inside a `system`".into(),
                        "not in a system",
                    );
                    return None;
                }
            },
            "Self" => return self.self_type_name(ident),
            name => match self.lookup_local(name).or_else(|| self.lookup_global_value(name)) {
                Some(Res::Local(id)) if matches!(self.cx.res.local(id).kind, LocalKind::TypeParam { .. }) => {
                    self.error(
                        ident.span,
                        "E0111",
                        format!("`{name}` is a type parameter, not a value"),
                        "a type",
                    );
                    return None;
                }
                Some(res) => res,
                None => {
                    self.not_found(ident, "");
                    return None;
                }
            },
        };
        self.record(ident.span, res);
        Some(res)
    }

    fn self_type_name(&mut self, ident: &Ident) -> Option<Res> {
        match self.self_type {
            Some(id) => {
                self.record(ident.span, Res::SelfType(id));
                Some(Res::SelfType(id))
            }
            None => {
                self.error(
                    ident.span,
                    "E0111",
                    "`Self` is only available inside `extend`, `impl` and traits".into(),
                    "not inside `extend`, `impl` or a trait",
                );
                None
            }
        }
    }

    /// Resolves `a.b.c` as far as modules go: the first segment by scope,
    /// then members while the result is a module. Returns the result and
    /// how many segments it used.
    fn path(&mut self, segments: &[Ident], as_type: bool) -> (Option<Res>, usize) {
        let Some(first) = segments.first() else {
            return (None, 0);
        };
        let mut res = if first.name == "Self" {
            self.self_type_name(first)
        } else if as_type {
            self.type_name(first)
        } else {
            self.value_name(first)
        };
        let mut used = 1;
        while let Some(Res::Module(m)) = res {
            let Some(seg) = segments.get(used) else { break };
            if seg.name.is_empty() {
                return (None, used);
            }
            let r = self.cx.member(self.file, self.module, m, seg);
            self.record(seg.span, r);
            res = Some(r);
            used += 1;
        }
        (res, used)
    }

    /// A name used as a type (the first segment of a type path).
    fn type_name(&mut self, ident: &Ident) -> Option<Res> {
        if ident.name.is_empty() {
            return None;
        }
        let Some(res) = self.lookup(&ident.name) else {
            self.not_found(ident, "type ");
            return None;
        };
        self.record(ident.span, res);
        Some(res)
    }

    /// Checks that a resolved type path names a type.
    fn expect_type(&mut self, ident: &Ident, res: Res) {
        let what = match res {
            Res::Def(id) if self.cx.res.def(id).kind.is_type() => return,
            Res::Prelude(p) if p.kind == PreludeKind::Type => return,
            Res::SelfType(_) | Res::Error => return,
            // A constant parameter can be a type's argument: `Buf<T, N>`.
            Res::Local(id)
                if matches!(
                    self.cx.res.local(id).kind,
                    LocalKind::TypeParam { .. } | LocalKind::ConstParam { .. }
                ) =>
            {
                return;
            }
            Res::Def(id) => self.cx.res.def(id).kind.describe(),
            Res::Module(_) => "module",
            Res::Prelude(p) if p.kind == PreludeKind::Value => "variant",
            Res::Prelude(p) if p.kind == PreludeKind::Fn => "function",
            Res::Prelude(_) => "service",
            Res::Local(id) => self.cx.res.local(id).kind.describe(),
            Res::SelfValue | Res::Board => "value",
        };
        self.error(
            ident.span,
            "E0111",
            format!("`{}` is not a type", ident.name),
            &format!("this is a {what}"),
        );
    }

    // ---- items -------------------------------------------------------------

    fn item(&mut self, item: &Item, index: usize) {
        match &item.kind {
            ItemKind::Const { ty, value, .. } => {
                if let Some(ty) = ty {
                    self.ty(ty);
                }
                self.expr(value);
            }
            ItemKind::ComptimeAssert(e) => {
                self.expr(e);
            }
            ItemKind::TypeAlias { ty, .. } => self.ty(ty),
            ItemKind::Struct { fields, generics, .. } => {
                self.distinct_members(fields.iter().map(|f| &f.name), "the field");
                self.no_bounds(
                    generics,
                    "a struct's parameters",
                    "put the bound on the functions and `extend` blocks that need it",
                );
                self.push();
                self.type_params(generics, 0);
                for f in fields {
                    self.ty(&f.ty);
                }
                self.pop();
            }
            ItemKind::Enum {
                variants, generics, ..
            } => {
                self.distinct_members(variants.iter().map(|v| &v.name), "the variant");
                self.no_bounds(
                    generics,
                    "an enum's parameters",
                    "put the bound on the functions and `extend` blocks that need it",
                );
                self.push();
                self.type_params(generics, 0);
                for v in variants {
                    for t in &v.payload {
                        self.ty(t);
                    }
                    if let Some(e) = &v.value {
                        self.expr(e);
                    }
                }
                self.pop();
            }
            ItemKind::Fn(decl) => {
                // Only a method has a `self`: without this, `self` would
                // have no type, which hides every error that uses it.
                if decl.self_param.is_some() {
                    self.error(
                        decl.name.span,
                        "E0111",
                        "`self` is only available in methods".into(),
                        "a function outside `extend`, `impl` and `trait` takes no `self`",
                    );
                }
                self.function(decl, None, &[])
            }
            ItemKind::Trait {
                name,
                generics,
                items,
            } => {
                // `Self`, the implementing type, is the methods' hidden
                // parameter 0, then the trait's own (`T` in `Convert<T>`,
                // SPEC F.14), then each method's.
                let trait_ = self.cx.res.def_at(self.file, name.span);
                self.no_bounds(
                    generics,
                    "a trait's parameters",
                    "put the bound on the functions that use the trait",
                );
                if let Some(g) = generics.iter().find(|g| g.is_const()) {
                    self.error(
                        g.name.span,
                        "E0190",
                        "constant parameters on a trait are not supported yet".into(),
                        "a constant parameter",
                    );
                }
                let mut outer = vec![GenericParam {
                    name: Ident {
                        name: "Self".into(),
                        span: name.span,
                    },
                    ty: None,
                    bounds: Vec::new(),
                }];
                outer.extend(generics.iter().cloned());
                self.push();
                self.type_params(generics, 1);
                for m in items {
                    match &m.kind {
                        ItemKind::Fn(decl) => self.function(decl, trait_, &outer),
                        // An associated type's bounds and default (SPEC
                        // F.8), where `Self` and the trait's parameters
                        // are in scope.
                        ItemKind::AssocType { bounds, default, .. } => {
                            self.self_type = trait_;
                            for b in bounds {
                                self.bound(b);
                            }
                            if let Some(t) = default {
                                self.ty(t);
                            }
                            self.self_type = None;
                        }
                        _ => {}
                    }
                }
                self.pop();
            }
            ItemKind::Extend {
                items,
                generics,
                trait_args,
                ..
            } => {
                let owner = self.cx.extend_owner.get(&(self.file, index)).copied().flatten();
                self.impl_of = self
                    .cx
                    .res
                    .impls
                    .iter()
                    .find(|i| i.file == self.file && i.index == index)
                    .map(|i| i.trait_);
                // `extend Pair<A, B>`: `A` and `B` for every function in it,
                // before each function's own.
                self.push();
                self.type_params(generics, 0);
                // `Celsius` in `impl Convert<Celsius> for Reading`.
                for t in trait_args {
                    self.ty(t);
                }
                for m in items {
                    match &m.kind {
                        ItemKind::Fn(decl) => self.function(decl, owner, generics),
                        ItemKind::TypeAlias { ty, .. } => self.ty(ty),
                        _ => {}
                    }
                }
                self.pop();
                self.impl_of = None;
            }
            ItemKind::AssocType { .. } => {}
            ItemKind::System { members, .. } => self.system(members),
            ItemKind::Device { regs, .. } => {
                for r in regs {
                    self.expr(&r.offset);
                    self.ty(&r.ty);
                    for f in &r.fields {
                        self.ty(&f.ty);
                        self.expr(&f.bits);
                    }
                }
            }
            ItemKind::Board { members, .. } => {
                for m in members {
                    match m {
                        BoardMember::Peripheral { ty, address, .. } => {
                            self.ty(ty);
                            if let Some(a) = address {
                                self.expr(a);
                            }
                        }
                        BoardMember::Setting { value, .. } => {
                            self.expr(value);
                        }
                    }
                }
            }
            ItemKind::Packet { fields, .. } => {
                self.distinct_members(fields.iter().map(|f| &f.name), "the field");
                for f in fields {
                    self.ty(&f.ty);
                    if let Some(w) = &f.wire {
                        self.ty(w);
                    }
                    if let Some(p) = &f.per {
                        self.expr(p);
                    }
                }
            }
            ItemKind::Error => {}
        }
    }

    fn distinct_members<'a>(&mut self, names: impl Iterator<Item = &'a Ident>, what: &str) {
        let mut seen: HashMap<&str, Span> = HashMap::new();
        for n in names {
            if n.name.is_empty() {
                continue;
            }
            match seen.get(n.name.as_str()) {
                Some(&first) => self.cx.duplicate(self.file, first, n.span, what, &n.name),
                None => {
                    seen.insert(&n.name, n.span);
                }
            }
        }
    }

    /// A function's signature and body. `outer` are the type parameters of
    /// its `extend` block, which its own come after.
    /// `T.Output` or `Self.Output` in a type (SPEC F.8): the hidden type
    /// parameter standing for it, or in an `impl`, the block's own `type
    /// Output = ...`.
    fn assoc_type(&mut self, base: &Ident, res: Res, name: &Ident) {
        if name.name.is_empty() {
            return;
        }
        let index = match res {
            Res::Local(l) => match self.cx.res.local(l).kind {
                LocalKind::TypeParam { index } => Some(index),
                _ => None,
            },
            // `Self` in a trait is its parameter 0.
            Res::SelfType(t) if self.cx.res.def(t).kind == DefKind::Trait => Some(0),
            Res::SelfType(owner) => {
                let found = self.impl_of.and_then(|t| {
                    self.cx
                        .res
                        .impl_types
                        .get(&(t, owner))?
                        .iter()
                        .copied()
                        .find(|&d| self.cx.res.def(d).name == name.name)
                });
                if let Some(d) = found {
                    self.record(name.span, Res::Def(d));
                    return;
                }
                None
            }
            _ => None,
        };
        if let Some(i) = index
            && let Some(&(_, _, l)) = self.assoc.iter().find(|(p, n, _)| *p == i && *n == name.name)
        {
            self.record(name.span, Res::Local(l));
            return;
        }
        let i = self.error(
            name.span,
            "E0111",
            format!("`{}` has no associated type `{}`", base.name, name.name),
            "not found",
        );
        let help = if base.name == "Self" && self.impl_of.is_some() {
            format!("name it in the `impl` block: `type {} = ...`", name.name)
        } else if base.name == "Self" {
            format!(
                "`Self.{}` names an associated type in a trait and its `impl` blocks",
                name.name
            )
        } else {
            format!(
                "bound `{}` by a trait that declares `type {}`, as in `{}: Trait`",
                base.name, name.name, base.name
            )
        };
        self.add_help(i, help);
    }

    /// The associated types a trait declares.
    fn trait_types(&self, t: DefId) -> Vec<String> {
        self.cx.res.trait_types.get(&t).cloned().unwrap_or_default()
    }

    /// The traits a type parameter's bounds name, as the resolver recorded
    /// them.
    fn bound_traits(&self, bounds: &[TraitRef]) -> Vec<DefId> {
        bounds
            .iter()
            .filter_map(|b| match self.cx.res.get(self.file, b.name.span) {
                Some(Res::Def(t)) if self.cx.res.def(t).kind == DefKind::Trait => Some(t),
                _ => None,
            })
            .collect()
    }

    /// Declares a function's associated types as hidden type parameters,
    /// after its `count` written ones: one for each type its parameters'
    /// traits declare, in order.
    fn declare_assoc(&mut self, decl: &FnDecl, count: u32, traits: Vec<(u32, DefId)>) {
        let mut list: Vec<AssocParam> = Vec::new();
        for (param, t) in traits {
            for name in self.trait_types(t) {
                // Two traits naming one type: the first wins.
                if list.iter().any(|a| a.param == param && a.name == name) {
                    continue;
                }
                list.push(AssocParam {
                    param,
                    trait_: t,
                    name,
                });
            }
        }
        for (k, a) in list.iter().enumerate() {
            self.cx.res.locals.push(Local {
                name: a.name.clone(),
                kind: LocalKind::TypeParam {
                    index: count + k as u32,
                },
                file: self.file,
                span: decl.name.span,
            });
            let l = LocalId(self.cx.res.locals.len() as u32 - 1);
            self.assoc.push((a.param, a.name.clone(), l));
        }
        if !list.is_empty()
            && let Some(id) = self.cx.res.def_at(self.file, decl.name.span)
        {
            self.cx.res.assoc_params.insert(id, list);
        }
    }

    fn function(&mut self, decl: &FnDecl, self_type: Option<DefId>, outer: &[GenericParam]) {
        self.self_type = self_type;
        self.self_value = decl.self_param.is_some();
        // A trait's method is compared with each implementation's, which
        // bounds would complicate.
        if self_type.is_some_and(|t| self.cx.res.def(t).kind == DefKind::Trait) {
            self.no_bounds(
                &decl.generics,
                "a trait method's parameters",
                "write the bound on the functions that call it",
            );
            if let Some(w) = decl.where_.first() {
                self.error(
                    w.param.span,
                    "E0190",
                    "bounds on a trait method's parameters are not supported yet".into(),
                    "a bound",
                );
            }
        }
        self.push();
        // Type parameters first: the parameters' types use them.
        for g in &decl.generics {
            if let Some(o) = outer.iter().find(|o| o.name.name == g.name.name) {
                self.cx
                    .duplicate(self.file, o.name.span, g.name.span, "the parameter", &g.name.name);
            }
        }
        self.type_params(&decl.generics, outer.len() as u32);
        // The traits bounding each parameter, for its associated types.
        let mut traits: Vec<(u32, DefId)> = Vec::new();
        if let Some(t) = self_type.filter(|&t| self.cx.res.def(t).kind == DefKind::Trait) {
            traits.push((0, t));
        }
        for (i, g) in outer.iter().chain(&decl.generics).enumerate() {
            for t in self.bound_traits(&g.bounds) {
                traits.push((i as u32, t));
            }
        }
        // `where T: Shape`: `T` is one of the function's type parameters,
        // or its `extend` block's. `where T.Output: Debug` waits until the
        // associated types are known.
        for w in &decl.where_ {
            let index = match self.lookup_local(&w.param.name) {
                Some(Res::Local(l)) => match self.cx.res.local(l).kind {
                    LocalKind::TypeParam { index } => {
                        self.record(w.param.span, Res::Local(l));
                        Some(index)
                    }
                    _ => None,
                },
                _ => None,
            };
            if index.is_none() {
                let f = decl.name.name.clone();
                self.error(
                    w.param.span,
                    "E0111",
                    format!("`{}` is not a type parameter of `{f}`", w.param.name),
                    "not a type parameter",
                );
            }
            if w.assoc.is_some() {
                continue;
            }
            for b in &w.bounds {
                self.bound(b);
            }
            if let Some(i) = index {
                for t in self.bound_traits(&w.bounds) {
                    traits.push((i, t));
                }
            }
        }
        self.declare_assoc(decl, (outer.len() + decl.generics.len()) as u32, traits);
        for w in &decl.where_ {
            let Some(a) = &w.assoc else { continue };
            if let Some(Res::Local(l)) = self.cx.res.get(self.file, w.param.span) {
                self.assoc_type(&w.param, Res::Local(l), a);
            }
            for b in &w.bounds {
                self.bound(b);
            }
        }
        for p in &decl.params {
            self.ty(&p.ty);
        }
        let params: Vec<_> = decl.params.iter().map(|p| (&p.name, LocalKind::Param)).collect();
        self.declare_distinct(&params, "the parameter");
        if let Some(r) = &decl.ret {
            self.ty(r);
        }
        for effect in &decl.effects {
            // Only `raise(F)` names something; other effects take
            // durations (`block(50 us)`) or are checked later.
            if effect.name.name == "raise"
                && let Some(args) = &effect.args
            {
                for a in args {
                    self.expr(a);
                }
            }
        }
        self.block(&decl.body);
        self.pop();
        self.self_type = None;
        self.self_value = false;
        self.assoc.clear();
    }

    fn system(&mut self, members: &[SystemMember]) {
        self.push();
        // Channels and pools are visible to every task, whatever the order.
        let mut names = Vec::new();
        for m in members {
            match m {
                SystemMember::Channel { name, .. } => names.push((name, LocalKind::Channel)),
                SystemMember::Pool { name, .. } => names.push((name, LocalKind::Pool)),
                SystemMember::Heap { name, .. } => names.push((name, LocalKind::Heap)),
                SystemMember::Executor { name, .. } => names.push((name, LocalKind::Executor)),
                _ => {}
            }
        }
        self.declare_distinct(&names, "the name");
        let channels: HashMap<String, (LocalId, LocalKind)> = self.scopes[self.scopes.len() - 1]
            .iter()
            .map(|(n, id)| (n.clone(), (*id, self.cx.res.local(*id).kind)))
            .collect();

        // `board = SimSat.take()` comes first, once (SPEC 7.1).
        let boards: Vec<Span> = members
            .iter()
            .filter_map(|m| match m {
                SystemMember::Board { span, .. } => Some(*span),
                _ => None,
            })
            .collect();
        self.no_board = boards.is_empty().then_some(false);
        if let Some(&first) = boards.first() {
            if !matches!(members.first(), Some(SystemMember::Board { .. })) {
                let i = self.error(
                    first,
                    "E0704",
                    "`board` must be the first item of a system".into(),
                    "not the first item",
                );
                self.add_help(i, "move this line to the top of the system".into());
            }
            for &again in &boards[1..] {
                let i = self.error(
                    again,
                    "E0704",
                    "a system has one `board`".into(),
                    "given again here",
                );
                let file = self.file;
                self.cx.secondary(i, file, first, "first given here");
            }
        }

        let mut tasks: HashMap<&str, Span> = HashMap::new();
        for m in members {
            match m {
                SystemMember::Board { value, .. } => {
                    self.board = BoardUse::Allowed;
                    self.expr(value);
                    self.board = BoardUse::Outside;
                }
                SystemMember::Channel { ty, .. }
                | SystemMember::Pool { ty, .. }
                | SystemMember::Heap { ty, .. } => self.ty(ty),
                // `ThreadPerCore<cores = all>` names no type: the system's
                // checks read it (`aether_types::attrs`, SPEC E.20).
                SystemMember::Executor { .. } => {}
                SystemMember::Task(task) => {
                    if !task.name.name.is_empty() {
                        match tasks.get(task.name.name.as_str()) {
                            Some(&first) => self.cx.duplicate(
                                self.file,
                                first,
                                task.name.span,
                                "the task",
                                &task.name.name,
                            ),
                            None => {
                                tasks.insert(&task.name.name, task.name.span);
                            }
                        }
                    }
                    self.task(task, &channels);
                }
            }
        }
        self.pop();
        self.no_board = None;
    }

    fn task(&mut self, task: &TaskDecl, channels: &HashMap<String, (LocalId, LocalKind)>) {
        match &task.release {
            Release::Every(e) => {
                self.expr(e);
            }
            Release::On { source, min_interval } => {
                if let Some(first) = source.first().filter(|f| !f.name.is_empty()) {
                    match channels.get(&first.name) {
                        Some(&(id, LocalKind::Channel)) => self.record(first.span, Res::Local(id)),
                        Some(_) => {
                            self.error(
                                first.span,
                                "E0111",
                                format!("`{}` is a pool, not a channel", first.name),
                                "a task can only be released by a channel",
                            );
                        }
                        None => {
                            let i = self.error(
                                first.span,
                                "E0111",
                                format!("there is no channel `{}` in this system", first.name),
                                "not a channel of this system",
                            );
                            let names = channels
                                .iter()
                                .filter(|(_, (_, k))| *k == LocalKind::Channel)
                                .map(|(n, _)| n.as_str());
                            if let Some(s) = similar(&first.name, names) {
                                self.add_help(i, format!("a similar name exists: `{s}`"));
                            }
                        }
                    }
                }
                self.expr(min_interval);
            }
            Release::Async => {}
        }
        for e in task.deadline.iter().chain(&task.priority) {
            self.expr(e);
        }
        self.board = BoardUse::Allowed;
        for o in &task.owns {
            self.expr(&o.value);
        }
        self.board = BoardUse::Outside;
        for s in &task.state {
            self.ty(&s.ty);
            self.expr(&s.value);
        }

        self.push();
        let mut names: Vec<(&Ident, LocalKind)> =
            task.owns.iter().map(|o| (&o.name, LocalKind::Owns)).collect();
        names.extend(task.state.iter().map(|s| (&s.name, LocalKind::State)));
        self.declare_distinct(&names, "the name");
        self.board = BoardUse::TaskBody;
        self.block(&task.body);
        self.board = BoardUse::Outside;
        self.pop();
    }

    // ---- types -------------------------------------------------------------

    fn ty(&mut self, ty: &Type) {
        match &ty.kind {
            TypeKind::Path { segments, args } => {
                let (res, used) = self.path(segments, true);
                if let Some(res) = res {
                    let last = &segments[used - 1];
                    let param = match res {
                        Res::Local(l) => matches!(self.cx.res.local(l).kind, LocalKind::TypeParam { .. }),
                        Res::SelfType(_) => true,
                        _ => false,
                    };
                    if used == 1 && segments.len() == 2 && param {
                        self.assoc_type(&segments[0], res, &segments[1]);
                    } else if used < segments.len() && !matches!(res, Res::Error) {
                        // `Type.Inner`: M1 has no nested types.
                        self.error(
                            segments[used].span,
                            "E0111",
                            format!("`{}` has no type `{}`", last.name, segments[used].name),
                            "not found",
                        );
                    } else {
                        self.expect_type(last, res);
                    }
                }
                for a in args {
                    match a {
                        // `Vec<T, N>`: a lone name in an argument list may
                        // be a constant (a capacity), which parses as a type.
                        GenericArg::Type(Type {
                            kind: TypeKind::Path { segments, args },
                            ..
                        }) if segments.len() == 1
                            && args.is_empty()
                            && matches!(
                                self.lookup(&segments[0].name),
                                Some(Res::Def(id)) if self.cx.res.def(id).kind == DefKind::Const
                            ) =>
                        {
                            self.value_name(&segments[0]);
                        }
                        GenericArg::Type(t) => self.ty(t),
                        GenericArg::Const(e) => {
                            self.expr(e);
                        }
                        // `overflow = drop_oldest` names a policy, which the
                        // type checker validates.
                        GenericArg::Named { name, .. }
                            if name.name == "overflow" || name.name == "exhausted" => {}
                        // `in main` names a heap, which the type checker
                        // looks up.
                        GenericArg::In(_) => {}
                        GenericArg::Named { value, .. } => {
                            self.expr(value);
                        }
                    }
                }
            }
            TypeKind::Array { elem, len } => {
                self.ty(elem);
                self.expr(len);
            }
            TypeKind::Slice(t) | TypeKind::Ref { inner: t, .. } | TypeKind::Option(t) => self.ty(t),
            TypeKind::Dyn(name) => {
                self.cx.trait_name(self.file, self.module, name);
            }
            TypeKind::Fn { params, ret } => {
                for t in params.iter().chain(ret.as_deref()) {
                    self.ty(t);
                }
            }
            TypeKind::Tuple(ts) => {
                for t in ts {
                    self.ty(t);
                }
            }
            TypeKind::Range { base, lo, hi, .. } => {
                self.ty(base);
                self.expr(lo);
                self.expr(hi);
            }
            TypeKind::Error => {}
        }
    }

    // ---- statements and expressions ---------------------------------------

    fn block(&mut self, block: &Block) {
        self.push();
        for s in &block.stmts {
            self.stmt(s);
        }
        self.pop();
    }

    fn stmt(&mut self, stmt: &Stmt) {
        match &stmt.kind {
            StmtKind::Let {
                mutable,
                pat,
                ty,
                value,
                else_,
            } => {
                if let Some(t) = ty {
                    self.ty(t);
                }
                self.expr(value);
                // The `else` block runs when the pattern didn't match, so
                // it can't see the pattern's names.
                if let Some(b) = else_ {
                    self.block(b);
                }
                self.bind_pattern(pat, *mutable);
            }
            StmtKind::Assign { target, value, .. } => {
                self.expr(target);
                self.expr(value);
            }
            StmtKind::Expr(e) => {
                self.expr(e);
            }
            StmtKind::Error => {}
        }
    }

    fn cond(&mut self, cond: &Cond) {
        match cond {
            Cond::Expr(e) => {
                self.expr(e);
            }
            Cond::Let { pat, value } => {
                self.expr(value);
                self.bind_pattern(pat, false);
            }
        }
    }

    /// Resolves an expression. Returns what it names if it's a name or a
    /// module member, so callers can look through modules.
    fn expr(&mut self, e: &Expr) -> Option<Res> {
        match &e.kind {
            ExprKind::Name(id) => return self.value_name(id),
            ExprKind::SelfValue => {
                if self.self_value {
                    self.record(e.span, Res::SelfValue);
                    return Some(Res::SelfValue);
                }
                self.error(
                    e.span,
                    "E0111",
                    "`self` is only available in methods".into(),
                    "not inside a method",
                );
            }
            ExprKind::Number(_)
            | ExprKind::Quantity(..)
            | ExprKind::Str(_)
            | ExprKind::Bytes(_)
            | ExprKind::Char(_)
            | ExprKind::Bool(_)
            | ExprKind::Variant(_)
            | ExprKind::Continue
            | ExprKind::Error => {}
            ExprKind::Field { base, name } => {
                if let Some(Res::Module(m)) = self.expr(base) {
                    if name.name.is_empty() {
                        return None;
                    }
                    let r = self.cx.member(self.file, self.module, m, name);
                    self.record(name.span, r);
                    return Some(r);
                }
            }
            ExprKind::Call { callee, args } => {
                self.expr(callee);
                self.args(args);
            }
            ExprKind::Await(e) => {
                self.expr(e);
            }
            ExprKind::MethodCall { receiver, name, args } => {
                // `T.make()`: a type parameter's associated function, from
                // its bounds.
                let recv = match &receiver.kind {
                    ExprKind::Name(id)
                        if matches!(
                            self.lookup_local(&id.name),
                            Some(Res::Local(l)) if matches!(self.cx.res.local(l).kind, LocalKind::TypeParam { .. })
                        ) =>
                    {
                        let r = self.lookup_local(&id.name);
                        if let Some(r) = r {
                            self.record(id.span, r);
                        }
                        r
                    }
                    _ => self.expr(receiver),
                };
                if let Some(Res::Module(m)) = recv
                    && !name.name.is_empty()
                {
                    let r = self.cx.member(self.file, self.module, m, name);
                    self.record(name.span, r);
                }
                // `log.info("{x}")`, and `t.write("{x}")` on a value: the
                // types aren't known yet, so every `write` with one string
                // literal takes a format string (SPEC E.5).
                let formats = match recv {
                    Some(Res::Prelude(p)) => p.name == "log",
                    Some(Res::Local(_) | Res::SelfValue) | None => name.name == "write" && args.len() == 1,
                    _ => false,
                };
                if formats
                    && let Some(Arg { name: None, value }) = args.first()
                    && matches!(value.kind, ExprKind::Str(_))
                {
                    self.format_string(value.span);
                }
                // `v.value_in(mV)` names a unit, not a value (SPEC 5.3).
                if name.name == "value_in"
                    && let [Arg { name: None, value }] = &args[..]
                    && let ExprKind::Name(unit) = &value.kind
                    && aether_syntax::units::lookup(&unit.name).is_some()
                {
                    return None;
                }
                self.args(args);
            }
            ExprKind::Index { base, index } => {
                self.expr(base);
                self.expr(index);
            }
            ExprKind::Range { lo, hi, .. } => {
                for x in lo.iter().chain(hi) {
                    self.expr(x);
                }
            }
            ExprKind::Unary { expr, .. } | ExprKind::Borrow { expr, .. } | ExprKind::Try(expr) => {
                self.expr(expr);
            }
            ExprKind::Paren(expr) => return self.expr(expr),
            ExprKind::Raise(expr) => {
                self.expr(expr);
            }
            ExprKind::Binary { lhs, rhs, .. } => {
                self.expr(lhs);
                self.expr(rhs);
            }
            ExprKind::Cast { expr, ty } => {
                self.expr(expr);
                self.ty(ty);
            }
            ExprKind::Struct { ty, fields } => {
                self.expr(ty);
                for f in fields {
                    match &f.value {
                        Some(v) => {
                            self.expr(v);
                        }
                        // `Reading { temp }` uses the local `temp`.
                        None => {
                            self.value_name(&f.name);
                        }
                    }
                }
            }
            ExprKind::Array(items) | ExprKind::Tuple(items) => {
                for x in items {
                    self.expr(x);
                }
            }
            ExprKind::ArrayRepeat { value, count } => {
                self.expr(value);
                self.expr(count);
            }
            ExprKind::Block(b) | ExprKind::Loop(b) | ExprKind::Par(b) => self.block(b),
            ExprKind::Closure(c) => {
                self.push();
                for p in &c.params {
                    if let Some(t) = &p.ty {
                        self.ty(t);
                    }
                }
                if let Some(t) = &c.ret {
                    self.ty(t);
                }
                let params: Vec<_> = c.params.iter().map(|p| (&p.name, LocalKind::Param)).collect();
                self.declare_distinct(&params, "the parameter");
                self.expr(&c.body);
                self.pop();
            }
            ExprKind::If { cond, then, else_ } => {
                self.push();
                self.cond(cond);
                self.block(then);
                self.pop();
                if let Some(e) = else_ {
                    self.expr(e);
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                self.expr(scrutinee);
                for arm in arms {
                    self.push();
                    self.bind_pattern(&arm.pat, false);
                    if let Some(g) = &arm.guard {
                        self.expr(g);
                    }
                    self.expr(&arm.body);
                    self.pop();
                }
            }
            ExprKind::For { pat, iter, body, .. } => {
                self.expr(iter);
                self.push();
                self.bind_pattern(pat, false);
                self.block(body);
                self.pop();
            }
            ExprKind::While { cond, bound, body } => {
                if let Some(b) = bound {
                    self.expr(b);
                }
                self.push();
                self.cond(cond);
                self.block(body);
                self.pop();
            }
            ExprKind::Break(x) | ExprKind::Return(x) => {
                if let Some(x) = x {
                    self.expr(x);
                }
            }
        }
        None
    }

    fn args(&mut self, args: &[Arg]) {
        for a in args {
            self.expr(&a.value);
        }
    }

    /// Resolves the first segment of each `{path}` in a `log` format string
    /// (SPEC 9.4). Works on the source text, so spans point into the string.
    fn format_string(&mut self, span: Span) {
        let raw = self.cx.program.file(self.file).source.slice(span).to_string();
        let bytes = raw.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            match bytes[i] {
                b'\\' => i += 2,
                b'{' if bytes.get(i + 1) == Some(&b'{') => i += 2,
                b'{' => {
                    let start = i + 1;
                    let mut end = start;
                    while end < bytes.len() && (bytes[end] == b'_' || bytes[end].is_ascii_alphanumeric()) {
                        end += 1;
                    }
                    if end > start && !bytes[start].is_ascii_digit() {
                        let lo = span.lo as usize + start;
                        let ident = Ident {
                            name: raw[start..end].to_string(),
                            span: Span::new(lo, lo + end - start),
                        };
                        self.value_name(&ident);
                    }
                    i = end.max(i + 1);
                }
                _ => i += 1,
            }
        }
    }

    // ---- patterns ----------------------------------------------------------

    /// Resolves a pattern and declares its bindings in the current scope.
    fn bind_pattern(&mut self, pat: &Pat, mutable: bool) {
        let mut binds = Vec::new();
        let mut has_or = false;
        self.pat(pat, &mut binds, &mut has_or);
        let mut seen: HashMap<String, Span> = HashMap::new();
        for b in binds {
            if let Some(&first) = seen.get(&b.name) {
                // The same name in each alternative of `p | q` is one
                // binding; anywhere else it's a mistake.
                if has_or {
                    if let Some(Res::Local(id)) = self.lookup_local(&b.name) {
                        self.record(b.span, Res::Local(id));
                    }
                } else {
                    self.cx
                        .duplicate(self.file, first, b.span, "the binding", &b.name);
                }
                continue;
            }
            seen.insert(b.name.clone(), b.span);
            self.declare(
                &b.name,
                b.span,
                LocalKind::Binding {
                    mutable: mutable || b.mutable,
                },
            );
        }
    }

    fn pat(&mut self, pat: &Pat, binds: &mut Vec<PatBind>, has_or: &mut bool) {
        match &pat.kind {
            PatKind::Wild | PatKind::Error => {}
            PatKind::Ident { name, mutable } => {
                if name.name.is_empty() {
                    return;
                }
                // A name that is a prelude variant or a constant is a
                // constant pattern; anything else declares a binding.
                if !mutable {
                    match self.lookup_global_value(&name.name) {
                        Some(
                            r @ Res::Prelude(Prelude {
                                kind: PreludeKind::Value,
                                ..
                            }),
                        ) => return self.record(name.span, r),
                        Some(Res::Def(id)) if self.cx.res.def(id).kind == DefKind::Const => {
                            return self.record(name.span, Res::Def(id));
                        }
                        _ => {}
                    }
                }
                binds.push(PatBind {
                    name: name.name.clone(),
                    span: name.span,
                    mutable: *mutable,
                });
            }
            PatKind::Literal(e) => {
                self.expr(e);
            }
            PatKind::Range { lo, hi, .. } => {
                self.expr(lo);
                self.expr(hi);
            }
            PatKind::Variant {
                dot,
                path,
                name,
                args,
            } => {
                if !dot {
                    if path.is_empty() {
                        // `Some(x)`, `Err(e)`, `Full(f)`.
                        if !name.name.is_empty() {
                            match self.lookup_global_value(&name.name) {
                                Some(r) => self.record(name.span, r),
                                None => self.not_found(name, ""),
                            }
                        }
                    } else {
                        // `Mode.Safe`: the path names the enum; the variant
                        // is checked with types.
                        let (res, used) = self.path(path, true);
                        if let Some(res) = res
                            && used == path.len()
                        {
                            self.expect_type(&path[used - 1], res);
                        }
                    }
                }
                for p in args.iter().flatten() {
                    self.pat(p, binds, has_or);
                }
            }
            PatKind::Struct { path, fields, .. } => {
                let (res, used) = self.path(path, true);
                if let Some(res) = res
                    && used == path.len()
                {
                    self.expect_type(&path[used - 1], res);
                }
                for f in fields {
                    match &f.pat {
                        Some(p) => self.pat(p, binds, has_or),
                        None => binds.push(PatBind {
                            name: f.name.name.clone(),
                            span: f.name.span,
                            mutable: false,
                        }),
                    }
                }
            }
            PatKind::Tuple(ps) => {
                for p in ps {
                    self.pat(p, binds, has_or);
                }
            }
            PatKind::Or(ps) => {
                *has_or = true;
                for p in ps {
                    self.pat(p, binds, has_or);
                }
            }
        }
    }
}

/// The closest name to `name` among `candidates`, if any is close enough to
/// be a likely typo: one edit per three characters. Names shorter than three
/// characters get no suggestions, since every short name is "close".
pub fn similar<'a>(name: &str, candidates: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let limit = name.chars().count() / 3;
    if limit == 0 {
        return None;
    }
    candidates
        .filter(|c| *c != name)
        .map(|c| (distance(name, c), c))
        .filter(|&(d, _)| d <= limit)
        .min_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(b.1)))
        .map(|(_, c)| c)
}

/// Edit distance, where swapping two neighbouring characters counts as one
/// edit (`raed` is one edit from `read`) and case is ignored (`Uint8` finds
/// `UInt8`).
fn distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().map(|c| c.to_ascii_lowercase()).collect();
    let b: Vec<char> = b.chars().map(|c| c.to_ascii_lowercase()).collect();
    // d[i][j]: the distance between the first i characters of a and the
    // first j of b.
    let mut d = vec![vec![0; b.len() + 1]; a.len() + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in d[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            d[i][j] = (d[i - 1][j] + 1).min(d[i][j - 1] + 1).min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d[i][j] = d[i][j].min(d[i - 2][j - 2] + 1);
            }
        }
    }
    d[a.len()][b.len()]
}
