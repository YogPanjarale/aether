//! Debug information (DWARF) for debug builds, so a debugger shows Aether
//! source: a compile unit, a file for each source file, a subprogram for
//! each function that comes from source, and a location on each
//! instruction made from an AIR statement or terminator ([`aether_air::Loc`]).
//!
//! The language is given as C, which every debugger understands: names
//! are shown as they are (`main.Obc.sample.body`), with no demangling.

use std::cell::RefCell;
use std::collections::HashMap;

use inkwell::AddressSpace;
use inkwell::context::Context;
use inkwell::debug_info::{
    AsDIScope, DICompileUnit, DIFile, DIFlags, DIFlagsConstants, DIScope, DISubprogram, DIType,
    DWARFEmissionKind, DWARFSourceLanguage, DebugInfoBuilder,
};
use inkwell::module::{FlagBehavior, Module as LlModule};
use inkwell::types::{AnyType, BasicTypeEnum, StructType};
use inkwell::values::FunctionValue;

use aether_air::{AdtKind, FloatTy, Loc, Module, Ty};

use crate::Codegen;

pub(crate) struct Dwarf<'ctx> {
    pub builder: DebugInfoBuilder<'ctx>,
    files: Vec<DIFile<'ctx>>,
    cu: DICompileUnit<'ctx>,
    /// Each type's description, made on first use.
    types: RefCell<HashMap<Ty, DIType<'ctx>>>,
}

// `DW_ATE_*`: how a basic type's bits are read.
const DW_ATE_BOOLEAN: u32 = 0x02;
const DW_ATE_FLOAT: u32 = 0x04;
const DW_ATE_SIGNED: u32 = 0x05;
const DW_ATE_UNSIGNED: u32 = 0x08;
const DW_ATE_UTF: u32 = 0x10;

impl<'ctx> Dwarf<'ctx> {
    /// Starts the debug information for `air` in `module`.
    pub fn new(context: &'ctx Context, module: &LlModule<'ctx>, air: &Module) -> Dwarf<'ctx> {
        let dir = std::env::current_dir()
            .map(|d| d.display().to_string())
            .unwrap_or_default();
        let main = air.files.first().map(String::as_str).unwrap_or("main.ae");
        let (builder, cu) = module.create_debug_info_builder(
            true,
            DWARFSourceLanguage::C,
            main,
            &dir,
            concat!("aether ", env!("CARGO_PKG_VERSION")),
            false,
            "",
            0,
            "",
            DWARFEmissionKind::Full,
            0,
            false,
            false,
            "",
            "",
        );
        let i32t = context.i32_type();
        module.add_basic_value_flag(
            "Debug Info Version",
            FlagBehavior::Warning,
            i32t.const_int(inkwell::debug_info::debug_metadata_version() as u64, false),
        );
        module.add_basic_value_flag("Dwarf Version", FlagBehavior::Warning, i32t.const_int(5, false));
        let files = air.files.iter().map(|f| builder.create_file(f, &dir)).collect();
        Dwarf {
            builder,
            files,
            cu,
            types: RefCell::new(HashMap::new()),
        }
    }

    pub fn file(&self, loc: Loc) -> DIFile<'ctx> {
        self.files
            .get(loc.file as usize)
            .copied()
            .unwrap_or_else(|| self.cu.get_file())
    }

    /// Describes function `fv`, named `name`, declared at `loc`. Code the
    /// compiler makes up (line 0) gets none.
    pub fn function(&self, fv: FunctionValue<'ctx>, name: &str, loc: Loc) -> Option<DISubprogram<'ctx>> {
        if loc.line == 0 {
            return None;
        }
        let file = self.file(loc);
        let ty = self
            .builder
            .create_subroutine_type(file, None, &[], DIFlags::ZERO);
        let linkage = fv.get_name().to_str().ok().map(str::to_string);
        let sp = self.builder.create_function(
            self.cu.as_debug_info_scope(),
            name,
            linkage.as_deref(),
            file,
            loc.line,
            ty,
            false,
            true,
            loc.line,
            DIFlags::ZERO,
            false,
        );
        fv.set_subprogram(sp);
        Some(sp)
    }

    /// The location of `loc` in `scope`, falling back to `decl` for code
    /// with no line of its own.
    pub fn location(
        &self,
        context: &'ctx Context,
        scope: DIScope<'ctx>,
        loc: Loc,
        decl: Loc,
    ) -> inkwell::debug_info::DILocation<'ctx> {
        let loc = if loc.line == 0 { decl } else { loc };
        self.builder
            .create_debug_location(context, loc.line, loc.col, scope, None)
    }

    pub fn finish(&self) {
        self.builder.finalize();
    }
}

