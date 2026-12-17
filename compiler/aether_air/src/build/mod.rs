//! Lowering a checked program into AIR.
//!
//! [`lower`] expects a program that passed `aether check`: it relies on the
//! resolution and every expression's type, and doesn't report errors.
//!
//! - `mod.rs`: the module context (types, functions) and the function
//!   builder: locals, blocks, scopes, drop flags and cleanup blocks.
//! - `expr.rs`: expressions and statements.
//! - `call.rs`: calls, methods and the built-in operations.
//! - `pat.rs`: patterns, `match`, `if let`, `let … else` and loops.
//! - `system.rs`: systems and tasks.

mod call;
mod closure;
mod counter;
mod expr;
mod iter;
mod par;
mod pat;
mod system;

use std::collections::HashMap;

use aether_resolve::{DefId, DefKind, FileId, LocalId, Program, Res, Resolution};
use aether_syntax::ast::{self, ItemKind};
use aether_syntax::units::QuantityKind;
use aether_types::attrs::{Trait, supports};
use aether_types::{ItemSig, Types};

use crate::*;

/// Lowers a checked program into AIR.
pub fn lower(program: &Program, res: &Resolution, types: &Types) -> Module {
    let mut cx = Cx {
        program,
        res,
        types,
        module: Module::default(),
        adts: HashMap::new(),
        adt_instances: HashMap::new(),
        vtables: HashMap::new(),
        adt_depth: 0,
        std_adts: HashMap::new(),
        copy: HashMap::new(),
        fns: HashMap::new(),
        defs: HashMap::new(),
        instances: HashMap::new(),
        fn_values: HashMap::new(),
        queue: Vec::new(),
        subst: Vec::new(),
        items: HashMap::new(),
    };
    cx.module.board = program
        .modules
        .iter()
        .find_map(|m| m.name.strip_prefix("boards."))
        .map(str::to_string);
    let profile = aether_types::attrs::program_profile(program);
    cx.module.browser = profile == Some(aether_types::attrs::Profile::WasmBrowser);
    cx.module.native = profile == Some(aether_types::attrs::Profile::Native);
    cx.module.files = program.files.iter().map(|f| f.source.name.clone()).collect();
    cx.declare_adts();
    cx.declare_heaps();
    // Functions get their ids first, so calls can refer to any of them.
    let mut bodies = Vec::new();
    for (i, def) in res.defs.iter().enumerate() {
        let d = DefId(i as u32);
        if !matches!(def.kind, DefKind::Fn | DefKind::Method { .. }) {
            continue;
        }
        let Some(path) = def.item else { continue };
        // A generic function is built once for each set of type arguments
        // it's called with (`Cx::instance`).
        if matches!(types.items.get(&d), Some(aether_types::ItemSig::Fn(sig)) if !sig.generics.is_empty()) {
            continue;
        }
        let id = cx.reserve(cx.qualified(d));
        // Calls can see that it's async before its body is built.
        if let Some(aether_types::ItemSig::Fn(sig)) = types.items.get(&d)
            && sig.is_async
        {
            cx.module.functions[id.0 as usize].frame = Some(Frame::default());
        }
        cx.fns.insert(d, id);
        cx.defs.insert(id, (d, Vec::new()));
        bodies.push((d, path, id));
    }
    for (d, path, id) in bodies {
        let item = &program.file(path.file).ast.items[path.index];
        let item = match (&item.kind, path.member) {
            (ItemKind::Extend { items, .. }, Some(m)) => &items[m],
            _ => item,
        };
        let ItemKind::Fn(decl) = &item.kind else { continue };
        let f = cx.function(d, path.file, decl, cx.qualified(d));
        cx.module.functions[id.0 as usize] = f;
        if decl.extern_js {
            cx.module.js_imports.push(JsImport {
                function: id,
                name: decl.name.name.clone(),
                module: js_module(&program.file(path.file).source.name, &item.attrs),
            });
        }
        if item.attrs.iter().any(|a| a.name.name == "export") {
            cx.module.js_exports.push(id);
        }
    }
    cx.systems();
    // Generic functions' instances, including those instances call.
    while let Some((d, targs, id)) = cx.queue.pop() {
        let Some(path) = res.def(d).item else { continue };
        let item = &program.file(path.file).ast.items[path.index];
        // A trait's default body is built for each type that uses it.
        let item = match (&item.kind, path.member) {
            (ItemKind::Extend { items, .. } | ItemKind::Trait { items, .. }, Some(m)) => &items[m],
            _ => item,
        };
        let ItemKind::Fn(decl) = &item.kind else { continue };
        let name = cx.module.functions[id.0 as usize].name.clone();
        cx.subst = targs;
        let f = cx.function(d, path.file, decl, name);
        cx.subst = Vec::new();
        cx.module.functions[id.0 as usize] = f;
    }
    cx.module
}

/// What a system-level name stands for inside task bodies.
#[derive(Clone, Copy)]
enum SysItem {
    Channel(ChannelId),
    Pool(PoolId),
    /// A `PerCore` channel: its index in `System::core_channels`.
    CoreChannel(ChannelId),
    /// Reply slots: their index in `System::replies`.
    Replies(ChannelId),
    Executor,
}

pub(crate) struct Cx<'a> {
    program: &'a Program,
    res: &'a Resolution,
    types: &'a Types,
    module: Module,
    adts: HashMap<DefId, AdtId>,
    /// Instances of generic structs and enums, by definition and type
    /// arguments, declared when a type first uses them.
    adt_instances: HashMap<(DefId, Vec<aether_types::Ty>), AdtId>,
    /// How deeply instances are being declared inside each other, to stop
    /// a type that keeps growing (`struct S<T> { x: S<(T, T)> }`).
    adt_depth: u32,
    /// The built-in enums: `AdcError`, `UartError`, `RangeError`,
    /// `EncodeError`.
    std_adts: HashMap<&'static str, AdtId>,
    /// Which ADTs are `Copy`.
    copy: HashMap<AdtId, bool>,
    /// The vtable of each type made into each trait object, by the type
    /// and the trait's name (SPEC F.12).
    vtables: HashMap<(Ty, String), VtableId>,
    fns: HashMap<DefId, FnId>,
    /// The other way: the definition each source function comes from,
    /// and the type arguments of a generic function's instance.
    defs: HashMap<FnId, (DefId, Vec<aether_types::Ty>)>,
    /// Instances of generic functions, by definition and type arguments.
    instances: HashMap<(DefId, Vec<aether_types::Ty>), FnId>,
    /// Instances reserved and not yet built.
    queue: Vec<(DefId, Vec<aether_types::Ty>, FnId)>,
    /// The type arguments of the function being built, which its
    /// `Ty::Param`s stand for.
    subst: Vec<aether_types::Ty>,
    /// Channels and pools, by their resolved name.
    items: HashMap<LocalId, SysItem>,
    /// Functions named as values, and their `f.fn` (see `closure.rs`).
    fn_values: HashMap<DefId, FnId>,
}

const PERIPHERALS: &[&str] = &["Adc", "Uart", "Pin", "OutputPin", "Gpio", "SimSat", "ShrikeLite"];

impl<'a> Cx<'a> {
    /// The module a definition is in, and its name: `sensors.read`.
    /// `module.`, for a name in the module that defines `d`.
    fn module_prefix(&self, d: DefId) -> String {
        format!("{}.", self.program.module(self.res.def(d).module).name)
    }

    fn qualified(&self, d: DefId) -> String {
        let def = self.res.def(d);
        let module = &self.program.module(def.module).name;
        match def.kind {
            DefKind::Method { owner } | DefKind::TraitMethod { trait_: owner } => {
                format!("{module}.{}.{}", self.res.def(owner).name, def.name)
            }
            _ => format!("{module}.{}", def.name),
        }
    }

