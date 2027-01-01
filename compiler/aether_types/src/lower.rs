//! Lowering written types into [`Ty`], and the signature of every item.
//!
//! Names in types are already resolved; this pass checks the built-in
//! generic types' arguments (SPEC 4, 7.2, 7.3), expands aliases, and checks
//! that `range` is applied to an integer type (SPEC 5.4).

use std::collections::HashMap;

use aether_diag::Diagnostic;
use aether_resolve::builtins::PreludeKind;
use aether_resolve::{DefId, DefKind, FileId, LocalId, Program, Res, Resolution};
use aether_syntax::Span;
use aether_syntax::ast::{
    self, Expr, ExprKind, GenericArg, Item, ItemKind, SelfParam, SystemMember, Type, TypeKind,
};
use aether_syntax::units::QuantityKind;
use aether_syntax::visit::{Visitor, walk_expr};

use crate::ty::{Const, Exhausted, FloatTy, IntTy, Overflow, Ty};

#[derive(Clone, Debug)]
pub struct FieldSig {
    pub name: String,
    pub ty: Ty,
    pub is_pub: bool,
}

#[derive(Clone, Debug)]
pub struct VariantSig {
    pub name: String,
    pub payload: Vec<Ty>,
}

#[derive(Clone, Debug)]
pub struct FnSig {
    /// `async fn`: a call is awaited, and runs as part of the caller's
    /// state machine.
    pub is_async: bool,
    /// Type parameters' names, in order: `Ty::Param { index }` is the
    /// `index`th. A method's start with its `extend` block's.
    pub generics: Vec<String>,
    /// How many of `generics` are the `extend` block's: `Self`'s type
    /// arguments, which a method call takes from its receiver.
    pub outer: usize,
    /// Which of `generics` are constant parameters (`const N: Size`).
    pub consts: Vec<bool>,
    /// The traits each of `generics` is bounded by, from `<T: Shape>` and
    /// `where T: Shape`.
    pub bounds: Vec<Vec<Bound>>,
    /// The associated types of the type parameters (`T.Output`): the last
    /// `assoc.len()` of `generics`, which each call decides from the
    /// `impl` of its type argument (SPEC F.8).
    pub assoc: Vec<aether_resolve::AssocParam>,
    pub self_param: Option<SelfParam>,
    pub params: Vec<(String, Ty)>,
    pub ret: Ty,
    /// For a trait's method, the trait: its `generics` start with `Self`
    /// and the trait's own parameters (SPEC F.14).
    pub trait_: Option<DefId>,
}

/// A trait a type parameter is bounded by: one of the program's, with
/// its type arguments (`Convert<Celsius>`, SPEC F.14), or one of the
/// language's own (`T: Eq`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Bound {
    Trait(DefId, Vec<Ty>),
    Builtin(crate::attrs::Trait),
}

impl Bound {
    /// The bound with `args` for the type parameters in its arguments.
    pub fn subst(&self, args: &[Ty]) -> Bound {
        match self {
            Bound::Trait(t, a) => Bound::Trait(*t, a.iter().map(|x| x.subst(args)).collect()),
            Bound::Builtin(b) => Bound::Builtin(*b),
        }
    }

    /// The program's trait, if it is one.
    pub fn user(&self) -> Option<DefId> {
        match self {
            Bound::Trait(t, _) => Some(*t),
            Bound::Builtin(_) => None,
        }
    }

    /// A bound by a trait without parameters.
    pub fn plain(t: DefId) -> Bound {
        Bound::Trait(t, Vec::new())
    }
}

#[derive(Clone, Debug)]
pub struct PacketFieldSig {
    pub name: String,
    pub ty: Ty,
    pub wire: Option<Ty>,
}

#[derive(Clone, Debug)]
pub struct RegisterSig {
    pub name: String,
    pub ty: Ty,
    pub fields: Vec<(String, Ty)>,
}

/// The types an item declares.
#[derive(Clone, Debug)]
pub enum ItemSig {
    /// A constant; `None` when the type is left to inference.
    Const(Option<Ty>),
    Alias(Ty),
    Struct(Vec<FieldSig>),
    Enum(Vec<VariantSig>),
    Fn(FnSig),
    Packet(Vec<PacketFieldSig>),
    Device(Vec<RegisterSig>),
    Board(Vec<(String, Ty)>),
    /// A system's typed names (channels, pools, task `state`) are in
    /// [`Types::locals`].
    System,
}

/// An expression's key in `Types::exprs`: its file and span.
pub type ExprKey = (FileId, u32, u32);

/// Every declared type in a program.
#[derive(Default)]
pub struct Types {
    pub items: HashMap<DefId, ItemSig>,
    /// The written types of channels, pools and task `state`.
    pub locals: HashMap<LocalId, Ty>,
    /// Constants inside types that wait for evaluation, by file and span:
    /// the expression and the type it must have.
    pub pending: HashMap<(FileId, u32, u32), (Expr, Ty)>,
    /// Types written inside bodies (`let x: T`, `as T`), by file and the
    /// type's span.
    pub written: HashMap<(FileId, u32, u32), Ty>,
    /// Filled in by [`crate::consts::evaluate`].
    pub consts: crate::consts::Values,
    /// Every expression's type in checked bodies, by file and span. Filled
    /// in by [`crate::check::check`].
    pub exprs: HashMap<(FileId, u32, u32), Ty>,
    /// Method calls whose method takes `self` by value, so the receiver
    /// moves (SPEC 9.1), by file and the call's span.
    pub consumes: std::collections::HashSet<(FileId, u32, u32)>,
    /// Method calls whose method takes `&var self`, so the receiver is
    /// borrowed exclusively for the call (SPEC 9.2).
    pub mutates: std::collections::HashSet<(FileId, u32, u32)>,
    /// The user function each method-style call resolved to
    /// (`module.f()`, `T.f()`, `x.m()`), by file and the call's span. Plain
    /// calls `f()` are in the resolution.
    pub calls: HashMap<(FileId, u32, u32), DefId>,
    /// The type arguments of each call of a generic function, by file and
    /// the call's span, in the order of its type parameters.
    pub instances: HashMap<(FileId, u32, u32), Vec<Ty>>,
    /// The `@derive`s on each struct and enum.
    pub derives: HashMap<DefId, crate::attrs::Derives>,
    /// Each heap's `exhausted` policy, by name (SPEC E.2).
    pub heaps: HashMap<String, Exhausted>,
    /// Each `impl`'s trait arguments, keyed by trait and type: `Celsius`
    /// in `impl Convert<Celsius> for Reading` (SPEC F.14). They can name
    /// the block's type parameters.
    pub impl_args: HashMap<(DefId, DefId), Vec<Ty>>,
    /// Each trait's associated types' bounds and defaults, by trait and
    /// name (SPEC F.8).
    pub assoc: HashMap<(DefId, String), AssocDecl>,
    /// Each `Slot.new(x)` (SPEC F.15): the call's key and `x`'s, in
    /// `exprs`.
    pub slots: Vec<(ExprKey, ExprKey)>,
}

/// The type and constant parameters of a struct, enum or function: none
/// for any other definition. A method's start with its `extend` block's,
/// and a trait method's with `Self`.
pub fn generic_params(program: &Program, res: &Resolution, id: DefId) -> Vec<ast::GenericParam> {
    let Some(path) = res.def(id).item else {
        return Vec::new();
    };
    let top = &program.file(path.file).ast.items[path.index];
    let self_param;
    let (item, outer) = match (&top.kind, path.member) {
        (ItemKind::Extend { items, generics, .. }, Some(m)) => (&items[m], generics.as_slice()),
        (
            ItemKind::Trait {
                name,
                generics,
                items,
            },
            Some(m),
        ) => {
            // `Self`, then the trait's own parameters (SPEC F.14).
            self_param = std::iter::once(ast::GenericParam {
                name: ast::Ident {
                    name: "Self".into(),
                    span: name.span,
                },
                ty: None,
                bounds: Vec::new(),
            })
            .chain(generics.iter().cloned())
            .collect::<Vec<_>>();
            (&items[m], &self_param[..])
        }
        _ => (top, &[][..]),
    };
    let generics = match &item.kind {
        ItemKind::Struct { generics, .. } | ItemKind::Enum { generics, .. } => generics,
        ItemKind::Fn(decl) => &decl.generics,
        _ => return Vec::new(),
    };
    outer.iter().chain(generics).cloned().collect()
}