/// A type's name as Aether source writes it: `Int64`, `&[Float32]`,
/// `Option<Reading>`.
fn source_name(m: &Module, t: &Ty) -> String {
    let list = |ts: &[Ty]| {
        ts.iter()
            .map(|t| source_name(m, t))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let heap = |h: &aether_air::HeapId| {
        m.heaps
            .get(h.0 as usize)
            .map_or("?", |h| h.name.as_str())
            .to_string()
    };
    match t {
        Ty::Int(i) => i.name().into(),
        Ty::Float(FloatTy::F32) => "Float32".into(),
        Ty::Float(FloatTy::F64) => "Float64".into(),
        Ty::Bool => "Bool".into(),
        Ty::Char => "Char".into(),
        Ty::Str => "Str".into(),
        Ty::Fn { params, ret } if ret.is_unit() => format!("fn({})", list(params)),
        Ty::Fn { params, ret } => format!("fn({}) -> {}", list(params), source_name(m, ret)),
        Ty::Tuple(ts) if ts.len() == 1 => format!("({},)", source_name(m, &ts[0])),
        Ty::Tuple(ts) => format!("({})", list(ts)),
        Ty::Array(x, n) => format!("[{}; {n}]", source_name(m, x)),
        Ty::Slice(x) => format!("[{}]", source_name(m, x)),
        Ty::Dyn(t) => format!("dyn {}", t.rsplit('.').next().unwrap_or(t)),
        Ty::Ref {
            mutable: false,
            inner,
        } => format!("&{}", source_name(m, inner)),
        Ty::Ref { mutable: true, inner } => format!("&var {}", source_name(m, inner)),
        Ty::Option(x) => format!("Option<{}>", source_name(m, x)),
        Ty::Result(a, b) => format!("Result<{}, {}>", source_name(m, a), source_name(m, b)),
        Ty::Vec(x, n) => format!("Vec<{}, capacity = {n}>", source_name(m, x)),
        Ty::Ring(x, n) => format!("Ring<{}, capacity = {n}>", source_name(m, x)),
        Ty::Owned(x) => format!("Owned<{}>", source_name(m, x)),
        Ty::Box(x, h) => format!("Box<{}, in {}>", source_name(m, x), heap(h)),
        Ty::Slot(x, n) => format!("Slot<{}, {n}>", source_name(m, x)),
        Ty::List(x, h) => format!("List<{}, in {}>", source_name(m, x), heap(h)),
        Ty::Text(h) => format!("Text<in {}>", heap(h)),
        Ty::Map(k, v, h) => format!(
            "HashMap<{}, {}, in {}>",
            source_name(m, k),
            source_name(m, v),
            heap(h)
        ),
        Ty::Adt(id) => {
            let name = &m.adt(*id).name;
            // `Cell<UInt8>` for an instance: the module goes, not the
            // arguments.
            {
                let at = name.find('<').unwrap_or(name.len());
                let (base, args) = name.split_at(at);
                format!("{}{args}", base.rsplit('.').next().unwrap_or(base))
            }
        }
        Ty::Peripheral(p) => (*p).into(),
        Ty::Frame(id) => format!("frame of {}", m.function(*id).name),
        Ty::Never => "!".into(),
    }
}

/// A member of a composite type: its name, type and offset in bits.
type Member<'ctx> = (String, DIType<'ctx>, u64);