    /// The function a call of `d` with type arguments `targs` (none for
    /// a function that isn't generic) goes to: for a generic function, its
    /// instance for them, reserved and queued the first time.
    fn instance(&mut self, d: DefId, targs: Vec<aether_types::Ty>) -> FnId {
        if targs.is_empty() {
            return self.fns[&d];
        }
        if let Some(&id) = self.instances.get(&(d, targs.clone())) {
            return id;
        }
        let shown: Vec<String> = targs.iter().map(|t| t.display(self.res)).collect();
        let id = self.reserve(format!("{}<{}>", self.qualified(d), shown.join(", ")));
        // Calls can see that it's async before its body is built.
        if let Some(ItemSig::Fn(sig)) = self.types.items.get(&d)
            && sig.is_async
        {
            self.module.functions[id.0 as usize].frame = Some(Frame::default());
        }
        self.instances.insert((d, targs.clone()), id);
        self.defs.insert(id, (d, targs.clone()));
        self.queue.push((d, targs, id));
        id
    }

    /// Adds a function to be filled in later.
    fn reserve(&mut self, name: String) -> FnId {
        self.module.functions.push(Function {
            name,
            kind: FnKind::Fn,
            params: 0,
            locals: Vec::new(),
            blocks: Vec::new(),
            frame: None,
            loc: Loc::default(),
            scopes: Vec::new(),
        });
        FnId(self.module.functions.len() as u32 - 1)
    }

    /// The program's heaps, in declaration order (SPEC E.2).
    fn declare_heaps(&mut self) {
        for (f, file) in self.program.files.iter().enumerate() {
            for item in &file.ast.items {
                let ItemKind::System { members, .. } = &item.kind else {
                    continue;
                };
                for m in members {
                    let ast::SystemMember::Heap { name, .. } = m else {
                        continue;
                    };
                    let limit = self
                        .types
                        .consts
                        .heaps
                        .get(&(FileId(f as u32), name.span.lo))
                        .copied()
                        .unwrap_or(0);
                    let raise = self.types.heaps.get(&name.name) != Some(&aether_types::Exhausted::Error);
                    self.module.heaps.push(Heap {
                        name: name.name.clone(),
                        limit,
                        raise,
                    });
                }
            }
        }
    }

    /// The heap a `List<T, in h>` names.
    fn heap(&self, name: &str) -> HeapId {
        let i = self.module.heaps.iter().position(|h| h.name == name).unwrap_or(0);
        HeapId(i as u32)
    }

    fn declare_adts(&mut self) {
        let mut ids = Vec::new();
        for (i, def) in self.res.defs.iter().enumerate() {
            let d = DefId(i as u32);
            // A generic one is declared for each set of type arguments a
            // type gives it (`adt_instance`).
            if matches!(def.kind, DefKind::Struct | DefKind::Enum | DefKind::Packet)
                && aether_types::lower::type_params(self.program, self.res, d).is_empty()
            {
                let id = self.push_adt(self.qualified(d), AdtKind::Struct(Vec::new()));
                self.adts.insert(d, id);
                let copy = supports(
                    self.types,
                    self.res,
                    &aether_types::Ty::Adt(d, Vec::new()),
                    Trait::Copy,
                );
                self.copy.insert(id, copy);
                ids.push((d, id));
            }
        }
        for (d, id) in ids {
            let Some(kind) = self.adt_kind(d, &[]) else {
                continue;
            };
            self.module.adts[id.0 as usize].kind = kind;
        }
    }

    /// The vtable of `t` as a `dyn` of the trait named `trait_name`: its
    /// dispatchable methods in the trait's order, each the type's own or
    /// the trait's default (SPEC F.12).
    fn vtable(&mut self, t: &Ty, trait_name: &str) -> Option<VtableId> {
        let key = (t.clone(), trait_name.to_string());
        if let Some(&v) = self.vtables.get(&key) {
            return Some(v);
        }
        let Ty::Adt(aid) = t else { return None };
        let (owner, oargs) = self
            .adts
            .iter()
            .find(|(_, a)| *a == aid)
            .map(|(d, _)| (*d, Vec::new()))
            .or_else(|| {
                self.adt_instances
                    .iter()
                    .find(|(_, a)| *a == aid)
                    .map(|((d, args), _)| (*d, args.clone()))
            })?;
        let trait_ = (0..self.res.defs.len())
            .map(|i| DefId(i as u32))
            .find(|&d| self.res.def(d).kind == DefKind::Trait && self.qualified(d) == trait_name)?;
        let mut methods = Vec::new();
        for m in self.dyn_methods(trait_) {
            let name = &self.res.def(m).name;
            let own = self
                .res
                .methods
                .get(&owner)
                .and_then(|ms| ms.iter().copied().find(|&x| self.res.def(x).name == *name));
            let f = match own {
                Some(x) => self.instance(x, oargs.clone()),
                None => self.instance(m, vec![aether_types::Ty::Adt(owner, oargs.clone())]),
            };
            methods.push(f);
        }
        let shown = aether_types::Ty::Adt(owner, oargs).display(self.res);
        let id = VtableId(self.module.vtables.len() as u32);
        self.module.vtables.push(Vtable {
            name: format!("{trait_name} for {}{shown}", self.module_prefix(owner)),
            ty: t.clone(),
            methods,
        });
        self.vtables.insert(key, id);
        Some(id)
    }

    /// A trait's methods that a vtable holds, in order.
    fn dyn_methods(&self, trait_: DefId) -> Vec<DefId> {
        self.res
            .methods
            .get(&trait_)
            .into_iter()
            .flatten()
            .copied()
            .filter(|m| matches!(self.types.items.get(m), Some(ItemSig::Fn(sig)) if aether_types::traits::dispatchable(sig)))
            .collect()
    }

    /// The instance of the generic struct or enum `d` for `args`, declared
    /// the first time.
    fn adt_instance(&mut self, d: DefId, args: Vec<aether_types::Ty>) -> Option<AdtId> {
        if let Some(&id) = self.adt_instances.get(&(d, args.clone())) {
            return Some(id);
        }
        if self.adt_depth > 32 {
            return None;
        }
        let t = aether_types::Ty::Adt(d, args.clone());
        let name = format!("{}{}", self.module_prefix(d), t.display(self.res));
        let id = self.push_adt(name, AdtKind::Struct(Vec::new()));
        self.adt_instances.insert((d, args.clone()), id);
        let copy = supports(self.types, self.res, &t, Trait::Copy);
        self.copy.insert(id, copy);
        self.adt_depth += 1;
        let kind = self.adt_kind(d, &args);
        self.adt_depth -= 1;
        if let Some(kind) = kind {
            self.module.adts[id.0 as usize].kind = kind;
        }
        Some(id)
    }