/// A function's type parameters by name, its associated types (`T.Output`)
/// last.
pub fn fn_generics(program: &Program, res: &Resolution, id: DefId) -> Vec<String> {
    let mut out = type_params(program, res, id);
    for a in res.assoc_params.get(&id).into_iter().flatten() {
        let base = out.get(a.param as usize).cloned().unwrap_or_default();
        out.push(format!("{base}.{}", a.name));
    }
    out
}

/// A trait's own type parameters by name: `T` in `trait Convert<T>`.
pub fn trait_params(program: &Program, res: &Resolution, trait_: DefId) -> Vec<String> {
    let Some(path) = res.def(trait_).item else {
        return Vec::new();
    };
    match &program.file(path.file).ast.items[path.index].kind {
        ItemKind::Trait { generics, .. } => generics.iter().map(|g| g.name.name.clone()).collect(),
        _ => Vec::new(),
    }
}

/// [`generic_params`] by name.
pub fn type_params(program: &Program, res: &Resolution, id: DefId) -> Vec<String> {
    generic_params(program, res, id)
        .into_iter()
        .map(|g| g.name.name)
        .collect()
}

/// The type parameters of the `extend` block whose text holds `span`, as
/// `Self`'s arguments inside it: `Pair<A, B>` in `extend Pair<A, B>`.
pub fn self_args(program: &Program, file: FileId, span: Span) -> Vec<Ty> {
    let items = &program.file(file).ast.items;
    let Some(generics) = items.iter().find_map(|i| match &i.kind {
        ItemKind::Extend { generics, .. } if i.span.lo <= span.lo && span.hi <= i.span.hi => Some(generics),
        _ => None,
    }) else {
        return Vec::new();
    };
    generics
        .iter()
        .enumerate()
        .map(|(i, g)| param_ty(i as u32, g))
        .collect()
}

/// The type standing for the `index`th parameter inside its item: a
/// `Ty::Param`, or a `Ty::Value` for a constant parameter.
pub fn param_ty(index: u32, g: &ast::GenericParam) -> Ty {
    let name = g.name.name.clone();
    if g.is_const() {
        Ty::Value(Const::Param { index, name })
    } else {
        Ty::Param { index, name }
    }
}

/// Lowers every item's written types.
pub fn collect(program: &Program, res: &Resolution) -> (Types, Vec<Diagnostic>) {
    let mut cx = Lower {
        program,
        res,
        diags: Vec::new(),
        aliases: HashMap::new(),
        pending: HashMap::new(),
        heaps: heap_policies(program),
        defaults: HashMap::new(),
        assoc: HashMap::new(),
    };
    cx.defaults = default_heaps(program, &cx.heaps);
    // Associated types' bounds and defaults, before the signatures that
    // take them on.
    for (f, file) in program.files.iter().enumerate() {
        let file_id = FileId(f as u32);
        for item in &file.ast.items {
            let ItemKind::Trait { name, items, .. } = &item.kind else {
                continue;
            };
            let Some(trait_) = res.def_at(file_id, name.span) else {
                continue;
            };
            for m in items {
                let ItemKind::AssocType {
                    name,
                    bounds,
                    default,
                } = &m.kind
                else {
                    continue;
                };
                let bounds = bounds.iter().filter_map(|b| cx.bound(file_id, b)).collect();
                let default = default.as_ref().map(|t| cx.ty(file_id, t));
                cx.assoc
                    .insert((trait_, name.name.clone()), AssocDecl { bounds, default });
            }
        }
    }
    let mut types = Types {
        heaps: heap_policies(program),
        ..Types::default()
    };
    for (i, def) in res.defs.iter().enumerate() {
        let id = DefId(i as u32);
        let Some(path) = def.item else { continue };
        let item = &program.file(path.file).ast.items[path.index];
        let item = match (&item.kind, path.member) {
            (ItemKind::Extend { items, .. } | ItemKind::Trait { items, .. }, Some(m)) => &items[m],
            _ => item,
        };
        if let Some(sig) = cx.item(path.file, id, item, &mut types) {
            types.items.insert(id, sig);
        }
    }
    // `impl Convert<Celsius> for Reading`: the trait's arguments (SPEC
    // F.14).
    for imp in &res.impls {
        let item = &program.file(imp.file).ast.items[imp.index];
        if let ItemKind::Extend {
            trait_: Some(name),
            trait_args,
            ..
        } = &item.kind
            && let Some(args) = cx.trait_args(imp.file, imp.trait_, name, trait_args)
        {
            types.impl_args.insert((imp.trait_, imp.owner), args);
        }
    }
    types.assoc = cx.assoc.clone();
    // Constant parameters' types: integers, as array lengths and other
    // constants in types are.
    for (f, file) in program.files.iter().enumerate() {
        let file_id = FileId(f as u32);
        let mut params: Vec<&ast::GenericParam> = Vec::new();
        for item in &file.ast.items {
            match &item.kind {
                ItemKind::Struct { generics, .. } | ItemKind::Enum { generics, .. } => {
                    params.extend(generics)
                }
                ItemKind::Fn(decl) => params.extend(&decl.generics),
                _ => {}
            }
            if let ItemKind::Extend { items, generics, .. } = &item.kind {
                params.extend(generics);
                for m in items {
                    if let ItemKind::Fn(decl) = &m.kind {
                        params.extend(&decl.generics);
                    }
                }
            }
        }
        for g in params {
            let Some(t) = &g.ty else { continue };
            let Some(l) = res
                .locals
                .iter()
                .position(|l| l.file == file_id && l.span == g.name.span)
            else {
                continue;
            };
            let ty = cx.ty(file_id, t);
            if !matches!(ty, Ty::Int(_) | Ty::Error) {
                let shown = ty.display(res);
                cx.error(
                    file_id,
                    t.span,
                    "E0201",
                    format!("a constant parameter must have an integer type, found `{shown}`"),
                    "not an integer type",
                );
                continue;
            }
            types.locals.insert(LocalId(l as u32), ty);
        }
    }
    // `extend Pair<A, B>` names as many type parameters as `Pair` has.
    for (f, file) in program.files.iter().enumerate() {
        let file_id = FileId(f as u32);
        for item in &file.ast.items {
            let ItemKind::Extend { ty, generics, .. } = &item.kind else {
                continue;
            };
            let Some(Res::Def(owner)) = res.get(file_id, ty.span) else {
                continue;
            };
            let declared = generic_params(program, res, owner);
            // The block's parameters, written as the type declares them:
            // `extend Buf<T, const N: Size>`.
            let params: Vec<String> = declared
                .iter()
                .map(|g| match &g.ty {
                    Some(t) => format!(
                        "const {}: {}",
                        g.name.name,
                        program.file(file_id).source.slice(t.span)
                    ),
                    None => g.name.name.clone(),
                })
                .collect();
            if params.len() == generics.len() {
                // Each one the kind the type's is.
                for (g, d) in generics.iter().zip(&declared) {
                    if g.is_const() != d.is_const() {
                        let kind = if d.is_const() { "a constant" } else { "a type" };
                        let i = cx.error(
                            file_id,
                            g.name.span,
                            "E0202",
                            format!("`{}` is {kind} parameter of `{}`", d.name.name, ty.name),
                            &format!("{kind} parameter"),
                        );
                        let written = format!("extend {}<{}>", ty.name, params.join(", "));
                        cx.help(i, format!("write `{written}`"));
                    }
                }
                continue;
            }
            let written = format!("extend {}<{}>", ty.name, params.join(", "));
            if params.is_empty() {
                cx.error(
                    file_id,
                    generics[0].name.span,
                    "E0202",
                    format!("`{}` takes no type arguments", ty.name),
                    "remove the `<...>`",
                );
            } else {
                let n = params.len();
                let i = cx.error(
                    file_id,
                    ty.span,
                    "E0202",
                    format!(
                        "`{}` takes {n} type argument{}, and `extend` names {}",
                        ty.name,
                        if n == 1 { "" } else { "s" },
                        generics.len()
                    ),
                    &format!("expected `{written}`"),
                );
                cx.help(
                    i,
                    format!("name its type parameters for the block: `{written} {{ ... }}`"),
                );
            }
        }
    }
    for (f, file) in program.files.iter().enumerate() {
        let mut v = Bodies {
            cx: &mut cx,
            file: FileId(f as u32),
            written: &mut types.written,
        };
        for item in &file.ast.items {
            v.item(item);
        }
    }
    types.pending = cx.pending;
    (types, cx.diags)
}