impl<'ctx> Codegen<'ctx, '_> {
    /// The description of `t` (see [`Dwarf`]).
    pub(crate) fn di_type(&self, t: &Ty) -> DIType<'ctx> {
        let d = self.dwarf.as_ref().expect("a build with debug information");
        if let Some(x) = d.types.borrow().get(t) {
            return *x;
        }
        let x = self.make_di_type(d, t);
        d.types.borrow_mut().insert(t.clone(), x);
        x
    }

    fn di_bits(&self, t: &dyn AnyType<'ctx>) -> (u64, u32) {
        (self.td.get_abi_size(t) * 8, self.td.get_abi_alignment(t) * 8)
    }

    fn basic(&self, d: &Dwarf<'ctx>, name: &str, bits: u64, encoding: u32) -> DIType<'ctx> {
        d.builder
            .create_basic_type(name, bits, encoding, DIFlags::ZERO)
            .expect("a basic type has a name")
            .as_type()
    }

    /// A struct of `members`, laid out as `st`.
    fn composite(
        &self,
        d: &Dwarf<'ctx>,
        name: &str,
        st: &dyn AnyType<'ctx>,
        members: Vec<Member<'ctx>>,
    ) -> DIType<'ctx> {
        let (size, align) = self.di_bits(st);
        let scope = d.cu.as_debug_info_scope();
        let file = d.cu.get_file();
        let elements: Vec<DIType> = members
            .into_iter()
            .map(|(n, t, offset)| {
                let (size, align) = (t.get_size_in_bits(), t.get_align_in_bits());
                d.builder
                    .create_member_type(scope, &n, file, 0, size, align, offset, DIFlags::ZERO, t)
                    .as_type()
            })
            .collect();
        d.builder
            .create_struct_type(
                scope,
                name,
                file,
                0,
                size,
                align,
                DIFlags::ZERO,
                None,
                &elements,
                0,
                None,
                name,
            )
            .as_type()
    }

    /// The members of `st`, named `names` (then `_0`, `_1`, ...) and
    /// typed `tys` where given, otherwise from the LLVM type.
    fn members(
        &self,
        d: &Dwarf<'ctx>,
        st: StructType<'ctx>,
        names: &[String],
        tys: &[Ty],
    ) -> Vec<Member<'ctx>> {
        st.get_field_types()
            .iter()
            .enumerate()
            .map(|(i, ft)| {
                let name = names.get(i).cloned().unwrap_or_else(|| format!("_{i}"));
                let t = match tys.get(i) {
                    Some(t) => self.di_type(t),
                    None => self.di_llvm(d, *ft),
                };
                let offset = self.td.offset_of_element(&st, i as u32).unwrap_or(0) * 8;
                (name, t, offset)
            })
            .collect()
    }

    /// A description of a type the compiler makes up, from its LLVM type.
    fn di_llvm(&self, d: &Dwarf<'ctx>, t: BasicTypeEnum<'ctx>) -> DIType<'ctx> {
        let (size, align) = self.di_bits(&t);
        match t {
            BasicTypeEnum::IntType(_) => self.basic(d, &format!("u{size}"), size, DW_ATE_UNSIGNED),
            BasicTypeEnum::FloatType(_) => self.basic(d, &format!("f{size}"), size, DW_ATE_FLOAT),
            BasicTypeEnum::PointerType(_) => {
                let byte = self.basic(d, "UInt8", 8, DW_ATE_UNSIGNED);
                d.builder
                    .create_pointer_type("ptr", byte, size, align, AddressSpace::default())
                    .as_type()
            }
            BasicTypeEnum::StructType(st) => {
                let members = self.members(d, st, &[], &[]);
                self.composite(d, "struct", &st, members)
            }
            BasicTypeEnum::ArrayType(at) => {
                let elem = self.di_llvm(d, at.get_element_type());
                d.builder
                    .create_array_type(
                        elem,
                        size,
                        align,
                        &[std::ops::Range {
                            start: 0,
                            end: i64::from(at.len()),
                        }],
                    )
                    .as_type()
            }
            _ => self.basic(d, "bytes", size, DW_ATE_UNSIGNED),
        }
    }

    fn pointer(&self, d: &Dwarf<'ctx>, name: &str, to: DIType<'ctx>) -> DIType<'ctx> {
        let p = self.ptr();
        let (size, align) = self.di_bits(&p);
        d.builder
            .create_pointer_type(name, to, size, align, AddressSpace::default())
            .as_type()
    }

    fn make_di_type(&self, d: &Dwarf<'ctx>, t: &Ty) -> DIType<'ctx> {
        let name = source_name(self.air, t);
        let ll = self.llty(t);
        let (size, align) = self.di_bits(&ll);
        let size_ty = Ty::Int(aether_air::IntTy::Size);
        match t {
            Ty::Int(i) => {
                let enc = if i.signed() {
                    DW_ATE_SIGNED
                } else {
                    DW_ATE_UNSIGNED
                };
                self.basic(d, i.name(), size, enc)
            }
            Ty::Float(f) => {
                let n = if *f == FloatTy::F32 { "Float32" } else { "Float64" };
                self.basic(d, n, size, DW_ATE_FLOAT)
            }
            Ty::Bool => self.basic(d, "Bool", size, DW_ATE_BOOLEAN),
            Ty::Char => self.basic(d, "Char", size, DW_ATE_UTF),
            Ty::Str | Ty::Ref { .. } if matches!(t, Ty::Str) || self.is_slice_ref(t) => {
                let elem = match t {
                    Ty::Ref { inner, .. } => match &**inner {
                        Ty::Slice(x) => (**x).clone(),
                        _ => unreachable!(),
                    },
                    _ => Ty::Int(aether_air::IntTy::U8),
                };
                let st = ll.into_struct_type();
                let to = self.di_type(&elem);
                let ptr = self.pointer(d, &format!("&{}", source_name(self.air, &elem)), to);
                let len = self.di_type(&size_ty);
                let members = vec![
                    ("ptr".to_string(), ptr, 0),
                    (
                        "len".to_string(),
                        len,
                        self.td.offset_of_element(&st, 1).unwrap_or(8) * 8,
                    ),
                ];
                self.composite(d, &name, &st, members)
            }
            // The value's address and its vtable's (SPEC F.12).
            // The vtable's address, then the value's bytes (SPEC F.15).
            Ty::Slot(_, n) => {
                let names = ["vtable".to_string(), "value".to_string()];
                let tys = [
                    Ty::reference(false, Ty::Int(aether_air::IntTy::U8)),
                    Ty::Array(Box::new(Ty::Int(aether_air::IntTy::U64)), n.div_ceil(8)),
                ];
                let members = self.members(d, ll.into_struct_type(), &names, &tys);
                self.composite(d, &name, &ll, members)
            }
            Ty::Ref { inner, .. } | Ty::Box(inner, _) if matches!(**inner, Ty::Dyn(_)) => {
                let names = ["data".to_string(), "vtable".to_string()];
                let byte = Ty::reference(false, Ty::Int(aether_air::IntTy::U8));
                let tys = [byte.clone(), byte];
                let members = self.members(d, ll.into_struct_type(), &names, &tys);
                self.composite(d, &name, &ll, members)
            }
            Ty::Ref { inner, .. } | Ty::Owned(inner) | Ty::Box(inner, _) => {
                let to = self.di_type(inner);
                self.pointer(d, &name, to)
            }
            Ty::Tuple(ts) => {
                let members = self.members(d, ll.into_struct_type(), &[], ts);
                self.composite(d, &name, &ll, members)
            }
            Ty::Array(x, n) => {
                let elem = self.di_type(x);
                d.builder
                    .create_array_type(
                        elem,
                        size,
                        align,
                        &[std::ops::Range {
                            start: 0,
                            end: *n as i64,
                        }],
                    )
                    .as_type()
            }
            Ty::Vec(x, n) => {
                let names = ["items".to_string(), "len".to_string()];
                let tys = [Ty::Array(x.clone(), *n), size_ty];
                let members = self.members(d, ll.into_struct_type(), &names, &tys);
                self.composite(d, &name, &ll, members)
            }
            Ty::List(..) | Ty::Text(_) => {
                let elem = match t {
                    Ty::List(x, _) => (**x).clone(),
                    _ => Ty::Int(aether_air::IntTy::U8),
                };
                let to = self.di_type(&elem);
                let ptr = self.pointer(d, "ptr", to);
                let st = ll.into_struct_type();
                let sz = self.di_type(&size_ty);
                let members = vec![
                    ("ptr".to_string(), ptr, 0),
                    (
                        "len".to_string(),
                        sz,
                        self.td.offset_of_element(&st, 1).unwrap_or(0) * 8,
                    ),
                    (
                        "cap".to_string(),
                        sz,
                        self.td.offset_of_element(&st, 2).unwrap_or(0) * 8,
                    ),
                ];
                self.composite(d, &name, &st, members)
            }
            Ty::Adt(id) => match &self.air.adt(*id).kind {
                AdtKind::Struct(fields) => {
                    let names: Vec<String> = fields.iter().map(|f| f.name.clone()).collect();
                    let tys: Vec<Ty> = fields.iter().map(|f| f.ty.clone()).collect();
                    let members = self.members(d, ll.into_struct_type(), &names, &tys);
                    self.composite(d, &name, &ll, members)
                }
                AdtKind::Packet { fields, .. } => {
                    let names: Vec<String> = fields.iter().map(|f| f.name.clone()).collect();
                    let tys: Vec<Ty> = fields.iter().map(|f| f.ty.clone()).collect();
                    let members = self.members(d, ll.into_struct_type(), &names, &tys);
                    self.composite(d, &name, &ll, members)
                }
                AdtKind::Enum { variants, .. } => {
                    let cases: Vec<(String, i128)> = variants
                        .iter()
                        .map(|v| (v.name.clone(), v.discriminant))
                        .collect();
                    self.di_tagged(d, t, &name, &cases)
                }
            },
            Ty::Option(_) => self.di_tagged(d, t, &name, &[("None".into(), 0), ("Some".into(), 1)]),
            Ty::Result(..) => self.di_tagged(d, t, &name, &[("Ok".into(), 0), ("Err".into(), 1)]),
            Ty::Peripheral(p) => self.basic(d, p, size, DW_ATE_UNSIGNED),
            _ => match ll {
                BasicTypeEnum::StructType(st) => {
                    let members = self.members(d, st, &[], &[]);
                    self.composite(d, &name, &st, members)
                }
                other => self.di_llvm(d, other),
            },
        }
    }

    fn is_slice_ref(&self, t: &Ty) -> bool {
        matches!(t, Ty::Ref { inner, .. } if matches!(**inner, Ty::Slice(_)))
    }

    /// An enum, `Option` or `Result`: `{ tag, payload }`, the tag an
    /// enumeration of `cases` and the payload a union of one struct per
    /// variant, named after it.
    fn di_tagged(&self, d: &Dwarf<'ctx>, t: &Ty, name: &str, cases: &[(String, i128)]) -> DIType<'ctx> {
        let st = self.llty(t).into_struct_type();
        let scope = d.cu.as_debug_info_scope();
        let file = d.cu.get_file();
        let tag_ll = st.get_field_types()[0];
        let (tag_size, tag_align) = self.di_bits(&tag_ll);
        let tag_base = self.basic(d, &format!("u{tag_size}"), tag_size, DW_ATE_UNSIGNED);
        let enumerators: Vec<_> = cases
            .iter()
            .map(|(n, v)| d.builder.create_enumerator(n, *v as i64, false))
            .collect();
        let tag = d
            .builder
            .create_enumeration_type(
                scope,
                &format!("{name}.tag"),
                file,
                0,
                tag_size,
                tag_align,
                &enumerators,
                tag_base,
            )
            .as_type();
        let payload_ll = st.get_field_types()[1];
        let (psize, palign) = self.di_bits(&payload_ll);
        let variants: Vec<DIType> = (0..cases.len() as u32)
            .map(|v| {
                let fields = self.air.fields(t, Some(v));
                let pst = self.payload_ty(t, v);
                let members = self.members(d, pst, &[], &fields);
                let vt = self.composite(d, &cases[v as usize].0, &pst, members);
                d.builder
                    .create_member_type(
                        scope,
                        &cases[v as usize].0,
                        file,
                        0,
                        vt.get_size_in_bits(),
                        vt.get_align_in_bits(),
                        0,
                        DIFlags::ZERO,
                        vt,
                    )
                    .as_type()
            })
            .collect();
        let payload = d
            .builder
            .create_union_type(
                scope,
                &format!("{name}.payload"),
                file,
                0,
                psize,
                palign,
                DIFlags::ZERO,
                &variants,
                0,
                "",
            )
            .as_type();
        let offset = self.td.offset_of_element(&st, 1).unwrap_or(0) * 8;
        self.composite(
            d,
            name,
            &st,
            vec![("tag".into(), tag, 0), ("payload".into(), payload, offset)],
        )
    }
}