    /// A struct, enum or packet's representation, with `args` for its type
    /// parameters.
    fn adt_kind(&mut self, d: DefId, args: &[aether_types::Ty]) -> Option<AdtKind> {
        Some(match self.types.items.get(&d) {
            Some(ItemSig::Struct(fields)) => AdtKind::Struct(
                fields
                    .iter()
                    .map(|f| {
                        let ty = f.ty.subst(args);
                        Field {
                            name: f.name.clone(),
                            unit: match &ty {
                                aether_types::Ty::Quantity(k) => Some(*k),
                                _ => None,
                            },
                            ty: self.ty(&ty),
                        }
                    })
                    .collect(),
            ),
            Some(ItemSig::Enum(variants)) => {
                let discriminants = self.types.consts.discriminants.get(&d);
                AdtKind::Enum {
                    tag: self.tag(d, variants.len()),
                    variants: variants
                        .iter()
                        .enumerate()
                        .map(|(i, v)| Variant {
                            name: v.name.clone(),
                            discriminant: discriminants
                                .and_then(|ds| ds.get(i).copied())
                                .unwrap_or(i as i128),
                            fields: v.payload.iter().map(|t| self.ty(&t.subst(args))).collect(),
                        })
                        .collect(),
                    fault: self.is_fault(d),
                }
            }
            Some(ItemSig::Packet(fields)) => AdtKind::Packet {
                fields: fields
                    .iter()
                    .enumerate()
                    .map(|(i, f)| PacketField {
                        name: f.name.clone(),
                        ty: self.ty(&f.ty),
                        wire: match &f.wire {
                            Some(aether_types::Ty::Int(t)) => Some(*t),
                            Some(aether_types::Ty::Range { base, .. }) => Some(*base),
                            _ => None,
                        },
                        per: self.packet_per(d, i),
                        unit: match &f.ty {
                            aether_types::Ty::Quantity(k) => Some(*k),
                            _ => None,
                        },
                    })
                    .collect(),
                apid: self.types.consts.apids.get(&d).copied(),
                telecommand: self.telecommand(d),
                sizes: self.types.consts.packet_sizes.get(&d).copied(),
            },
            _ => return None,
        })
    }

    fn push_adt(&mut self, name: String, kind: AdtKind) -> AdtId {
        self.module.adts.push(Adt { name, kind });
        AdtId(self.module.adts.len() as u32 - 1)
    }

    fn tag(&self, d: DefId, variants: usize) -> IntTy {
        match self.types.consts.reprs.get(&d) {
            Some(t) => *t,
            None if variants > 256 => IntTy::U16,
            None => IntTy::U8,
        }
    }

    fn item(&self, d: DefId) -> Option<(FileId, &'a ast::Item)> {
        let path = self.res.def(d).item?;
        Some((path.file, &self.program.file(path.file).ast.items[path.index]))
    }

    fn is_fault(&self, d: DefId) -> bool {
        self.item(d)
            .is_some_and(|(_, item)| item.attrs.iter().any(|a| a.name.name == "fault"))
    }

    /// Whether a packet has `@ccsds(kind = telecommand)`.
    fn telecommand(&self, d: DefId) -> bool {
        self.item(d).is_some_and(|(_, item)| {
            item.attrs.iter().filter(|a| a.name.name == "ccsds").any(|a| {
                a.args.iter().any(|x| {
                    x.name.as_ref().is_some_and(|n| n.name == "kind")
                        && matches!(&x.value.kind, ast::ExprKind::Name(id) if id.name == "telecommand")
                })
            })
        })
    }

    /// The `per q` step of a packet field, in its base unit.
    fn packet_per(&self, d: DefId, i: usize) -> Option<f64> {
        let (_, item) = self.item(d)?;
        let ItemKind::Packet { fields, .. } = &item.kind else {
            return None;
        };
        let per = fields.get(i)?.per.as_ref()?;
        match &per.kind {
            ast::ExprKind::Quantity(n, unit) => Some(number(n) * unit.scale),
            ast::ExprKind::Number(n) => Some(number(n)),
            _ => None,
        }
    }

    /// A built-in enum, added on first use.
    fn std_adt(&mut self, name: &'static str) -> AdtId {
        if let Some(id) = self.std_adts.get(name) {
            return *id;
        }
        let (qualified, variants): (String, &[&str]) = match name {
            "AdcError" => ("boards.SimSat.AdcError".into(), &["Timeout"]),
            "UartError" => ("boards.SimSat.UartError".into(), &["Busy", "Disconnected"]),
            "RangeError" => ("RangeError".into(), &["OutOfRange"]),
            "DecodeError" => ("DecodeError".into(), &aether_types::ty::DECODE_ERROR),
            _ => ("EncodeError".into(), &["Range", "BufferTooSmall"]),
        };
        let kind = AdtKind::Enum {
            tag: IntTy::U8,
            variants: variants
                .iter()
                .enumerate()
                .map(|(i, v)| Variant {
                    name: v.to_string(),
                    discriminant: i as i128,
                    fields: Vec::new(),
                })
                .collect(),
            fault: false,
        };
        let id = self.push_adt(qualified, kind);
        self.std_adts.insert(name, id);
        self.copy.insert(id, true);
        id
    }

    /// A constant inside a type, such as an array length.
    fn constant(&self, c: &aether_types::Const) -> u64 {
        let v = match c {
            aether_types::Const::Value(v) => *v,
            aether_types::Const::Expr { file, span, .. } => self
                .types
                .consts
                .exprs
                .get(&(*file, span.lo, span.hi))
                .copied()
                .unwrap_or(0),
            // `N` in the instance being built.
            aether_types::Const::Param { index, .. } => match self.subst.get(*index as usize) {
                Some(aether_types::Ty::Value(aether_types::Const::Value(v))) => *v,
                _ => 0,
            },
            aether_types::Const::Var(_) => 0,
        };
        u64::try_from(v).unwrap_or(0)
    }

    /// A source type's representation (SPEC 4).
    fn ty(&mut self, t: &aether_types::Ty) -> Ty {
        use aether_types::Ty as T;
        match t {
            T::Int(i) | T::Range { base: i, .. } => Ty::Int(*i),
            T::Float(f) => Ty::Float(*f),
            T::Bool => Ty::Bool,
            T::Char => Ty::Char,
            T::Str => Ty::Str,
            T::Instant | T::Quantity(QuantityKind::Duration) => Ty::Int(IntTy::I64),
            // The runtime's handle to the scope (SPEC F.11).
            T::Scope => Ty::Int(IntTy::Size),
            T::Quantity(_) => Ty::Float(FloatTy::F32),
            T::Tuple(ts) => Ty::Tuple(ts.iter().map(|t| self.ty(t)).collect()),
            T::Array(x, n) => Ty::Array(Box::new(self.ty(x)), self.constant(n)),
            T::Slice(x) => Ty::Slice(Box::new(self.ty(x))),
            T::Dyn(d) => Ty::Dyn(self.qualified(*d)),
            // A closure is a function value (SPEC F.9).
            T::Ref { inner, .. } if matches!(**inner, T::Fn { .. }) => self.ty(inner),
            T::Ref { mutable, inner } => Ty::reference(*mutable, self.ty(inner)),
            T::Fn { params, ret } => Ty::Fn {
                params: params.iter().map(|t| self.ty(t)).collect(),
                ret: Box::new(self.ty(ret)),
            },
            T::Option(x) => Ty::Option(Box::new(self.ty(x))),
            T::Result(a, b) => Ty::Result(Box::new(self.ty(a)), Box::new(self.ty(b))),
            T::Full(x) | T::OutOfMemory(x) => self.ty(x),
            T::Vec(x, n) => Ty::Vec(Box::new(self.ty(x)), self.constant(n)),
            T::Ring(x, n) => Ty::Ring(Box::new(self.ty(x)), self.constant(n)),
            T::Owned(x) => Ty::Owned(Box::new(self.ty(x))),
            T::Box(x, h) => Ty::Box(Box::new(self.ty(x)), self.heap(h)),
            T::Slot(x, n) => Ty::Slot(Box::new(self.ty(x)), self.constant(n)),
            T::List(x, h) => Ty::List(Box::new(self.ty(x)), self.heap(h)),
            T::Text(h) => Ty::Text(self.heap(h)),
            T::Map(k, v, h) => Ty::Map(Box::new(self.ty(k)), Box::new(self.ty(v)), self.heap(h)),
            // The address of the runtime's record of the group, null until
            // its first `spawn` (runtime `spawn.rs`): plain data to AIR.
            T::TaskGroup(_) => Ty::Int(IntTy::U64),
            T::Adt(d, args) if !args.is_empty() => {
                // Inside a generic function, the arguments can name its
                // type parameters.
                let args = args.iter().map(|a| a.subst(&self.subst)).collect();
                match self.adt_instance(*d, args) {
                    Some(id) => Ty::Adt(id),
                    None => Ty::unit(),
                }
            }
            T::Adt(d, _) => match self.adts.get(d) {
                Some(id) => Ty::Adt(*id),
                None => Ty::unit(),
            },
            T::Builtin(d) => {
                let name = self.res.def(*d).name.as_str();
                match name {
                    "AdcError" => Ty::Adt(self.std_adt("AdcError")),
                    "UartError" => Ty::Adt(self.std_adt("UartError")),
                    _ => Ty::Peripheral(
                        PERIPHERALS
                            .iter()
                            .find(|p| **p == name)
                            .copied()
                            .unwrap_or("SimSat"),
                    ),
                }
            }
            T::Std(e) => Ty::Adt(self.std_adt(e.name())),
            T::Never => Ty::Never,
            // Channels, pools and endpoints aren't values; type variables
            // and errors don't survive a successful check.
            T::Channel { .. }
            | T::PerCore(_)
            | T::Replies(..)
            | T::Executor
            | T::Pool(..)
            | T::Heap { .. }
            | T::Endpoint { .. }
            | T::Drain(_)
            | T::Iter(_)
            | T::Var(..)
            | T::Value(_)
            | T::Error => Ty::unit(),
            // The argument of the instance being built.
            T::Param { index, .. } => match self.subst.get(*index as usize).cloned() {
                Some(t) => self.ty(&t),
                None => Ty::unit(),
            },
        }
    }