/// Lowers the types written inside bodies, and records the constants there
/// (`[x; N]`, `while … bound N`) for evaluation.
struct Bodies<'a, 'b> {
    cx: &'a mut Lower<'b>,
    file: FileId,
    written: &'a mut HashMap<(FileId, u32, u32), Ty>,
}

impl Bodies<'_, '_> {
    fn item(&mut self, item: &Item) {
        match &item.kind {
            ItemKind::Fn(decl) => self.visit_block(&decl.body),
            ItemKind::Extend { items, .. } => items.iter().for_each(|i| self.item(i)),
            ItemKind::System { members, .. } => {
                for m in members {
                    if let ast::SystemMember::Task(task) = m {
                        task.owns.iter().for_each(|o| self.visit_expr(&o.value));
                        task.state.iter().for_each(|s| self.visit_expr(&s.value));
                        self.visit_block(&task.body);
                    }
                }
            }
            _ => {}
        }
    }
}

impl Visitor for Bodies<'_, '_> {
    fn visit_type(&mut self, t: &Type) {
        let ty = self.cx.ty(self.file, t);
        self.written.insert((self.file, t.span.lo, t.span.hi), ty);
    }

    fn visit_expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::ArrayRepeat { count, .. } => {
                self.cx.constant(self.file, count, SIZE);
            }
            ExprKind::While { bound: Some(b), .. } => {
                self.cx.constant(self.file, b, SIZE);
            }
            _ => {}
        }
        walk_expr(self, e);
    }
}

enum AliasState {
    InProgress,
    Done(Ty),
}

/// What a built-in generic type takes: positional type arguments, then
/// positional constants, then named arguments.
struct Shape {
    types: usize,
    consts: usize,
    named: &'static [&'static str],
    written: &'static str,
}

fn shape(name: &str) -> Option<Shape> {
    let s = |types, consts, named, written| Shape {
        types,
        consts,
        named,
        written,
    };
    Some(match name {
        "Option" => s(1, 0, &[], "Option<T>"),
        "Result" => s(2, 0, &[], "Result<T, E>"),
        "Full" => s(1, 0, &[], "Full<T>"),
        "OutOfMemory" => s(1, 0, &[], "OutOfMemory<T>"),
        "Owned" => s(1, 0, &[], "Owned<T>"),
        "PerCore" => s(1, 0, &[], "PerCore<Channel<T, capacity = 16, overflow = reject>>"),
        "Replies" => s(1, 0, &["slots"], "PerCore<Replies<T, slots = N>>"),
        "Vec" => s(1, 1, &[], "Vec<T, N>"),
        "Ring" => s(1, 1, &[], "Ring<T, N>"),
        "Pool" => s(1, 1, &[], "Pool<T, N>"),
        "List" => s(1, 0, &[], "List<T, in main>"),
        "Box" => s(1, 0, &[], "Box<T, in main>"),
        "Slot" => s(1, 1, &[], "Slot<dyn Sensor, 64>"),
        "Text" => s(0, 0, &[], "Text<in main>"),
        "HashMap" => s(2, 0, &[], "HashMap<K, V, in main>"),
        "Heap" => s(
            0,
            0,
            &["limit", "exhausted"],
            "Heap<limit = 64 MiB, exhausted = raise>",
        ),
        "TaskGroup" => s(0, 0, &["capacity"], "TaskGroup<capacity = 100>"),
        "Channel" => s(
            1,
            0,
            &["capacity", "overflow"],
            "Channel<T, capacity = N, overflow = P>",
        ),
        _ => return None,
    })
}

/// "`a`", "`a` and `b`", "`a`, `b` and `c`".
fn list(items: &[&str]) -> String {
    let quoted: Vec<String> = items.iter().map(|i| format!("`{i}`")).collect();
    match quoted.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => quoted.join(""),
    }
}

const SIZE: Ty = Ty::Int(IntTy::Size);

pub(crate) fn scalar(name: &str) -> Option<Ty> {
    Some(match name {
        "Int8" => Ty::Int(IntTy::I8),
        "Int16" => Ty::Int(IntTy::I16),
        "Int32" | "Int" => Ty::Int(IntTy::I32),
        "Int64" => Ty::Int(IntTy::I64),
        "UInt8" => Ty::Int(IntTy::U8),
        "UInt16" => Ty::Int(IntTy::U16),
        "UInt32" => Ty::Int(IntTy::U32),
        "UInt64" => Ty::Int(IntTy::U64),
        "Size" => Ty::Int(IntTy::Size),
        "Float32" | "Float" => Ty::Float(FloatTy::F32),
        "Float64" => Ty::Float(FloatTy::F64),
        "Bool" => Ty::Bool,
        "Char" => Ty::Char,
        "Str" => Ty::Str,
        "Instant" => Ty::Instant,
        "RangeError" => Ty::Std(crate::ty::StdEnum::RangeError),
        "EncodeError" => Ty::Std(crate::ty::StdEnum::EncodeError),
        "DecodeError" => Ty::Std(crate::ty::StdEnum::DecodeError),
        _ => return None,
    })
}

pub(crate) fn quantity(name: &str) -> Option<QuantityKind> {
    use QuantityKind::*;
    [
        Duration,
        Hertz,
        Volt,
        Ampere,
        Watt,
        Celsius,
        TempDelta,
        Meter,
        MeterPerSecond,
        Radian,
        Bytes,
        Kilogram,
        Newton,
        NewtonSecond,
        MeterPerSecondSquared,
        Pascal,
    ]
    .into_iter()
    .find(|q| q.name() == name)
}

struct Lower<'a> {
    program: &'a Program,
    res: &'a Resolution,
    diags: Vec<Diagnostic>,
    aliases: HashMap<DefId, AliasState>,
    pending: HashMap<(FileId, u32, u32), (Expr, Ty)>,
    /// The program's heaps and their `exhausted` policies, for `in h`.
    heaps: HashMap<String, Exhausted>,
    /// Each file's `@default_alloc` heap, for collections without `in h`.
    defaults: HashMap<FileId, String>,
    /// Each trait's associated types' bounds and defaults (SPEC F.8).
    assoc: HashMap<(DefId, String), AssocDecl>,
}

/// What a trait says of one of its associated types: `type Output: Debug
/// = Int32` (SPEC F.8). Both are in terms of the trait's own parameters:
/// `Self` is 0, then the trait's type parameters.
#[derive(Clone, Debug, Default)]
pub struct AssocDecl {
    pub bounds: Vec<Bound>,
    pub default: Option<Ty>,
}

/// The heap each file names with `@default_alloc(h)` before its first item
/// (SPEC E.7). Mistakes are reported by the attribute checks.
fn default_heaps(program: &Program, heaps: &HashMap<String, Exhausted>) -> HashMap<FileId, String> {
    let mut out = HashMap::new();
    for (f, file) in program.files.iter().enumerate() {
        let Some(item) = file.ast.items.first() else {
            continue;
        };
        for a in item.attrs.iter().filter(|a| a.name.name == "default_alloc") {
            if let [aether_syntax::ast::Arg { name: None, value }] = &a.args[..]
                && let ExprKind::Name(id) = &value.kind
                && heaps.contains_key(&id.name)
            {
                out.entry(FileId(f as u32)).or_insert_with(|| id.name.clone());
            }
        }
    }
    out
}

/// Each heap's name and policy, read from the declarations (SPEC E.2). A
/// missing or unknown policy counts as `raise`; it's reported where the
/// heap's own type is lowered.
pub(crate) fn heap_policies(program: &Program) -> HashMap<String, Exhausted> {
    let mut out = HashMap::new();
    for file in &program.files {
        for item in &file.ast.items {
            let ItemKind::System { members, .. } = &item.kind else {
                continue;
            };
            for m in members {
                let SystemMember::Heap { name, ty, .. } = m else {
                    continue;
                };
                let policy = match &ty.kind {
                    TypeKind::Path { args, .. } => args.iter().find_map(|a| match a {
                        GenericArg::Named { name, value } if name.name == "exhausted" => match &value.kind {
                            ExprKind::Name(id) => Exhausted::from_name(&id.name),
                            _ => None,
                        },
                        _ => None,
                    }),
                    _ => None,
                };
                out.insert(name.name.clone(), policy.unwrap_or(Exhausted::Raise));
            }
        }
    }
    out
}