    fn is_copy(&self, t: &Ty) -> bool {
        match t {
            Ty::Int(_) | Ty::Float(_) | Ty::Bool | Ty::Char | Ty::Str | Ty::Never => true,
            // References copy in AIR: passing a `&var` binding reborrows it
            // (SPEC 9.2).
            Ty::Ref { .. } | Ty::Fn { .. } => true,
            Ty::Tuple(ts) => ts.iter().all(|t| self.is_copy(t)),
            Ty::Array(x, _) | Ty::Option(x) => self.is_copy(x),
            Ty::Result(a, b) => self.is_copy(a) && self.is_copy(b),
            Ty::Adt(id) => self.copy.get(id).copied().unwrap_or(false),
            Ty::Slice(_)
            | Ty::Dyn(_)
            | Ty::Vec(..)
            | Ty::Ring(..)
            | Ty::Owned(_)
            | Ty::Box(..)
            | Ty::Slot(..)
            | Ty::List(..)
            | Ty::Text(_)
            | Ty::Map(..)
            | Ty::Peripheral(_)
            | Ty::Frame(_) => false,
        }
    }

    /// Whether dropping a value can return a pool slot or free a heap
    /// buffer.
    fn needs_drop(&self, t: &Ty) -> bool {
        match t {
            Ty::Owned(_) | Ty::Box(..) | Ty::Slot(..) | Ty::List(..) | Ty::Text(_) | Ty::Map(..) => true,
            Ty::Tuple(ts) => ts.iter().any(|t| self.needs_drop(t)),
            Ty::Array(x, _) | Ty::Option(x) | Ty::Vec(x, _) | Ty::Ring(x, _) => self.needs_drop(x),
            Ty::Result(a, b) => self.needs_drop(a) || self.needs_drop(b),
            Ty::Adt(id) => match &self.module.adt(*id).kind {
                AdtKind::Struct(fields) => fields.iter().any(|f| self.needs_drop(&f.ty)),
                AdtKind::Enum { variants, .. } => variants
                    .iter()
                    .any(|v| v.fields.iter().any(|t| self.needs_drop(t))),
                AdtKind::Packet { .. } => false,
            },
            _ => false,
        }
    }

    fn fields(&self, t: &Ty, variant: Option<u32>) -> Vec<Ty> {
        self.module.fields(t, variant)
    }