impl Lower<'_> {
    fn error(&mut self, file: FileId, span: Span, code: &'static str, message: String, label: &str) -> usize {
        let diag = Diagnostic::error(message).with_code(code);
        self.diags
            .push(self.program.file(file).source.primary(diag, span, label));
        self.diags.len() - 1
    }

    /// A device's layout (SPEC 3.8, `E0703`): offsets unique and aligned to
    /// the register's size, fields inside their register and apart, and no
    /// field with more access than its register. Offsets and bits written
    /// as literals are checked; the rare ones written with constants aren't.
    fn device_layout(&mut self, file: FileId, regs: &[ast::Register]) {
        fn int(e: &Expr) -> Option<u64> {
            match &e.kind {
                ExprKind::Number(aether_syntax::Number::Int(v)) => Some(*v),
                ExprKind::Paren(x) => int(x),
                _ => None,
            }
        }
        // The bits a field covers, as `lo..hi`.
        fn bits(e: &Expr) -> Option<(u64, u64)> {
            match &e.kind {
                ExprKind::Range {
                    lo: Some(lo),
                    hi: Some(hi),
                    inclusive,
                } => Some((int(lo)?, int(hi)? + u64::from(*inclusive))),
                ExprKind::Paren(x) => bits(x),
                _ => int(e).map(|b| (b, b + 1)),
            }
        }
        let mut offsets: Vec<(u64, &str)> = Vec::new();
        for r in regs {
            let size = match self.ty(file, &r.ty) {
                Ty::Int(i) => u64::from(i.bytes()),
                _ => continue,
            };
            if let Some(off) = int(&r.offset) {
                if let Some((_, other)) = offsets.iter().find(|(o, _)| *o == off) {
                    let other = other.to_string();
                    let i = self.error(
                        file,
                        r.offset.span,
                        "E0703",
                        format!("registers `{other}` and `{}` have the same offset", r.name.name),
                        "used twice",
                    );
                    self.help(i, "each register needs its own offset".into());
                } else if off % size != 0 {
                    let i = self.error(
                        file,
                        r.offset.span,
                        "E0703",
                        format!(
                            "register `{}` at offset {off:#x} isn't aligned to its size",
                            r.name.name
                        ),
                        "misaligned",
                    );
                    self.help(
                        i,
                        format!("a {size}-byte register's offset must be a multiple of {size}"),
                    );
                }
                offsets.push((off, &r.name.name));
            }
            let width = size * 8;
            let mut taken: Vec<(u64, u64, &str)> = Vec::new();
            for f in &r.fields {
                if let Some(acc) = f.access {
                    let more = match (r.access, acc) {
                        (ast::Access::Read, a) => a != ast::Access::Read,
                        (ast::Access::WriteOnly, a) => {
                            matches!(a, ast::Access::Read | ast::Access::ReadWrite)
                        }
                        _ => false,
                    };
                    if more {
                        self.error(
                            file,
                            f.span,
                            "E0703",
                            format!(
                                "field `{}` is `{}`, but its register `{}` is `{}`",
                                f.name.name,
                                acc.as_str(),
                                r.name.name,
                                r.access.as_str()
                            ),
                            "more access than its register",
                        );
                    }
                }
                let Some((lo, hi)) = bits(&f.bits) else { continue };
                if hi > width || lo >= hi {
                    let i = self.error(
                        file,
                        f.bits.span,
                        "E0703",
                        format!(
                            "field `{}` doesn't fit in register `{}`",
                            f.name.name, r.name.name
                        ),
                        "outside the register",
                    );
                    self.help(i, format!("`{}` has bits 0 to {}", r.name.name, width - 1));
                    continue;
                }
                if let Some((_, _, other)) = taken.iter().find(|(a, b, _)| lo < *b && *a < hi) {
                    let other = other.to_string();
                    self.error(
                        file,
                        f.bits.span,
                        "E0703",
                        format!("fields `{other}` and `{}` overlap", f.name.name),
                        "bits already used",
                    );
                }
                taken.push((lo, hi, &f.name.name));
            }
        }
    }

    fn help(&mut self, index: usize, text: String) {
        let d = std::mem::replace(&mut self.diags[index], Diagnostic::error(""));
        self.diags[index] = d.help(text);
    }

    /// The trait `dyn name` names; the resolver reported anything else.
    fn dyn_of(&self, file: FileId, name: &ast::Ident) -> Option<DefId> {
        match self.res.get(file, name.span) {
            Some(Res::Def(t)) if self.res.def(t).kind == DefKind::Trait => Some(t),
            _ => None,
        }
    }

    fn item(&mut self, file: FileId, id: DefId, item: &Item, types: &mut Types) -> Option<ItemSig> {
        Some(match &item.kind {
            ItemKind::Const { ty, .. } => ItemSig::Const(ty.as_ref().map(|t| self.ty(file, t))),
            ItemKind::TypeAlias { .. } => ItemSig::Alias(self.alias(id)),
            ItemKind::Struct { fields, .. } => ItemSig::Struct(
                fields
                    .iter()
                    .map(|f| FieldSig {
                        name: f.name.name.clone(),
                        ty: self.ty(file, &f.ty),
                        is_pub: f.is_pub,
                    })
                    .collect(),
            ),
            ItemKind::Enum { variants, .. } => ItemSig::Enum(
                variants
                    .iter()
                    .map(|v| VariantSig {
                        name: v.name.name.clone(),
                        payload: v.payload.iter().map(|t| self.ty(file, t)).collect(),
                    })
                    .collect(),
            ),
            ItemKind::Fn(decl) => ItemSig::Fn(FnSig {
                is_async: decl.is_async,
                generics: fn_generics(self.program, self.res, id),
                consts: fn_generics(self.program, self.res, id)
                    .iter()
                    .enumerate()
                    .map(|(i, _)| {
                        generic_params(self.program, self.res, id)
                            .get(i)
                            .is_some_and(|g| g.is_const())
                    })
                    .collect(),
                bounds: self.bounds(file, id, decl),
                assoc: self.res.assoc_params.get(&id).cloned().unwrap_or_default(),
                outer: type_params(self.program, self.res, id).len() - decl.generics.len(),
                self_param: decl.self_param,
                params: decl
                    .params
                    .iter()
                    .map(|p| (p.name.name.clone(), self.ty(file, &p.ty)))
                    .collect(),
                ret: decl.ret.as_ref().map_or_else(Ty::unit, |t| self.ty(file, t)),
                trait_: match self.res.def(id).kind {
                    DefKind::TraitMethod { trait_ } => Some(trait_),
                    _ => None,
                },
            }),
            ItemKind::Packet { fields, .. } => {
                let sigs: Vec<PacketFieldSig> = fields
                    .iter()
                    .map(|f| PacketFieldSig {
                        name: f.name.name.clone(),
                        ty: self.ty(file, &f.ty),
                        wire: f.wire.as_ref().map(|w| self.ty(file, w)),
                    })
                    .collect();
                // Every field goes on the wire as an integer (SPEC 3.10):
                // its `as` type, or without one, its own type.
                for (f, sig) in fields.iter().zip(&sigs) {
                    let (t, span) = match (&sig.wire, &f.wire) {
                        (Some(w), Some(ast_w)) => (w, ast_w.span),
                        _ => (&sig.ty, f.ty.span),
                    };
                    if !matches!(t, Ty::Int(_) | Ty::Range { .. } | Ty::Error) {
                        let i = self.error(
                            file,
                            span,
                            "E0203",
                            format!("packet field `{}` needs an integer wire type", f.name.name),
                            "not an integer",
                        );
                        let help = if f.wire.is_some() {
                            "the type after `as` must be an integer type, from `UInt8` to `Int64`".to_string()
                        } else {
                            "write `as` and an integer type, such as `as UInt8` (and `per`, for a quantity)"
                                .to_string()
                        };
                        self.help(i, help);
                    }
                    // A quantity is scaled to its integer: it needs `per`,
                    // in a unit of its own kind.
                    if let Ty::Quantity(kind) = &sig.ty
                        && f.wire.is_some()
                    {
                        let base = aether_syntax::units::UNITS
                            .iter()
                            .find(|u| u.kind == *kind && u.scale == 1.0)
                            .map_or("", |u| u.symbol);
                        match f.per.as_ref().map(|p| (p, &p.kind)) {
                            None => {
                                let i = self.error(
                                    file,
                                    f.name.span,
                                    "E0203",
                                    format!(
                                        "packet field `{}` is a quantity, so it needs `per`",
                                        f.name.name
                                    ),
                                    "no scale",
                                );
                                self.help(
                                    i,
                                    format!(
                                        "write the step one wire unit stands for, such as `per 1 {}`",
                                        base
                                    ),
                                );
                            }
                            Some((p, ast::ExprKind::Quantity(_, unit))) if unit.kind != *kind => {
                                let i = self.error(
                                    file,
                                    p.span,
                                    "E0203",
                                    format!(
                                        "the scale of `{}` is in `{}`, but the field is a {}",
                                        f.name.name,
                                        unit.symbol,
                                        kind.name()
                                    ),
                                    "a different dimension",
                                );
                                self.help(i, format!("use a unit of {}, such as `{}`", kind.name(), base));
                            }
                            _ => {}
                        }
                    }
                }
                ItemSig::Packet(sigs)
            }
            ItemKind::Device { regs, .. } => {
                self.device_layout(file, regs);
                ItemSig::Device(
                    regs.iter()
                        .map(|r| RegisterSig {
                            name: r.name.name.clone(),
                            ty: self.ty(file, &r.ty),
                            fields: r
                                .fields
                                .iter()
                                .map(|f| (f.name.name.clone(), self.ty(file, &f.ty)))
                                .collect(),
                        })
                        .collect(),
                )
            }
            ItemKind::Board { members, .. } => ItemSig::Board(
                members
                    .iter()
                    .filter_map(|m| match m {
                        ast::BoardMember::Peripheral { name, ty, .. } => {
                            Some((name.name.clone(), self.ty(file, ty)))
                        }
                        ast::BoardMember::Setting { .. } => None,
                    })
                    .collect(),
            ),
            ItemKind::System { members, .. } => {
                for m in members {
                    match m {
                        ast::SystemMember::Channel { name, ty, .. }
                        | ast::SystemMember::Pool { name, ty, .. }
                        | ast::SystemMember::Heap { name, ty, .. } => {
                            let t = self.ty(file, ty);
                            if let Some(Res::Local(l)) = self.res.get(file, name.span) {
                                types.locals.insert(l, t);
                            }
                        }
                        ast::SystemMember::Task(task) => {
                            for s in &task.state {
                                let t = self.ty(file, &s.ty);
                                if let Some(Res::Local(l)) = self.res.get(file, s.name.span) {
                                    types.locals.insert(l, t);
                                }
                            }
                        }
                        ast::SystemMember::Executor { name, .. } => {
                            if let Some(Res::Local(l)) = self.res.get(file, name.span) {
                                types.locals.insert(l, Ty::Executor);
                            }
                        }
                        ast::SystemMember::Board { .. } => {}
                    }
                }
                ItemSig::System
            }
            ItemKind::ComptimeAssert(_)
            | ItemKind::Extend { .. }
            | ItemKind::Trait { .. }
            | ItemKind::AssocType { .. }
            | ItemKind::Error => {
                return None;
            }
        })
    }

    /// Expands a type alias, reporting one that refers to itself.
    fn alias(&mut self, id: DefId) -> Ty {
        match self.aliases.get(&id) {
            Some(AliasState::Done(t)) => return t.clone(),
            Some(AliasState::InProgress) => return Ty::Error,
            None => {}
        }
        let Some(path) = self.res.def(id).item else {
            return Ty::Error;
        };
        let top = &self.program.file(path.file).ast.items[path.index];
        // `type Output = Celsius` in an `impl` block is a member of it.
        let item = match (&top.kind, path.member) {
            (ItemKind::Extend { items, .. }, Some(m)) => &items[m],
            _ => top,
        };
        let ItemKind::TypeAlias { ty, .. } = &item.kind else {
            return Ty::Error;
        };
        self.aliases.insert(id, AliasState::InProgress);
        let t = self.ty(path.file, ty);
        self.aliases.insert(id, AliasState::Done(t.clone()));
        t
    }

    /// Lowers a written type.
    pub fn ty(&mut self, file: FileId, ty: &Type) -> Ty {
        match &ty.kind {
            TypeKind::Path { segments, args } => self.path(file, ty.span, segments, args),
            TypeKind::Array { elem, len } => {
                Ty::Array(Box::new(self.ty(file, elem)), self.constant(file, len, SIZE))
            }
            TypeKind::Slice(t) => Ty::Slice(Box::new(self.ty(file, t))),
            TypeKind::Dyn(name) => {
                if self.dyn_of(file, name).is_some() {
                    let i = self.error(
                        file,
                        ty.span,
                        "E0201",
                        format!(
                            "`dyn {}` can only be used behind a reference or in a `Box`",
                            name.name
                        ),
                        "its size isn't known",
                    );
                    self.help(
                        i,
                        format!(
                            "borrow it as `&dyn {0}`, or keep it in a heap as `Box<dyn {0}, in main>`",
                            name.name
                        ),
                    );
                }
                Ty::Error
            }
            TypeKind::Ref { mutable, inner } => {
                let inner = match &inner.kind {
                    // `&dyn Shape` (SPEC F.12).
                    TypeKind::Dyn(name) => self.dyn_of(file, name).map_or(Ty::Error, Ty::Dyn),
                    _ => self.ty(file, inner),
                };
                if *mutable && matches!(inner, Ty::Fn { .. }) {
                    self.error(
                        file,
                        ty.span,
                        "E0190",
                        "`&var fn` is not in the language".into(),
                        "a closure is borrowed with `&`",
                    );
                    return Ty::Error;
                }
                Ty::Ref {
                    mutable: *mutable,
                    inner: Box::new(inner),
                }
            }
            TypeKind::Fn { params, ret } => Ty::Fn {
                params: params.iter().map(|t| self.ty(file, t)).collect(),
                ret: Box::new(match ret {
                    Some(r) => self.ty(file, r),
                    None => Ty::unit(),
                }),
            },
            TypeKind::Tuple(ts) => Ty::Tuple(ts.iter().map(|t| self.ty(file, t)).collect()),
            TypeKind::Option(t) => Ty::Option(Box::new(self.ty(file, t))),
            TypeKind::Range {
                base,
                lo,
                hi,
                inclusive,
            } => {
                let b = self.ty(file, base);
                let base = match b {
                    Ty::Int(i) => i,
                    // Narrowing a range type again keeps its base.
                    Ty::Range { base, .. } => base,
                    Ty::Error => return Ty::Error,
                    other => {
                        let shown = other.display(self.res);
                        let i = self.error(
                            file,
                            base.span,
                            "E0201",
                            format!("`range` needs an integer type, found `{shown}`"),
                            "not an integer type",
                        );
                        if matches!(other, Ty::Quantity(_) | Ty::Float(_)) {
                            self.help(
                                i,
                                "range types are for integers; check a quantity's bounds with a comparison"
                                    .into(),
                            );
                        }
                        return Ty::Error;
                    }
                };
                Ty::Range {
                    base,
                    lo: self.constant(file, lo, Ty::Int(base)),
                    hi: self.constant(file, hi, Ty::Int(base)),
                    inclusive: *inclusive,
                }
            }
            TypeKind::Error => Ty::Error,
        }
    }

    /// A constant inside a type. It's kept as an expression, and recorded
    /// with the type it must have, until constant evaluation.
    fn constant(&mut self, file: FileId, e: &Expr, expected: Ty) -> Const {
        // `N` itself, a constant parameter, is known at each use.
        if let ExprKind::Name(n) = &e.kind
            && let Some(Res::Local(l)) = self.res.get(file, n.span)
            && let aether_resolve::LocalKind::ConstParam { index } = self.res.local(l).kind
        {
            return Const::Param {
                index,
                name: n.name.clone(),
            };
        }
        self.pending
            .insert((file, e.span.lo, e.span.hi), (e.clone(), expected));
        Const::Expr {
            file,
            span: e.span,
            text: self.program.file(file).source.slice(e.span).to_string(),
        }
    }

    fn path(&mut self, file: FileId, span: Span, segments: &[ast::Ident], args: &[GenericArg]) -> Ty {
        // The resolver recorded every segment it used; the last one is
        // what the type names.
        let Some(res) = segments.iter().rev().find_map(|s| self.res.get(file, s.span)) else {
            return Ty::Error;
        };
        let name = segments.last().map_or("", |s| s.name.as_str());
        match res {
            Res::Prelude(p) if p.kind == PreludeKind::Type => {
                if let Some(t) = scalar(p.name).or_else(|| quantity(p.name).map(Ty::Quantity)) {
                    if !args.is_empty() {
                        self.no_args(file, span, p.name);
                    }
                    return t;
                }
                match shape(p.name) {
                    Some(shape) => self.generic(file, span, p.name, &shape, args),
                    None => Ty::Error,
                }
            }
            Res::Def(id) | Res::SelfType(id) => {
                let def = self.res.def(id);
                let t = match def.kind {
                    DefKind::TypeAlias => self.alias_use(file, span, id),
                    DefKind::Struct | DefKind::Enum if matches!(res, Res::Def(_)) => {
                        return self.adt_use(file, span, id, args);
                    }
                    // `Self` in `extend Pair<A, B>` is `Pair<A, B>`.
                    DefKind::Struct | DefKind::Enum => Ty::Adt(id, self_args(self.program, file, span)),
                    DefKind::Packet | DefKind::Device | DefKind::Board => Ty::Adt(id, Vec::new()),
                    DefKind::Builtin(_) => Ty::Builtin(id),
                    // `Self` in a trait: the implementing type, parameter 0.
                    DefKind::Trait if matches!(res, Res::SelfType(_)) => Ty::Param {
                        index: 0,
                        name: "Self".into(),
                    },
                    _ => Ty::Error,
                };
                if !args.is_empty() && !t.is_error() {
                    self.no_args(file, span, name);
                }
                t
            }
            Res::Local(l) => match self.res.local(l).kind {
                aether_resolve::LocalKind::TypeParam { index } => {
                    if !args.is_empty() {
                        self.no_args(file, span, name);
                    }
                    // `T.Output` is shown as written.
                    let name = segments
                        .iter()
                        .map(|s| s.name.as_str())
                        .collect::<Vec<_>>()
                        .join(".");
                    Ty::Param { index, name }
                }
                _ => Ty::Error,
            },
            _ => Ty::Error,
        }
    }

    /// A struct or enum named in a type, with its type arguments: as many
    /// as it has type parameters (`E0202`).
    fn adt_use(&mut self, file: FileId, span: Span, id: DefId, args: &[GenericArg]) -> Ty {
        let generics = generic_params(self.program, self.res, id);
        let params = type_params(self.program, self.res, id);
        let name = self.res.def(id).name.clone();
        if params.is_empty() {
            if !args.is_empty() {
                self.no_args(file, span, &name);
            }
            return Ty::Adt(id, Vec::new());
        }
        let written = format!("{name}<{}>", params.join(", "));
        let mut tys = Vec::new();
        for (i, a) in args.iter().enumerate() {
            let want_const = generics.get(i).and_then(|g| g.ty.as_ref());
            match (a, want_const) {
                // `Buf<T, 8>` and `Buf<T, N>`.
                (GenericArg::Const(e), Some(t)) => {
                    let t = self.ty(file, t);
                    tys.push(Ty::Value(self.constant(file, e, t)));
                }
                (
                    GenericArg::Type(ast::Type {
                        kind: TypeKind::Path { segments, args: a },
                        ..
                    }),
                    Some(_),
                ) if segments.len() == 1 && a.is_empty() => match self.res.get(file, segments[0].span) {
                    Some(Res::Local(l)) => match self.res.local(l).kind {
                        aether_resolve::LocalKind::ConstParam { index } => {
                            tys.push(Ty::Value(Const::Param {
                                index,
                                name: segments[0].name.clone(),
                            }))
                        }
                        _ => return self.wants_const(file, segments[0].span, &name, &generics[i].name.name),
                    },
                    _ => return self.wants_const(file, segments[0].span, &name, &generics[i].name.name),
                },
                (GenericArg::Type(t), Some(_)) => {
                    return self.wants_const(file, t.span, &name, &generics[i].name.name);
                }
                (GenericArg::Type(t), None) => tys.push(self.ty(file, t)),
                (GenericArg::Const(e), None) => {
                    self.error(
                        file,
                        e.span,
                        "E0202",
                        format!("expected a type argument for `{name}`, found a value"),
                        "not a type",
                    );
                    return Ty::Error;
                }
                (GenericArg::Named { name: n, .. } | GenericArg::In(n), _) => {
                    self.error(
                        file,
                        n.span,
                        "E0202",
                        format!("`{name}` takes only type arguments: `{written}`"),
                        "not a type",
                    );
                    return Ty::Error;
                }
            }
        }
        if tys.len() != params.len() {
            let n = params.len();
            let i = self.error(
                file,
                span,
                "E0202",
                format!(
                    "`{name}` takes {n} type argument{}, found {}",
                    if n == 1 { "" } else { "s" },
                    tys.len()
                ),
                &format!("expected `{written}`"),
            );
            if tys.is_empty() {
                self.help(i, format!("write the types it holds, as in `{written}`"));
            }
            return Ty::Error;
        }
        Ty::Adt(id, tys)
    }

    /// Each parameter's traits: those after its name, then those in the
    /// function's `where` clause.
    fn bounds(&mut self, file: FileId, id: DefId, decl: &ast::FnDecl) -> Vec<Vec<Bound>> {
        let params = generic_params(self.program, self.res, id);
        let mut out: Vec<Vec<Bound>> = params
            .iter()
            .map(|g| g.bounds.iter().filter_map(|b| self.bound(file, b)).collect())
            .collect();
        // `Self` in a trait's method has the trait, so a default body can
        // call the other methods (SPEC F.5), with the trait's own
        // parameters as its arguments (F.14).
        if let DefKind::TraitMethod { trait_ } = self.res.def(id).kind
            && let Some(slot) = out.first_mut()
        {
            let n = trait_params(self.program, self.res, trait_).len();
            let args = params
                .iter()
                .enumerate()
                .skip(1)
                .take(n)
                .map(|(i, g)| param_ty(i as u32, g))
                .collect();
            slot.push(Bound::Trait(trait_, args));
        }
        // `T.Output` meets what the trait says of `Output` (SPEC F.8),
        // with `T` for `Self` and its bound's arguments for the trait's.
        for a in self.res.assoc_params.get(&id).into_iter().flatten() {
            let Some(decl) = self.assoc.get(&(a.trait_, a.name.clone())) else {
                out.push(Vec::new());
                continue;
            };
            let name = params
                .get(a.param as usize)
                .map_or(String::new(), |g| g.name.name.clone());
            let mut args = vec![Ty::Param { index: a.param, name }];
            if let Some(b) = out.get(a.param as usize) {
                args.extend(
                    b.iter()
                        .find_map(|b| match b {
                            Bound::Trait(t, x) if *t == a.trait_ => Some(x.clone()),
                            _ => None,
                        })
                        .unwrap_or_default(),
                );
            }
            out.push(decl.bounds.iter().map(|b| b.subst(&args)).collect());
        }
        for w in &decl.where_ {
            // `where T.Output: Debug` bounds the hidden parameter.
            let at = w.assoc.as_ref().map_or(w.param.span, |a| a.span);
            if let Some(Res::Local(l)) = self.res.get(file, at)
                && let aether_resolve::LocalKind::TypeParam { index } = self.res.local(l).kind
            {
                let bounds: Vec<Bound> = w.bounds.iter().filter_map(|b| self.bound(file, b)).collect();
                if let Some(slot) = out.get_mut(index as usize) {
                    slot.extend(bounds);
                }
            }
        }
        for b in &mut out {
            let mut seen = Vec::new();
            b.retain(|t| {
                let new = !seen.contains(t);
                seen.push(t.clone());
                new
            });
        }
        out
    }

    /// A written bound. The resolver records the program's traits; a name
    /// it left alone is one of the language's own. A trait gets as many
    /// type arguments as it has parameters (`E0202`).
    fn bound(&mut self, file: FileId, b: &ast::TraitRef) -> Option<Bound> {
        match self.res.get(file, b.name.span) {
            Some(Res::Def(t)) if self.res.def(t).kind == DefKind::Trait => {
                let args = self.trait_args(file, t, &b.name, &b.args)?;
                Some(Bound::Trait(t, args))
            }
            None => {
                let tr = crate::attrs::Trait::bound(&b.name.name)?;
                if !b.args.is_empty() {
                    self.error(
                        file,
                        b.name.span,
                        "E0202",
                        format!("`{}` takes no type arguments", b.name.name),
                        "remove the `<...>`",
                    );
                    return None;
                }
                Some(Bound::Builtin(tr))
            }
            _ => None,
        }
    }

    /// The type arguments a written trait gives: as many as the trait has
    /// parameters (`E0202` otherwise).
    pub fn trait_args(
        &mut self,
        file: FileId,
        trait_: DefId,
        name: &ast::Ident,
        args: &[Type],
    ) -> Option<Vec<Ty>> {
        let params = trait_params(self.program, self.res, trait_);
        if args.len() != params.len() {
            let n = params.len();
            let i = self.error(
                file,
                name.span,
                "E0202",
                format!(
                    "`{}` takes {n} type argument{}, but {} {} given",
                    name.name,
                    if n == 1 { "" } else { "s" },
                    args.len(),
                    if args.len() == 1 { "was" } else { "were" }
                ),
                &format!("expected {n}"),
            );
            if n > 0 {
                self.help(i, format!("write it as `{}<{}>`", name.name, params.join(", ")));
            }
            return None;
        }
        Some(args.iter().map(|t| self.ty(file, t)).collect())
    }

    /// `E0202`: a type where a struct or enum's constant parameter wants a
    /// value.
    fn wants_const(&mut self, file: FileId, span: Span, name: &str, param: &str) -> Ty {
        self.error(
            file,
            span,
            "E0202",
            format!("`{name}` wants a constant for `{param}`, found a type"),
            "not a constant",
        );
        Ty::Error
    }

    fn alias_use(&mut self, file: FileId, span: Span, id: DefId) -> Ty {
        if let Some(AliasState::InProgress) = self.aliases.get(&id) {
            let name = self.res.def(id).name.clone();
            self.error(
                file,
                span,
                "E0116",
                format!("the type alias `{name}` refers to itself"),
                "used inside its own definition",
            );
            // Report the cycle once.
            self.aliases.insert(id, AliasState::Done(Ty::Error));
            return Ty::Error;
        }
        self.alias(id)
    }

    fn no_args(&mut self, file: FileId, span: Span, name: &str) {
        self.error(
            file,
            span,
            "E0202",
            format!("`{name}` takes no type arguments"),
            "remove the `<...>`",
        );
    }

    /// Checks and lowers a built-in generic type's arguments.
    fn generic(&mut self, file: FileId, span: Span, name: &str, shape: &Shape, args: &[GenericArg]) -> Ty {
        let positional: Vec<&GenericArg> = args
            .iter()
            .filter(|a| !matches!(a, GenericArg::Named { .. } | GenericArg::In(_)))
            .collect();
        // `in h`: only growable collections take one, and they need it.
        let heap = args.iter().find_map(|a| match a {
            GenericArg::In(h) => Some(h),
            _ => None,
        });
        let heap = match (heap, name) {
            (Some(h), "List" | "Text" | "HashMap" | "Box") => {
                if !self.heaps.contains_key(&h.name) {
                    let i = self.error(
                        file,
                        h.span,
                        "E0111",
                        format!("there is no heap `{}`", h.name),
                        "not a heap",
                    );
                    self.help(
                        i,
                        "declare it in the system: `heap main: Heap<limit = 64 MiB, exhausted = raise>`"
                            .into(),
                    );
                    return Ty::Error;
                }
                Some(h.name.clone())
            }
            (None, "List" | "Text" | "HashMap" | "Box") if self.defaults.contains_key(&file) => {
                self.defaults.get(&file).cloned()
            }
            (None, "List" | "Text" | "HashMap" | "Box") => {
                let i = self.error(
                    file,
                    span,
                    "E0202",
                    format!("`{name}` needs the heap it allocates from"),
                    "no heap",
                );
                self.help(
                    i,
                    format!(
                        "name it: `{}`, or set the file's default with `@default_alloc(main)`",
                        shape.written
                    ),
                );
                return Ty::Error;
            }
            (Some(h), _) => {
                self.error(
                    file,
                    h.span,
                    "E0202",
                    format!("`{name}` doesn't allocate, so it takes no heap"),
                    "remove `in ...`",
                );
                return Ty::Error;
            }
            (None, _) => None,
        };
        let wanted = shape.types + shape.consts;
        if positional.len() != wanted {
            let i = self.error(
                file,
                span,
                "E0202",
                format!(
                    "`{name}` takes {wanted} positional argument{}, but {} {} given",
                    if wanted == 1 { "" } else { "s" },
                    positional.len(),
                    if positional.len() == 1 { "was" } else { "were" }
                ),
                &format!("expected `{}`", shape.written),
            );
            if args.is_empty() && shape.named.is_empty() {
                self.help(i, format!("write it as `{}`", shape.written));
            }
            return Ty::Error;
        }
        let mut types = Vec::new();
        let mut consts = Vec::new();
        for (i, a) in positional.iter().enumerate() {
            if i < shape.types {
                match a {
                    // `Box<dyn Shape, in main>` (SPEC F.13).
                    GenericArg::Type(t)
                        if matches!(name, "Box" | "Slot") && matches!(t.kind, TypeKind::Dyn(_)) =>
                    {
                        let TypeKind::Dyn(n) = &t.kind else { unreachable!() };
                        types.push(self.dyn_of(file, n).map_or(Ty::Error, Ty::Dyn));
                    }
                    GenericArg::Type(t) => types.push(self.ty(file, t)),
                    GenericArg::Const(e) => {
                        self.error(
                            file,
                            e.span,
                            "E0202",
                            format!("expected a type argument for `{name}`, found a value"),
                            "not a type",
                        );
                        return Ty::Error;
                    }
                    GenericArg::Named { .. } | GenericArg::In(_) => unreachable!(),
                }
            } else {
                match self.const_arg(file, name, a) {
                    Some(c) => consts.push(c),
                    None => return Ty::Error,
                }
            }
        }

        // Named arguments: each known, at most once, all present.
        let mut named: HashMap<&str, &Expr> = HashMap::new();
        for a in args {
            let GenericArg::Named { name: n, value } = a else {
                continue;
            };
            if !shape.named.contains(&n.name.as_str()) {
                let i = self.error(
                    file,
                    n.span,
                    "E0202",
                    format!("`{name}` has no argument `{}`", n.name),
                    "unknown argument",
                );
                let help = match aether_resolve::resolve::similar(&n.name, shape.named.iter().copied()) {
                    Some(s) => format!("a similar name exists: `{s}`"),
                    None if shape.named.is_empty() => format!("`{name}` takes no named arguments"),
                    None => format!("the arguments are {}", list(shape.named)),
                };
                self.help(i, help);
                return Ty::Error;
            }
            if named.insert(n.name.as_str(), value).is_some() {
                self.error(
                    file,
                    n.span,
                    "E0202",
                    format!("`{}` is given more than once", n.name),
                    "given again here",
                );
                return Ty::Error;
            }
        }
        for want in shape.named {
            if !named.contains_key(want) {
                self.error(
                    file,
                    span,
                    "E0202",
                    format!("`{name}` needs `{want}`"),
                    &format!("expected `{}`", shape.written),
                );
                return Ty::Error;
            }
        }

        let mut types = types.into_iter();
        let mut consts = consts.into_iter();
        let mut next_ty = || Box::new(types.next().unwrap_or(Ty::Error));
        match name {
            "Option" => Ty::Option(next_ty()),
            "Result" => {
                let t = next_ty();
                Ty::Result(t, next_ty())
            }
            "Full" => Ty::Full(next_ty()),
            "OutOfMemory" => Ty::OutOfMemory(next_ty()),
            "Owned" => Ty::Owned(next_ty()),
            "PerCore" => match *next_ty() {
                t @ (Ty::Channel { .. } | Ty::Replies(..)) => Ty::PerCore(Box::new(t)),
                Ty::Error => Ty::Error,
                _ => {
                    self.error(
                        file,
                        span,
                        "E0407",
                        "`PerCore` takes a channel type: `PerCore<Channel<T, capacity = N, overflow = reject>>`, or `PerCore<Replies<T, slots = N>>`".into(),
                        "not a channel or reply slots",
                    );
                    Ty::Error
                }
            },
            "Vec" => Ty::Vec(next_ty(), consts.next().unwrap_or(Const::Value(0))),
            "Ring" => Ty::Ring(next_ty(), consts.next().unwrap_or(Const::Value(0))),
            "Pool" => Ty::Pool(next_ty(), consts.next().unwrap_or(Const::Value(0))),
            "List" => Ty::List(next_ty(), heap.unwrap_or_default()),
            "Text" => Ty::Text(heap.unwrap_or_default()),
            "Box" => Ty::Box(next_ty(), heap.unwrap_or_default()),
            // A slot holds a trait object (SPEC F.15).
            "Slot" => {
                let t = next_ty();
                if !matches!(*t, Ty::Dyn(_) | Ty::Error) {
                    let i = self.error(
                        file,
                        span,
                        "E0201",
                        "a `Slot` holds a trait object".into(),
                        "not `dyn Trait`",
                    );
                    self.help(
                        i,
                        "write the trait it holds, as in `Slot<dyn Sensor, 64>`; a value of one type needs no slot".into(),
                    );
                    return Ty::Error;
                }
                Ty::Slot(t, consts.next().unwrap_or(Const::Value(0)))
            }
            "HashMap" => {
                let k = next_ty();
                Ty::Map(k, next_ty(), heap.unwrap_or_default())
            }
            "Heap" => {
                let limit = self
                    .program
                    .file(file)
                    .source
                    .slice(named["limit"].span)
                    .to_string();
                match self.exhausted(file, named["exhausted"]) {
                    Some(exhausted) => Ty::Heap { limit, exhausted },
                    None => Ty::Error,
                }
            }
            "TaskGroup" => Ty::TaskGroup(self.constant(file, named["capacity"], SIZE)),
            "Replies" => {
                let elem = next_ty();
                Ty::Replies(elem, self.constant(file, named["slots"], SIZE))
            }
            "Channel" => {
                let elem = next_ty();
                let capacity = self.constant(file, named["capacity"], SIZE);
                let overflow = self.overflow(file, named["overflow"]);
                match overflow {
                    Some(overflow) => Ty::Channel {
                        elem,
                        capacity,
                        overflow,
                    },
                    None => Ty::Error,
                }
            }
            _ => Ty::Error,
        }
    }

    /// A constant argument (a capacity). A bare name like `N` parses as a
    /// type, so a path that resolved to a constant is accepted too.
    fn const_arg(&mut self, file: FileId, name: &str, arg: &GenericArg) -> Option<Const> {
        match arg {
            GenericArg::Const(e) => Some(self.constant(file, e, SIZE)),
            GenericArg::Type(t) => {
                if let TypeKind::Path { segments, args } = &t.kind
                    && args.is_empty()
                {
                    match segments.last().and_then(|s| self.res.get(file, s.span)) {
                        Some(Res::Def(id)) if self.res.def(id).kind == DefKind::Const => {
                            // Evaluated later as a name expression.
                            let e = Expr {
                                kind: ExprKind::Name(segments[segments.len() - 1].clone()),
                                span: t.span,
                            };
                            return Some(self.constant(file, &e, SIZE));
                        }
                        None | Some(Res::Error) => return None,
                        _ => {}
                    }
                }
                self.error(
                    file,
                    t.span,
                    "E0202",
                    format!("expected a capacity for `{name}`, found a type"),
                    "not a constant",
                );
                None
            }
            GenericArg::Named { .. } | GenericArg::In(_) => None,
        }
    }

    fn exhausted(&mut self, file: FileId, value: &Expr) -> Option<Exhausted> {
        if let ExprKind::Name(id) = &value.kind
            && let Some(e) = Exhausted::from_name(&id.name)
        {
            return Some(e);
        }
        let shown = self.program.file(file).source.slice(value.span).to_string();
        let i = self.error(
            file,
            value.span,
            "E0202",
            format!("unknown `exhausted` policy `{shown}`"),
            "not a policy",
        );
        self.help(
            i,
            "the policies are `raise` (raise `MemoryFault.Exhausted`) and `error` (return `Err(OutOfMemory)`)".into(),
        );
        None
    }

    fn overflow(&mut self, file: FileId, value: &Expr) -> Option<Overflow> {
        if let ExprKind::Name(id) = &value.kind
            && let Some(o) = Overflow::from_name(&id.name)
        {
            return Some(o);
        }
        let shown = self.program.file(file).source.slice(value.span).to_string();
        let i = self.error(
            file,
            value.span,
            "E0202",
            format!("unknown overflow policy `{shown}`"),
            "not a policy",
        );
        self.help(i, "the policies are `drop_oldest`, `reject` and `block`".into());
        None
    }
}