    /// The index of a variant of an enum, `Option` or `Result` by name.
    fn variant_index(&self, t: &Ty, name: &str) -> Option<u32> {
        match t {
            Ty::Option(_) => match name {
                "None" => Some(0),
                "Some" => Some(1),
                _ => None,
            },
            Ty::Result(..) => match name {
                "Ok" => Some(0),
                "Err" => Some(1),
                _ => None,
            },
            Ty::Adt(id) => match &self.module.adt(*id).kind {
                AdtKind::Enum { variants, .. } => {
                    variants.iter().position(|v| v.name == name).map(|i| i as u32)
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// The index of a struct or packet field by name.
    fn field_index(&self, t: &Ty, name: &str) -> Option<u32> {
        match t {
            Ty::Adt(id) => match &self.module.adt(*id).kind {
                AdtKind::Struct(fields) => fields.iter().position(|f| f.name == name).map(|i| i as u32),
                AdtKind::Packet { fields, .. } => {
                    fields.iter().position(|f| f.name == name).map(|i| i as u32)
                }
                AdtKind::Enum { .. } => None,
            },
            Ty::Tuple(_) => name.parse().ok(),
            _ => None,
        }
    }

    /// Lowers one function or method.
    fn function(&mut self, d: DefId, file: FileId, decl: &ast::FnDecl, name: String) -> Function {
        let Some(ItemSig::Fn(sig)) = self.types.items.get(&d) else {
            unreachable!("a checked function has a signature")
        };
        let ret = self.ty(&sig.ret);
        let res = self.res;
        let mut fb = Fb::new(self, file, name, FnKind::Fn, ret);
        fb.declared_at(decl.name.span);
        fb.is_async = sig.is_async;
        if let (Some(p), DefKind::Method { .. } | DefKind::TraitMethod { .. }) =
            (sig.self_param, res.def(d).kind)
        {
            // `Pair<A, B>` in `extend Pair<A, B>`, which `Cx::ty` replaces
            // with the instance's arguments; `Self` in a trait's default
            // body.
            let args: Vec<_> = (0..sig.outer)
                .map(|i| aether_types::Ty::Param {
                    index: i as u32,
                    name: sig.generics[i].clone(),
                })
                .collect();
            let t = match res.def(d).kind {
                DefKind::Method { owner } => aether_types::Ty::Adt(owner, args),
                _ => args[0].clone(),
            };
            let t = match p {
                ast::SelfParam::Value => t,
                ast::SelfParam::Ref | ast::SelfParam::RefVar => aether_types::Ty::Ref {
                    mutable: p == ast::SelfParam::RefVar,
                    inner: Box::new(t),
                },
            };
            let l = fb.param("self", &t);
            fb.self_local = Some(l);
        }
        for (p, (_, t)) in decl.params.iter().zip(&sig.params) {
            let l = fb.param(&p.name.name, t);
            if let Some(Res::Local(id)) = res.get(file, p.name.span) {
                fb.vars.insert(id, l);
            }
        }
        fb.track_params();
        if decl.extern_js || decl.extern_rt {
            let mut f = fb.finish();
            f.kind = if decl.extern_js {
                FnKind::ExternJs
            } else {
                FnKind::ExternRt
            };
            f.blocks.clear();
            return f;
        }
        fb.body(&decl.body);
        fb.finish()
    }
}

/// `@js(module = "./chart.js")` on an item of `file`: the module's path,
/// relative to where the compiler runs.
fn js_module(file: &str, attrs: &[ast::Attribute]) -> Option<String> {
    let a = attrs.iter().find(|a| a.name.name == "js")?;
    let ast::ExprKind::Str(m) = &a.args.first()?.value.kind else {
        return None;
    };
    let dir = std::path::Path::new(file)
        .parent()
        .unwrap_or(std::path::Path::new(""));
    let joined = dir.join(m.trim_start_matches("./"));
    Some(joined.to_string_lossy().replace('\\', "/"))
}

fn number(n: &aether_syntax::token::Number) -> f64 {
    match n {
        aether_syntax::token::Number::Int(i) => *i as f64,
        aether_syntax::token::Number::Float(f) => *f,
    }
}

// ---- the function builder ----------------------------------------------------

struct BlockData {
    stmts: Vec<Stmt>,
    locs: Vec<Loc>,
    term: Option<Terminator>,
    term_loc: Loc,
    cleanup: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ScopeKind {
    /// A block, an arm or a loop body: bindings live here.
    Block,
    /// One statement: its temporaries live here.
    Stmt,
}

struct Scope {
    kind: ScopeKind,
    /// The locals here that need dropping, in declaration order.
    drops: Vec<Local>,
}

struct Loop {
    /// Where `continue` goes.
    next: BlockId,
    /// Where `break` goes.
    exit: BlockId,
    /// The scopes outside the loop.
    depth: usize,
    /// Where `break value` writes.
    value: Option<Place>,
}

/// A task body's view of its `owns` and `state` (`_1` and `_2`).
pub(crate) struct TaskEnv {
    owns: HashMap<LocalId, u32>,
    state: HashMap<LocalId, u32>,
}

pub(crate) struct Fb<'c, 'a> {
    cx: &'c mut Cx<'a>,
    file: FileId,
    name: String,
    kind: FnKind,
    locals: Vec<LocalDecl>,
    params: u32,
    blocks: Vec<BlockData>,
    cur: BlockId,
    /// Source bindings and parameters.
    vars: HashMap<LocalId, Local>,
    self_local: Option<Local>,
    flags: HashMap<Local, Local>,
    /// Drop flags for parts of a local, made when a field moves out of it
    /// while the rest stays usable (see [`Fb::moved_field`]): each part's
    /// path and flag, in the order made.
    parts: HashMap<Local, Vec<(Vec<Proj>, Local)>>,
    scopes: Vec<Scope>,
    loops: Vec<Loop>,
    task: Option<TaskEnv>,
    /// Moves out of a match's scrutinee that wait for its guard.
    pending: Vec<(Local, Vec<Proj>)>,
    unit: Option<Local>,
    /// An async function or task body: lowered as a state machine.
    is_async: bool,
    /// Lowering the argument of `group.spawn`: the group's `&var` and its
    /// capacity, for the call (see `call`).
    spawning: Option<[Operand; 2]>,
    /// Cleanup blocks, by the locals they drop and how many parts each
    /// had then.
    cleanups: HashMap<Vec<(Local, usize)>, BlockId>,
    /// In a `par` body: its environment (see `par.rs`).
    par: Option<par::ParEnv>,
    /// Counters whose `+= 1` needs no overflow check, in the `for` loops
    /// being lowered (see `counter.rs`).
    counters: Vec<aether_resolve::LocalId>,
    /// How many `par` bodies this function has, for their names.
    pars: u32,
    /// How many closures, likewise.
    closures: u32,
    /// Inside the closure of a `thread.scope` (SPEC F.11): that closure's
    /// span. A spawned closure copies what's declared in it.
    thread_scope: Option<aether_syntax::Span>,
    /// Where the code being lowered comes from (see [`Fb::at`]), and where
    /// the function is declared.
    loc: Loc,
    decl: Loc,
    /// The source blocks lowered so far (see [`Fb::enter_block`]).
    lexical: Vec<crate::Scope>,
}

impl<'c, 'a> Fb<'c, 'a> {
    fn new(cx: &'c mut Cx<'a>, file: FileId, name: String, kind: FnKind, ret: Ty) -> Self {
        let mut fb = Fb {
            cx,
            file,
            name,
            kind,
            locals: Vec::new(),
            params: 0,
            blocks: Vec::new(),
            cur: BlockId(0),
            vars: HashMap::new(),
            self_local: None,
            flags: HashMap::new(),
            parts: HashMap::new(),
            scopes: vec![Scope {
                kind: ScopeKind::Block,
                drops: Vec::new(),
            }],
            loops: Vec::new(),
            task: None,
            pending: Vec::new(),
            unit: None,
            is_async: false,
            spawning: None,
            cleanups: HashMap::new(),
            par: None,
            counters: Vec::new(),
            pars: 0,
            closures: 0,
            thread_scope: None,
            loc: Loc::default(),
            decl: Loc::default(),
            lexical: Vec::new(),
        };
        fb.locals.push(LocalDecl {
            ty: ret,
            kind: LocalKind::Return,
            loc: Loc::default(),
        });
        fb.cur = fb.new_block();
        fb
    }

    // ---- locals ----------------------------------------------------------

    /// Where `span` is, in this function's file.
    fn loc_of(&self, span: aether_syntax::Span) -> Loc {
        let (line, col) = self.cx.program.file(self.file).source.line_col(span.lo);
        Loc {
            file: self.file.0,
            line,
            col,
            scope: self.loc.scope,
        }
    }

    /// Starts a source block at `span`: code and bindings from now on are
    /// in it. Returns the scope to go back to with [`Fb::leave_block`].
    fn enter_block(&mut self, span: aether_syntax::Span) -> u32 {
        let outer = self.loc.scope;
        let loc = self.loc_of(span);
        self.lexical.push(crate::Scope { parent: outer, loc });
        self.loc.scope = self.lexical.len() as u32;
        outer
    }

    fn leave_block(&mut self, outer: u32) {
        self.loc.scope = outer;
    }

    /// Code lowered from now on comes from `span`. Returns where it came
    /// from before, to go back to with `self.loc = ...`.
    fn at(&mut self, span: aether_syntax::Span) -> Loc {
        let loc = self.loc_of(span);
        std::mem::replace(&mut self.loc, loc)
    }

    /// The function is declared at `span`: its code starts there too.
    fn declared_at(&mut self, span: aether_syntax::Span) {
        self.decl = self.loc_of(span);
        self.loc = self.decl;
    }

    fn new_local(&mut self, ty: Ty, kind: LocalKind) -> Local {
        let loc = self.loc;
        self.locals.push(LocalDecl { ty, kind, loc });
        Local(self.locals.len() as u32 - 1)
    }

    fn local_ty(&self, l: Local) -> &Ty {
        &self.locals[l.0 as usize].ty
    }

    /// A parameter, which is initialised on entry.
    fn param(&mut self, name: &str, t: &aether_types::Ty) -> Local {
        let ty = self.cx.ty(t);
        let source = t.display(self.cx.res);
        let l = self.new_local(
            ty,
            LocalKind::Named {
                name: name.into(),
                source,
                mutable: false,
            },
        );
        self.params += 1;
        l
    }

    /// Drop flags for the parameters, once all are declared: parameters
    /// are `_1 … _n`, so their flags come after.
    fn track_params(&mut self) {
        for i in 1..=self.params {
            let l = Local(i);
            if self.track(l) {
                self.set_flag(l, true);
            }
        }
    }

    /// A source binding, in the innermost block scope.
    fn binding(&mut self, id: LocalId) -> Local {
        let local = self.cx.res.local(id);
        let t = self
            .cx
            .types
            .locals
            .get(&id)
            .cloned()
            .unwrap_or(aether_types::Ty::Error);
        let ty = self.cx.ty(&t);
        let mutable = matches!(local.kind, aether_resolve::LocalKind::Binding { mutable: true });
        let l = self.new_local(
            ty,
            LocalKind::Named {
                name: local.name.clone(),
                source: t.display(self.cx.res),
                mutable,
            },
        );
        self.vars.insert(id, l);
        if self.track(l) {
            self.set_flag(l, false);
        }
        l
    }

    /// A place for values nobody reads, such as a loop body's `()`: one
    /// `()` local per function.
    fn unit(&mut self) -> Place {
        let l = match self.unit {
            Some(l) => l,
            None => {
                let l = self.new_local(Ty::unit(), LocalKind::Temp);
                self.unit = Some(l);
                l
            }
        };
        Place::local(l)
    }

    /// A temporary in the innermost scope.
    fn temp(&mut self, ty: Ty) -> Local {
        let l = self.new_local(ty, LocalKind::Temp);
        if self.track(l) {
            self.set_flag(l, false);
        }
        l
    }

    /// Gives `l` a drop flag if its type needs dropping, and registers it
    /// with the innermost scope of the right kind.
    fn track(&mut self, l: Local) -> bool {
        if !self.cx.needs_drop(self.local_ty(l)) {
            return false;
        }
        let flag = self.new_local(Ty::Bool, LocalKind::DropFlag(l));
        self.flags.insert(l, flag);
        let temp = matches!(self.locals[l.0 as usize].kind, LocalKind::Temp);
        let scope = self
            .scopes
            .iter_mut()
            .rev()
            .find(|s| temp || s.kind == ScopeKind::Block)
            .expect("the function's scope");
        scope.drops.push(l);
        true
    }

    fn set_flag(&mut self, l: Local, value: bool) {
        if let Some(&flag) = self.flags.get(&l) {
            self.push(Stmt::Assign(
                Place::local(flag),
                Rvalue::Use(Operand::Const(Const::Bool(value))),
            ));
        }
    }

    // ---- blocks ----------------------------------------------------------

    fn new_block(&mut self) -> BlockId {
        self.blocks.push(BlockData {
            stmts: Vec::new(),
            locs: Vec::new(),
            term: None,
            term_loc: Loc::default(),
            cleanup: false,
        });
        BlockId(self.blocks.len() as u32 - 1)
    }

    fn push(&mut self, s: Stmt) {
        let b = &mut self.blocks[self.cur.0 as usize];
        b.stmts.push(s);
        b.locs.push(self.loc);
    }

    /// Ends the current block. Code after a terminator goes into a new
    /// block, which is removed at the end if nothing reaches it.
    fn terminate(&mut self, t: Terminator) {
        let b = &mut self.blocks[self.cur.0 as usize];
        b.term = Some(t);
        b.term_loc = self.loc;
        self.cur = self.new_block();
    }

    fn goto(&mut self, b: BlockId) {
        self.terminate(Terminator::Goto(b));
    }

    fn switch_to(&mut self, b: BlockId) {
        self.cur = b;
    }

    /// Assigns to a place; a whole local that needs dropping is marked as
    /// initialised.
    fn assign(&mut self, place: Place, rv: Rvalue) {
        let want = self.place_ty(&place);
        let rv = self.unsize(rv, &want);
        let whole = place.proj.is_empty().then_some(place.local);
        if let (Some(l), Rvalue::Use(Operand::Const(Const::Unit))) = (whole, &rv)
            && self.local_ty(l).is_unit()
        {
            return;
        }
        self.push(Stmt::Assign(place, rv));
        if let Some(l) = whole {
            self.set_flag(l, true);
            if self.parts.contains_key(&l) {
                self.clear_parts(l, &[]);
            }
        }
    }

    /// `&[T; N]` where `&[T]` is wanted becomes `&(*r)[0..N]` (SPEC 5.5),
    /// and `&T` where `&dyn Trait` is wanted takes `T`'s vtable (F.12).
    fn unsize(&mut self, rv: Rvalue, want: &Ty) -> Rvalue {
        // `Box<T, in h>` where `Box<dyn Trait, in h>` is wanted (F.13).
        if let Ty::Box(inner, _) = want
            && let Ty::Dyn(trait_) = &**inner
        {
            let Rvalue::Use(o @ (Operand::Copy(_) | Operand::Move(_))) = &rv else {
                return rv;
            };
            let (Operand::Copy(p) | Operand::Move(p)) = o else {
                unreachable!()
            };
            let Ty::Box(t, _) = self.place_ty(p) else {
                return rv;
            };
            if matches!(*t, Ty::Dyn(_)) {
                return rv;
            }
            return match self.cx.vtable(&t, trait_) {
                Some(vtable) => Rvalue::DynBox {
                    value: Operand::Move(p.clone()),
                    vtable,
                },
                None => rv,
            };
        }
        let Ty::Ref { inner, .. } = want else { return rv };
        if let Ty::Dyn(trait_) = &**inner {
            let (mutable, place) = match &rv {
                Rvalue::Ref { mutable, place } => (*mutable, place.clone()),
                Rvalue::Use(Operand::Copy(p) | Operand::Move(p)) => match self.place_ty(p) {
                    Ty::Ref { mutable, .. } => (mutable, p.deref()),
                    _ => return rv,
                },
                _ => return rv,
            };
            let t = self.place_ty(&place);
            if matches!(t, Ty::Dyn(_)) {
                return rv;
            }
            return match self.cx.vtable(&t, trait_) {
                Some(vtable) => Rvalue::DynRef {
                    mutable,
                    place,
                    vtable,
                },
                None => rv,
            };
        }
        if !matches!(**inner, Ty::Slice(_)) {
            return rv;
        }
        let whole = |mutable, place: Place, n| Rvalue::Subslice {
            mutable,
            place,
            lo: Operand::Const(Const::Int(0, IntTy::Size)),
            hi: Operand::Const(Const::Int(i128::from(n), IntTy::Size)),
        };
        match rv {
            Rvalue::Ref { mutable, place } => match self.place_ty(&place) {
                Ty::Array(_, n) => whole(mutable, place, n),
                _ => Rvalue::Ref { mutable, place },
            },
            Rvalue::Use(Operand::Copy(p) | Operand::Move(p)) => match self.place_ty(&p) {
                Ty::Ref { mutable, inner } if matches!(*inner, Ty::Array(..)) => {
                    let Ty::Array(_, n) = *inner else { unreachable!() };
                    whole(mutable, p.deref(), n)
                }
                _ => Rvalue::Use(Operand::Copy(p)),
            },
            other => other,
        }
    }

    /// An argument in the parameter's type: a temporary when it needs
    /// coercing.
    fn coerce(&mut self, arg: Operand, want: &Ty) -> Operand {
        let needs = match &arg {
            Operand::Copy(p) | Operand::Move(p) => {
                let have = self.place_ty(p);
                (matches!(want, Ty::Ref { inner, .. } if matches!(**inner, Ty::Slice(_)))
                    && matches!(&have, Ty::Ref { inner, .. } if matches!(**inner, Ty::Array(..))))
                    || (matches!(want, Ty::Ref { inner, .. } if matches!(**inner, Ty::Dyn(_)))
                        && matches!(&have, Ty::Ref { inner, .. } if !matches!(**inner, Ty::Dyn(_))))
                    || (matches!(want, Ty::Box(inner, _) if matches!(**inner, Ty::Dyn(_)))
                        && matches!(&have, Ty::Box(inner, _) if !matches!(**inner, Ty::Dyn(_))))
            }
            Operand::Const(_) => false,
        };
        if !needs {
            return arg;
        }
        let t = self.temp(want.clone());
        self.assign(Place::local(t), Rvalue::Use(arg));
        // A box moves into the call.
        self.use_place(Place::local(t))
    }

    // ---- scopes and drops --------------------------------------------------

    fn push_scope(&mut self, kind: ScopeKind) {
        self.scopes.push(Scope {
            kind,
            drops: Vec::new(),
        });
    }

    /// Leaves the innermost scope on the normal path, dropping its values.
    fn pop_scope(&mut self) {
        let scope = self.scopes.pop().expect("a scope to pop");
        for &l in scope.drops.iter().rev() {
            self.drop_local(l);
        }
    }

    fn drop_local(&mut self, l: Local) {
        for s in self.drops_of(l) {
            self.push(s);
        }
    }

    /// The drops that end `l`: the whole local if its flag is set, then
    /// each of its parts if theirs is. At most one of them holds any value
    /// at run time.
    fn drops_of(&self, l: Local) -> Vec<Stmt> {
        let mut out = vec![Stmt::Drop {
            place: Place::local(l),
            flag: self.flags.get(&l).copied(),
        }];
        // In field order, as the whole value's fields would be.
        let key = |p: &Vec<Proj>| -> Vec<u32> {
            p.iter()
                .map(|x| match x {
                    Proj::Field(i) => *i,
                    _ => u32::MAX,
                })
                .collect()
        };
        let mut parts: Vec<&(Vec<Proj>, Local)> = self.parts.get(&l).into_iter().flatten().collect();
        parts.sort_by_key(|(p, _)| key(p));
        for (path, flag) in parts {
            out.push(Stmt::Drop {
                place: Place {
                    local: l,
                    proj: path.clone(),
                },
                flag: Some(*flag),
            });
        }
        out
    }

    /// Drops everything in the scopes from `depth` inwards, for a jump out
    /// of them (`break`, `continue`, `return`).
    fn exit_to(&mut self, depth: usize) {
        let ls: Vec<Local> = self.scopes[depth..]
            .iter()
            .rev()
            .flat_map(|s| s.drops.iter().rev().copied())
            .collect();
        for l in ls {
            self.drop_local(l);
        }
    }

    /// Where a raise goes from here: a cleanup block dropping every live
    /// value, or straight out.
    fn unwind(&mut self) -> Unwind {
        let ls: Vec<(Local, usize)> = self
            .scopes
            .iter()
            .rev()
            .flat_map(|s| s.drops.iter().rev().copied())
            .map(|l| (l, self.parts.get(&l).map_or(0, Vec::len)))
            .collect();
        if ls.is_empty() {
            return Unwind::Continue;
        }
        if let Some(b) = self.cleanups.get(&ls) {
            return Unwind::Cleanup(*b);
        }
        let b = self.new_block();
        let stmts = ls.iter().flat_map(|&(l, _)| self.drops_of(l)).collect();
        let data = &mut self.blocks[b.0 as usize];
        data.stmts = stmts;
        data.term = Some(Terminator::Resume);
        data.cleanup = true;
        self.cleanups.insert(ls, b);
        Unwind::Cleanup(b)
    }

    /// Records that `paths` (projections of `l`) moved out of it. A whole
    /// move clears its drop flag; a partial one drops the parts that
    /// didn't move, then clears it.
    fn moved(&mut self, l: Local, paths: &[Vec<Proj>]) {
        let Some(&flag) = self.flags.get(&l) else { return };
        if !paths.iter().any(|p| p.is_empty()) {
            let ty = self.local_ty(l).clone();
            self.drop_rest(Place::local(l), &ty, None, paths, flag);
            let parts = self.parts.get(&l).cloned().unwrap_or_default();
            for (path, f) in parts {
                let place = Place { local: l, proj: path };
                let t = self.place_ty(&place);
                self.drop_rest(place, &t, None, paths, f);
            }
        }
        self.set_flag(l, false);
        self.clear_parts(l, &[]);
    }

    /// Clears the flags of `l`'s parts at or under `path`.
    fn clear_parts(&mut self, l: Local, path: &[Proj]) {
        let flags: Vec<Local> = self
            .parts
            .get(&l)
            .into_iter()
            .flatten()
            .filter(|(p, _)| p.starts_with(path))
            .map(|(_, f)| *f)
            .collect();
        for f in flags {
            self.set_bool(f, Operand::Const(Const::Bool(false)));
        }
    }

    fn set_bool(&mut self, flag: Local, v: Operand) {
        self.push(Stmt::Assign(Place::local(flag), Rvalue::Use(v)));
    }

    /// Whether `path` goes only through fields of structs and tuples, so
    /// the rest of the value stays usable once it moves out.
    fn field_path(&self, l: Local, path: &[Proj]) -> bool {
        !path.is_empty()
            && path.iter().enumerate().all(|(i, p)| {
                matches!(p, Proj::Field(_))
                    && matches!(
                        self.place_ty(&Place {
                            local: l,
                            proj: path[..i].to_vec()
                        }),
                        Ty::Tuple(_) | Ty::Adt(_)
                    )
                    && !self.is_enum(&self.place_ty(&Place {
                        local: l,
                        proj: path[..i].to_vec(),
                    }))
            })
    }

    fn is_enum(&self, t: &Ty) -> bool {
        matches!(t, Ty::Adt(id) if matches!(self.cx.module.adt(*id).kind, AdtKind::Enum { .. }))
    }

    /// The flag that covers `path` of `l`: the deepest part above it, or
    /// the local's own flag.
    fn cover(&self, l: Local, path: &[Proj]) -> (Vec<Proj>, Local) {
        self.parts
            .get(&l)
            .into_iter()
            .flatten()
            .filter(|(p, _)| p.len() < path.len() && path.starts_with(p))
            .max_by_key(|(p, _)| p.len())
            .cloned()
            .unwrap_or_else(|| (Vec::new(), self.flags[&l]))
    }

    fn new_part(&mut self, l: Local, path: Vec<Proj>) -> Local {
        let f = self.new_local(Ty::Bool, LocalKind::DropFlag(l));
        self.parts.entry(l).or_default().push((path, f));
        f
    }

    /// A field moves out of `l`, which stays usable apart from it. The
    /// part covering the field is split along its path: each sibling's
    /// flag takes on the cover's value, the field gets a clear one (for
    /// when it's assigned again), and the cover's flag is cleared. At run
    /// time at most one of a cover and its parts is set, so this is exact.
    fn moved_field(&mut self, l: Local, path: &[Proj]) {
        let exists = self.parts.get(&l).into_iter().flatten().any(|(p, _)| p == path);
        if !exists {
            let (cover, flag) = self.cover(l, path);
            for depth in cover.len()..path.len() {
                let above = Place {
                    local: l,
                    proj: path[..depth].to_vec(),
                };
                let ty = self.place_ty(&above);
                for (i, t) in self.cx.fields(&ty, None).iter().enumerate() {
                    let mut child = path[..depth].to_vec();
                    child.push(Proj::Field(i as u32));
                    if child == path[..=depth] || !self.cx.needs_drop(t) {
                        continue;
                    }
                    // Or, not copy: in a loop the split runs again, with
                    // the cover already clear and the sibling holding.
                    let f = self.new_part(l, child);
                    self.push(Stmt::Assign(
                        Place::local(f),
                        Rvalue::Binary(
                            BinOp::BitOr,
                            Operand::Copy(Place::local(f)),
                            Operand::Copy(Place::local(flag)),
                        ),
                    ));
                }
            }
            self.new_part(l, path.to_vec());
            self.set_bool(flag, Operand::Const(Const::Bool(false)));
        }
        self.clear_parts(l, path);
    }

    /// Assigning to a field of `l`: drops the old value, assigns, and
    /// marks the field as holding a value if a flag of its own tracks it.
    fn assign_field(&mut self, place: Place, v: Operand) {
        let l = place.local;
        let path = place.proj.clone();
        let tracked = place.proj.iter().all(|p| matches!(p, Proj::Field(_)))
            && self.parts.get(&l).is_some_and(|ps| !ps.is_empty());
        if !tracked {
            let flag = self.flags.get(&l).copied();
            self.push(Stmt::Drop {
                place: place.clone(),
                flag,
            });
            self.assign(place, Rvalue::Use(v));
            return;
        }
        // The old value: the parts at or under the field, and the field's
        // share of the part covering it.
        let under: Vec<(Vec<Proj>, Local)> = self.parts[&l]
            .iter()
            .filter(|(p, _)| p.starts_with(&path))
            .cloned()
            .collect();
        for (p, f) in &under {
            self.push(Stmt::Drop {
                place: Place {
                    local: l,
                    proj: p.clone(),
                },
                flag: Some(*f),
            });
        }
        let (_, cover) = self.cover(l, &path);
        self.push(Stmt::Drop {
            place: place.clone(),
            flag: Some(cover),
        });
        self.assign(place, Rvalue::Use(v));
        match under.iter().find(|(p, _)| *p == path) {
            // A flag of its own.
            Some(&(_, f)) => {
                for (p, g) in &under {
                    if p.len() > path.len() {
                        self.set_bool(*g, Operand::Const(Const::Bool(false)));
                    }
                }
                self.set_bool(f, Operand::Const(Const::Bool(true)));
            }
            // Split below the field: it gets a flag, set unless the cover
            // still holds the whole.
            None if !under.is_empty() => {
                self.clear_parts(l, &path);
                let f = self.new_part(l, path);
                self.push(Stmt::Assign(
                    Place::local(f),
                    Rvalue::Unary(UnOp::Not, Operand::Copy(Place::local(cover))),
                ));
            }
            // The cover holds it.
            None => {}
        }
    }

    fn drop_rest(&mut self, place: Place, ty: &Ty, variant: Option<u32>, paths: &[Vec<Proj>], flag: Local) {
        let depth = place.proj.len();
        let here: Vec<&Vec<Proj>> = paths.iter().filter(|p| p.starts_with(&place.proj)).collect();
        if here.iter().any(|p| p.len() == depth) {
            return;
        }
        if here.is_empty() {
            if self.cx.needs_drop(ty) {
                self.push(Stmt::Drop {
                    place,
                    flag: Some(flag),
                });
            }
            return;
        }
        match &here[0][depth] {
            Proj::Variant(v) => {
                let v = *v;
                self.drop_rest(place.project(Proj::Variant(v)), ty, Some(v), paths, flag);
            }
            Proj::Field(_) => {
                for (i, t) in self.cx.fields(ty, variant).iter().enumerate() {
                    self.drop_rest(place.field(i as u32), t, None, paths, flag);
                }
            }
            // Moving out through a reference or an index isn't allowed.
            Proj::Deref | Proj::Index(_) => {}
        }
    }

    /// The type of a place.
    fn place_ty(&self, place: &Place) -> Ty {
        self.cx.module.place_ty(&self.locals, place)
    }

    /// Uses a place as a value: a copy, or a move that the drop flags see.
    fn use_place(&mut self, place: Place) -> Operand {
        let ty = self.place_ty(&place);
        if self.cx.is_copy(&ty) {
            return Operand::Copy(place);
        }
        if !place.proj.contains(&Proj::Deref) {
            let path = place.proj.clone();
            if self.flags.contains_key(&place.local) && self.field_path(place.local, &path) {
                self.moved_field(place.local, &path);
            } else {
                self.moved(place.local, &[path]);
            }
        }
        Operand::Move(place)
    }

    // ---- finishing -----------------------------------------------------------

    /// Removes the blocks nothing reaches, numbers the rest in order, and
    /// builds the function.
    fn finish(mut self) -> Function {
        // Falling off the end returns.
        let cur = self.cur.0 as usize;
        if self.blocks[cur].term.is_none() {
            self.exit_to(0);
            self.blocks[cur].term = Some(Terminator::Return);
        }
        // Every drop flag starts clear, so a drop on any path is safe.
        let mut flags: Vec<Local> = self.flags.values().copied().collect();
        flags.extend(self.parts.values().flatten().map(|(_, f)| *f));
        flags.sort();
        let init: Vec<Stmt> = flags
            .into_iter()
            .map(|f| Stmt::Assign(Place::local(f), Rvalue::Use(Operand::Const(Const::Bool(false)))))
            .collect();
        let n = init.len();
        self.blocks[0].stmts.splice(0..0, init);
        let first = self.blocks[0].locs.first().copied().unwrap_or(self.decl);
        self.blocks[0].locs.splice(0..0, std::iter::repeat_n(first, n));
        self.thread_jumps();
        let mut order = Vec::new();
        let mut seen = vec![false; self.blocks.len()];
        let mut stack = vec![0usize];
        while let Some(b) = stack.pop() {
            if std::mem::replace(&mut seen[b], true) {
                continue;
            }
            order.push(b);
            if let Some(t) = &self.blocks[b].term {
                let mut next = successors(t);
                next.reverse();
                stack.extend(next.into_iter().map(|b| b.0 as usize));
            }
        }
        // Cleanup blocks go last, the rest in the order they were made.
        order.sort_by_key(|&b| (self.blocks[b].cleanup, b));
        let mut renumber = vec![BlockId(u32::MAX); self.blocks.len()];
        for (i, &b) in order.iter().enumerate() {
            renumber[b] = BlockId(i as u32);
        }
        let blocks = order
            .iter()
            .map(|&b| {
                let data = &mut self.blocks[b];
                let mut term = data.term.take().unwrap_or(Terminator::Unreachable);
                for target in successors_mut(&mut term) {
                    *target = renumber[target.0 as usize];
                }
                Block {
                    stmts: std::mem::take(&mut data.stmts),
                    locs: std::mem::take(&mut data.locs),
                    term,
                    term_loc: data.term_loc,
                    cleanup: data.cleanup,
                }
            })
            .collect();
        let mut f = Function {
            name: self.name,
            kind: self.kind,
            params: self.params,
            locals: self.locals,
            blocks,
            frame: None,
            loc: self.decl,
            scopes: self.lexical,
        };
        if self.is_async {
            f.frame = Some(crate::coroutine::frame(&f));
        }
        f
    }
}

impl Fb<'_, '_> {
    /// Sends jumps to an empty block that only goes on to another straight
    /// to where it goes.
    fn thread_jumps(&mut self) {
        let forward: Vec<Option<BlockId>> = self
            .blocks
            .iter()
            .map(|b| match (&b.term, b.stmts.is_empty(), b.cleanup) {
                (Some(Terminator::Goto(t)), true, false) => Some(*t),
                _ => None,
            })
            .collect();
        let target = |mut b: BlockId| {
            // A cycle of empty blocks is a real (empty) loop; stop there.
            for _ in 0..forward.len() {
                match forward[b.0 as usize] {
                    Some(next) if next != b => b = next,
                    _ => break,
                }
            }
            b
        };
        for (i, data) in self.blocks.iter_mut().enumerate() {
            let Some(term) = data.term.as_mut() else { continue };
            for t in successors_mut(term) {
                let to = target(*t);
                // Don't skip past the block itself in a loop.
                if to.0 as usize != i {
                    *t = to;
                }
            }
        }
    }
}

/// The blocks a terminator can go to.
pub fn successors(t: &Terminator) -> Vec<BlockId> {
    let mut t = t.clone();
    successors_mut(&mut t).into_iter().map(|b| *b).collect()
}

fn successors_mut(t: &mut Terminator) -> Vec<&mut BlockId> {
    fn unwind(u: &mut Unwind) -> Option<&mut BlockId> {
        match u {
            Unwind::Cleanup(b) => Some(b),
            Unwind::Continue => None,
        }
    }
    match t {
        Terminator::Goto(b) => vec![b],
        Terminator::If { then, else_, .. } => vec![then, else_],
        Terminator::Switch { cases, default, .. } => {
            let mut v: Vec<&mut BlockId> = cases.iter_mut().map(|(_, b)| b).collect();
            v.extend(default.as_mut());
            v
        }
        Terminator::Call { next, unwind: u, .. } => next.as_mut().into_iter().chain(unwind(u)).collect(),
        Terminator::Assert { next, unwind: u, .. } => std::iter::once(next).chain(unwind(u)).collect(),
        Terminator::Raise { unwind: u, .. } => unwind(u).into_iter().collect(),
        Terminator::Suspend { resume } => vec![resume],
        Terminator::Resume | Terminator::Return | Terminator::Unreachable => Vec::new(),
    }
}
