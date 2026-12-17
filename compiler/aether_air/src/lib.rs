//! AIR, the Aether intermediate representation.
//!
//! The checked program (AST, resolution and types) is lowered into AIR, and
//! every backend starts from AIR. The pipeline is: source → AST → typed AST
//! → **AIR** → backend interface ([`backend`]) → LLVM.
//!
//! # The model
//!
//! - **A [`Module`]** holds the whole program: its functions, its data types
//!   ([`Adt`]: structs, enums and packets) and its systems.
//! - **A [`Function`]** is a control-flow graph of basic blocks over numbered
//!   locals. `_0` is the return value and `_1 … _n` are the parameters, as in
//!   rustc's MIR. Every block is a list of statements and one terminator.
//! - **Types are representations.** Range types become their base integer,
//!   quantities become `f32` in their base unit, and `Duration` and
//!   `Instant` become `i64` nanoseconds (SPEC 4). Each local keeps its
//!   source name and type for the dump.
//! - **Places** are a local followed by projections (`*`, fields, indices,
//!   variant payloads). **Operands** copy or move a place, or are constants.
//!   Whether a use copies or moves follows SPEC 9.1.
//! - **Checks are explicit.** Integer `+ - * / % << >>` and negation give a
//!   result and a "failed" flag ([`Rvalue::Checked`]), and an
//!   [`Terminator::Assert`] raises `ArithmeticFault` when it's set. Index
//!   and slice checks are asserts that raise `ContractFault`, left out when
//!   the index's known interval proves it in bounds (SPEC 5.5).
//! - **Raising ends the activation** (SPEC 8.3), and the values it owns are
//!   dropped on the way out. Every terminator that can raise (`call`,
//!   `assert`, `raise`) has an unwind edge: [`Unwind::Continue`] when
//!   nothing needs dropping, or a cleanup block that drops what's live and
//!   ends in [`Terminator::Resume`]. How a backend implements unwinding is
//!   its own choice.
//! - **Drops** matter only for `Owned<T>` and values containing one: they
//!   return a pool slot. Each local that holds one has a drop flag, set
//!   when the local is initialised and cleared when it moves; a drop runs
//!   only if its flag is set.
//! - **Built-in operations** (channels, pools, collections, peripherals,
//!   `log`, `clock`, packet encoding) are calls to a [`Builtin`]. The
//!   runtime or the backend implements them.
//! - **Systems** are data: their channels, pools and tasks. A task has
//!   three functions: `setup` takes its `owns` peripherals once, `init`
//!   gives its `state` (again after a restart), and `body` runs one
//!   activation with both borrowed.
//!
//! [`build::lower`] lowers a checked program, [`dump`] prints AIR as text
//! (`aether debug air`), and [`validate`] checks that AIR is well formed.

pub mod backend;
pub mod build;
pub mod coroutine;
pub mod dump;
pub mod validate;

pub use aether_types::{FloatTy, IntTy, Overflow};
pub use build::lower;

/// A whole program in AIR.
#[derive(Clone, Debug, Default)]
pub struct Module {
    pub adts: Vec<Adt>,
    pub functions: Vec<Function>,
    pub systems: Vec<System>,
    /// The board module the program imports: `SimSat` for
    /// `boards.SimSat`. It decides what the program is built for.
    pub board: Option<String>,
    /// The program's systems are for a web page (`@profile(wasm_browser)`):
    /// it's built as WebAssembly.
    pub browser: bool,
    /// The program's systems are native (`@profile(native)`): it's built
    /// for the operating system, or run on the simulator by `aether sim`.
    pub native: bool,
    /// Functions implemented in JavaScript (`extern "js"`), in declaration
    /// order.
    pub js_imports: Vec<JsImport>,
    /// Functions JavaScript can call (`@export(js)`).
    pub js_exports: Vec<FnId>,
    /// The program's heaps (`@profile(native)`), by [`HeapId`].
    pub heaps: Vec<Heap>,
    /// The source files, by [`Loc::file`]: their names as the compiler
    /// was given them, for debug information.
    pub files: Vec<String>,
    /// A table of methods for each type made into a trait object, by
    /// [`VtableId`] (SPEC F.12).
    pub vtables: Vec<Vtable>,
}

/// An index into [`Module::vtables`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VtableId(pub u32);

/// The methods of `ty`'s implementation of a trait, in the trait's order:
/// what a call through `&dyn Trait` looks up.
#[derive(Clone, Debug, PartialEq)]
pub struct Vtable {
    /// `main.Shape for main.Square`.
    pub name: String,
    /// The type it's for, which a `Box<dyn Trait>` drops and frees.
    pub ty: Ty,
    pub methods: Vec<FnId>,
}

/// Where in the source an AIR statement, terminator or function comes
/// from, for debug information: a file of [`Module::files`], and a line and
/// column counted from 1. Line 0 means unknown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Loc {
    pub file: u32,
    pub line: u32,
    pub col: u32,
    /// The lexical scope: 0 for the function, otherwise one plus an index
    /// into [`Function::scopes`].
    pub scope: u32,
}

/// A block of source with its own bindings, for debug information.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scope {
    /// The scope it's in, as in [`Loc::scope`].
    pub parent: u32,
    /// Where it starts.
    pub loc: Loc,
}

/// A heap: `heap main: Heap<limit = 64 MiB, exhausted = raise>`.
#[derive(Clone, Debug, PartialEq)]
pub struct Heap {
    pub name: String,
    /// In bytes.
    pub limit: u64,
    /// `exhausted = raise`: a growing operation that can't get memory
    /// raises `MemoryFault.Exhausted`. Otherwise it gives the value back.
    pub raise: bool,
}

/// An index into [`Module::heaps`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct HeapId(pub u32);

/// An `extern "js"` function: a [`FnKind::ExternJs`] function with no
/// blocks, which the backend makes a call into JavaScript.
#[derive(Clone, Debug, PartialEq)]
pub struct JsImport {
    pub function: FnId,
    /// The JavaScript function's name.
    pub name: String,
    /// The module it's in, from `@js(module = ...)`: the path, relative to
    /// the directory the compiler runs in. `None` for a function the page
    /// provides when it starts the program.
    pub module: Option<String>,
}

impl Module {
    pub fn adt(&self, id: AdtId) -> &Adt {
        &self.adts[id.0 as usize]
    }

    pub fn function(&self, id: FnId) -> &Function {
        &self.functions[id.0 as usize]
    }

    /// The fields of `t`, or of one of its variants' payload.
    pub fn fields(&self, t: &Ty, variant: Option<u32>) -> Vec<Ty> {
        match (t, variant) {
            (Ty::Tuple(ts), None) => ts.clone(),
            (Ty::Option(x), Some(1)) => vec![(**x).clone()],
            (Ty::Result(a, _), Some(0)) => vec![(**a).clone()],
            (Ty::Result(_, b), Some(1)) => vec![(**b).clone()],
            (Ty::Adt(id), v) => match (&self.adt(*id).kind, v) {
                (AdtKind::Struct(fields), None) => fields.iter().map(|f| f.ty.clone()).collect(),
                (AdtKind::Packet { fields, .. }, None) => fields.iter().map(|f| f.ty.clone()).collect(),
                (AdtKind::Enum { variants, .. }, Some(v)) => variants
                    .get(v as usize)
                    .map(|x| x.fields.clone())
                    .unwrap_or_default(),
                _ => Vec::new(),
            },
            _ => Vec::new(),
        }
    }

    /// How many variants an enum, `Option` or `Result` has.
    pub fn variant_count(&self, t: &Ty) -> Option<u32> {
        match t {
            Ty::Option(_) | Ty::Result(..) => Some(2),
            Ty::Adt(id) => match &self.adt(*id).kind {
                AdtKind::Enum { variants, .. } => Some(variants.len() as u32),
                _ => None,
            },
            _ => None,
        }
    }

    /// The type of a place, given the function's locals; `None` if a
    /// projection doesn't fit the type.
    pub fn try_place_ty(&self, locals: &[LocalDecl], p: &Place) -> Option<Ty> {
        let mut t = locals.get(p.local.0 as usize)?.ty.clone();
        let mut variant = None;
        for proj in &p.proj {
            if variant.is_some() && !matches!(proj, Proj::Field(_)) {
                return None;
            }
            t = match (proj, t) {
                (
                    Proj::Deref,
                    Ty::Ref { inner, .. } | Ty::Owned(inner) | Ty::Box(inner, _) | Ty::Slot(inner, _),
                ) => *inner,
                (Proj::Index(_), Ty::Array(x, _) | Ty::Slice(x)) => *x,
                (Proj::Variant(v), t) => {
                    if *v >= self.variant_count(&t)? {
                        return None;
                    }
                    variant = Some(*v);
                    t
                }
                (Proj::Field(i), t) => self.fields(&t, variant.take()).get(*i as usize)?.clone(),
                _ => return None,
            };
        }
        variant.is_none().then_some(t)
    }

    /// The type of a place that fits its projections.
    pub fn place_ty(&self, locals: &[LocalDecl], p: &Place) -> Ty {
        self.try_place_ty(locals, p).unwrap_or_else(Ty::unit)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AdtId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FnId(pub u32);

/// A local of a function: `_0` is the return value, then the parameters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Local(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlockId(pub u32);

/// A channel or pool of a system: the system's index and the item's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ChannelId {
    pub system: u32,
    pub index: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PoolId {
    pub system: u32,
    pub index: u32,
}

// ---- types ---------------------------------------------------------------

/// A type, as it is represented (SPEC 4).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Ty {
    Int(IntTy),
    Float(FloatTy),
    Bool,
    Char,
    Str,
    /// `()` is the empty tuple.
    Tuple(Vec<Ty>),
    Array(Box<Ty>, u64),
    /// Only behind a reference.
    Slice(Box<Ty>),
    /// `dyn Shape`, by the trait's name: only behind a reference, which is
    /// the value's address and its [`Vtable`]'s (SPEC F.12).
    Dyn(String),
    Ref {
        mutable: bool,
        inner: Box<Ty>,
    },
    /// `None` is variant 0 and `Some` variant 1.
    Option(Box<Ty>),
    /// `Ok` is variant 0 and `Err` variant 1.
    Result(Box<Ty>, Box<Ty>),
    Vec(Box<Ty>, u64),
    Ring(Box<Ty>, u64),
    /// A pool slot; dereferences to the `T` inside.
    Owned(Box<Ty>),
    /// `Box<T, in h>`: the address of one `T` in heap `h`; dereferences to
    /// it. `Box<dyn Trait, in h>` is the address and the value's vtable
    /// (SPEC F.13).
    Box(Box<Ty>, HeapId),
    /// `Slot<dyn Trait, N>`: the value's vtable, then `N` bytes (rounded up
    /// to 8) holding the value, at an alignment of 8; dereferences to the
    /// `dyn Trait` (SPEC F.15).
    Slot(Box<Ty>, u64),
    /// `List<T, in h>`: a buffer in heap `h`, its length and its capacity.
    List(Box<Ty>, HeapId),
    /// `Text<in h>`: UTF-8 bytes in heap `h`, laid out like a list of `u8`.
    Text(HeapId),
    /// `HashMap<K, V, in h>`: its entries `(K, V)` in insertion order, and
    /// an index from hashes to them, in heap `h`.
    Map(Box<Ty>, Box<Ty>, HeapId),
    /// A struct, enum or packet, including the built-in error enums.
    Adt(AdtId),
    /// A SimSat peripheral handle: `Adc`, `Uart`, `Pin`, `OutputPin`, `Gpio`.
    Peripheral(&'static str),
    /// The state of a running call of an async function: its frame (see
    /// [`Frame`]). Only a local of an async function has this type.
    Frame(FnId),
    /// A function value or closure (SPEC F.9): the address of a function
    /// whose first parameter is the environment, and the environment's
    /// address (null when it captures nothing).
    Fn {
        params: Vec<Ty>,
        ret: Box<Ty>,
    },
    Never,
}

impl Ty {
    pub fn unit() -> Ty {
        Ty::Tuple(Vec::new())
    }

    pub fn is_unit(&self) -> bool {
        matches!(self, Ty::Tuple(ts) if ts.is_empty())
    }

    pub fn reference(mutable: bool, inner: Ty) -> Ty {
        Ty::Ref {
            mutable,
            inner: Box::new(inner),
        }
    }
}

/// A user struct, enum or packet, or a built-in enum.
#[derive(Clone, Debug, PartialEq)]
pub struct Adt {
    /// The qualified name: `types.Reading`, `boards.SimSat.AdcError`.
    pub name: String,
    pub kind: AdtKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum AdtKind {
    Struct(Vec<Field>),
    Enum {
        /// The tag's type: the `@repr` type, or `u8` (`u16` past 256).
        tag: IntTy,
        variants: Vec<Variant>,
        /// Marked `@fault`.
        fault: bool,
    },
    /// A packet's fields, and how each is put on the wire (SPEC 3.10).
    Packet {
        fields: Vec<PacketField>,
        apid: Option<u16>,
        /// `kind = telecommand` in `@ccsds`, rather than `telemetry`.
        telecommand: bool,
        /// `DATA_SIZE` and `WIRE_SIZE` in bytes.
        sizes: Option<(u64, u64)>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub name: String,
    pub ty: Ty,
    /// The field's quantity, for `{x:?}`: AIR represents quantities as
    /// floats.
    pub unit: Option<aether_syntax::units::QuantityKind>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Variant {
    pub name: String,
    pub discriminant: i128,
    pub fields: Vec<Ty>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PacketField {
    pub name: String,
    pub ty: Ty,
    /// `as T`: the integer type on the wire.
    pub wire: Option<IntTy>,
    /// `per q`: the wire's step, in the field's base unit.
    pub per: Option<f64>,
    /// The field's quantity, for decoding: AIR represents quantities as
    /// floats.
    pub unit: Option<aether_syntax::units::QuantityKind>,
}

// ---- functions -------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct Function {
    /// The qualified name: `sensors.read`, `telemetry.TelemetryFrame.empty`,
    /// `main.Obc.sample.body`.
    pub name: String,
    pub kind: FnKind,
    /// How many parameters there are: they are `_1 … _n`.
    pub params: u32,
    /// Every local, `_0` first.
    pub locals: Vec<LocalDecl>,
    /// `bb0` is the entry.
    pub blocks: Vec<Block>,
    /// An async function or task body: a state machine. `None` for the
    /// others.
    pub frame: Option<Frame>,
    /// Where it's declared. Line 0 for code the compiler makes up.
    pub loc: Loc,
    /// Its blocks with bindings, for debug information.
    pub scopes: Vec<Scope>,
}

/// How an async function runs as a state machine (SPEC D.4). A call
/// starts it, then polls it: each poll runs from where the last stopped
/// until it returns or reaches a [`Terminator::Suspend`].
///
/// The locals in [`Frame::locals`] live in the frame, which the caller
/// owns, so they keep their values while the function is suspended. The
/// others are temporaries that never live across a suspension, and are
/// on the stack of each poll.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    /// The locals kept in the frame, in order: always `_0` and the
    /// parameters.
    pub locals: Vec<Local>,
    /// Where each suspension resumes: state `i + 1` is `resumes[i]`;
    /// state 0 is the start, `bb0`.
    pub resumes: Vec<BlockId>,
}

impl Function {
    pub fn local(&self, l: Local) -> &LocalDecl {
        &self.locals[l.0 as usize]
    }

    pub fn ret(&self) -> &Ty {
        &self.locals[0].ty
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FnKind {
    Fn,
    /// Takes the task's `owns` peripherals, once, when the system starts.
    TaskSetup,
    /// Gives the task's `state`: at start, and again on `on fault restart`.
    TaskInit,
    /// One activation: `_1` is `&var` the `owns` tuple, `_2` `&var` the
    /// `state` tuple.
    TaskBody,
    /// Implemented in JavaScript (see [`JsImport`]): it has no blocks.
    ExternJs,
    /// Implemented in the runtime as `aether_rt_<name>`, with the C ABI
    /// (`extern "rt"` in a standard module): it has no blocks.
    ExternRt,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LocalDecl {
    pub ty: Ty,
    pub kind: LocalKind,
    /// Where it's declared, for debug information: the code being lowered
    /// when it was made.
    pub loc: Loc,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LocalKind {
    /// `_0`.
    Return,
    /// A parameter, a `let`, `var` or pattern binding: its name and its
    /// source type.
    Named {
        name: String,
        source: String,
        mutable: bool,
    },
    /// An intermediate value.
    Temp,
    /// The drop flag of a local.
    DropFlag(Local),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    /// Where each statement comes from, as many as there are statements.
    pub locs: Vec<Loc>,
    pub term: Terminator,
    pub term_loc: Loc,
    /// A cleanup block, reached only by unwinding.
    pub cleanup: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stmt {
    Assign(Place, Rvalue),
    /// Drop the value at `place` if `flag` is set (always, without a
    /// flag), returning any pool slots it holds.
    Drop {
        place: Place,
        flag: Option<Local>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Place {
    pub local: Local,
    pub proj: Vec<Proj>,
}

impl Place {
    pub fn local(l: Local) -> Place {
        Place {
            local: l,
            proj: Vec::new(),
        }
    }

    pub fn project(&self, p: Proj) -> Place {
        let mut place = self.clone();
        place.proj.push(p);
        place
    }

    pub fn deref(&self) -> Place {
        self.project(Proj::Deref)
    }

    pub fn field(&self, i: u32) -> Place {
        self.project(Proj::Field(i))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Proj {
    /// Through a reference or an `Owned<T>`.
    Deref,
    /// A struct, tuple or packet field, or a field of a variant's payload
    /// after [`Proj::Variant`].
    Field(u32),
    /// An array or slice element; the index is a `usize` local.
    Index(Local),
    /// The payload of an enum, `Option` or `Result` known to be this
    /// variant.
    Variant(u32),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Operand {
    Copy(Place),
    Move(Place),
    Const(Const),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Const {
    Int(i128, IntTy),
    Float(f64, FloatTy),
    Bool(bool),
    Char(char),
    Str(String),
    /// `()`.
    Unit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Shl,
    Shr,
    BitAnd,
    BitOr,
    BitXor,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

impl BinOp {
    pub fn as_str(self) -> &'static str {
        match self {
            BinOp::Add => "add",
            BinOp::Sub => "sub",
            BinOp::Mul => "mul",
            BinOp::Div => "div",
            BinOp::Rem => "rem",
            BinOp::Shl => "shl",
            BinOp::Shr => "shr",
            BinOp::BitAnd => "and",
            BinOp::BitOr => "or",
            BinOp::BitXor => "xor",
            BinOp::Eq => "eq",
            BinOp::Ne => "ne",
            BinOp::Lt => "lt",
            BinOp::Le => "le",
            BinOp::Gt => "gt",
            BinOp::Ge => "ge",
        }
    }

    pub fn is_comparison(self) -> bool {
        matches!(
            self,
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnOp {
    /// Floats only; integer negation is `Checked(Sub, 0, x)`.
    Neg,
    /// `not` on `bool`.
    Not,
    /// `~` on integers.
    BitNot,
    /// Floats only: `x.abs()`, `x.sqrt()`, `x.sin()` and `x.cos()`.
    Abs,
    Sqrt,
    Sin,
    Cos,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rounding {
    Round,
    Floor,
    Ceil,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Rvalue {
    Use(Operand),
    Ref {
        mutable: bool,
        place: Place,
    },
    /// `&place` as `&dyn Trait`, with the vtable of the place's type
    /// (SPEC F.12).
    DynRef {
        mutable: bool,
        place: Place,
        vtable: VtableId,
    },
    /// A `Box<T, in h>` as a `Box<dyn Trait, in h>`, with the vtable of
    /// `T` (SPEC F.13).
    DynBox {
        value: Operand,
        vtable: VtableId,
    },
    /// `Slot.new(value)`: the value moved into a `Slot<dyn Trait, N>`, with
    /// its type's vtable (SPEC F.15).
    DynSlot {
        value: Operand,
        vtable: VtableId,
        size: u64,
    },
    /// `&place[lo..hi]`, after its bounds are checked.
    Subslice {
        mutable: bool,
        place: Place,
        lo: Operand,
        hi: Operand,
    },
    /// An operation that can't fail: comparisons, bitwise operations,
    /// float arithmetic, and integer arithmetic proven in range.
    Binary(BinOp, Operand, Operand),
    /// Integer arithmetic giving `(result, failed)`; `failed` is overflow,
    /// a shift by the width or more, or division by zero.
    Checked(BinOp, Operand, Operand),
    Unary(UnOp, Operand),
    /// A numeric conversion whose value fits: widening an integer, an
    /// integer to a float, `f32` and `f64` either way, or narrowing an
    /// integer whose known interval fits the target (SPEC 5.1).
    Cast(Operand, Ty),
    /// A float to an integer, rounding as given and saturating.
    FloatToInt(Rounding, Operand, IntTy),
    Aggregate(Aggregate, Vec<Operand>),
    /// `[x; n]`.
    Repeat(Operand, u64),
    /// The variant index of an enum, `Option` or `Result`, as `u32`.
    Variant(Place),
    /// An array or slice's length, as `usize`.
    Len(Place),
    /// A function value: `func` with the environment `env`, a reference
    /// to its captures, or none (SPEC F.9). `func`'s first parameter is
    /// the environment.
    Closure {
        func: FnId,
        env: Option<Operand>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Aggregate {
    Tuple,
    Array(Ty),
    /// A struct or packet.
    Struct(AdtId),
    /// An enum variant, by index.
    Enum(AdtId, u32),
    /// `None` (0) or `Some` (1), with the `Option`'s type.
    Option(Ty, u32),
    /// `Ok` (0) or `Err` (1), with the `Result`'s type.
    Result(Ty, u32),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Terminator {
    Goto(BlockId),
    If {
        cond: Operand,
        then: BlockId,
        else_: BlockId,
    },
    /// Jump by an integer value. Without a default, the cases cover every
    /// value that can occur.
    Switch {
        value: Operand,
        cases: Vec<(i128, BlockId)>,
        default: Option<BlockId>,
    },
    Call {
        callee: Callee,
        args: Vec<Operand>,
        dest: Place,
        /// `None` when the call never returns.
        next: Option<BlockId>,
        unwind: Unwind,
    },
    /// Continue to `next` if `cond == expected`; otherwise raise `fault`.
    Assert {
        cond: Operand,
        expected: bool,
        fault: RuntimeFault,
        next: BlockId,
        unwind: Unwind,
    },
    /// `raise e`: end the activation with a fault value.
    Raise {
        value: Operand,
        unwind: Unwind,
    },
    /// The end of a cleanup block: continue raising.
    Resume,
    /// In an async function: stop this poll, to continue at `resume` with
    /// the next. A waiting operation just before it has told the runtime
    /// what to wait for.
    Suspend {
        resume: BlockId,
    },
    Return,
    Unreachable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unwind {
    /// Nothing to drop: the raise leaves the function directly.
    Continue,
    /// Run this cleanup block first.
    Cleanup(BlockId),
}

/// The faults the runtime raises (SPEC 8.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuntimeFault {
    /// Integer overflow or division by zero.
    Arithmetic,
    /// An index or slice out of bounds.
    Contract,
    /// A heap with `exhausted = raise` at its limit: `MemoryFault.Exhausted`.
    Memory,
}

impl RuntimeFault {
    pub fn name(self) -> &'static str {
        match self {
            RuntimeFault::Arithmetic => "ArithmeticFault",
            RuntimeFault::Contract => "ContractFault",
            RuntimeFault::Memory => "MemoryFault.Exhausted",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Callee {
    Fn(FnId),
    Builtin(Builtin),
    /// Starts a call of an async function: `(&var frame, args...)` puts the
    /// arguments in the frame, ready for the first poll.
    Start(FnId),
    /// `group.spawn(f(args))` (SPEC E.19): `(&var group, capacity, args...)
    /// -> Bool`. Asks the runtime for a frame in the group (a `UInt64`
    /// slot holding the address of the runtime's record, null at first),
    /// starts the call in it as `Start` does, and says whether it could:
    /// false when `capacity` of the group's tasks are running.
    Spawn(FnId),
    /// Runs a started async function until it returns or suspends:
    /// `(&var frame) -> T?`, `Some(result)` once it has returned. It can
    /// raise.
    Poll(FnId),
    /// Calls a function value (a [`Ty::Fn`]), passing its environment
    /// before the arguments. It can raise.
    Value(Operand),
    /// Calls method `n` of a trait object's vtable (SPEC F.12). The first
    /// argument is the `&dyn` or `&var dyn` reference, whose value's
    /// address is passed as `self`. It can raise.
    Dyn(u32),
}

/// The built-in operations. Arguments that are receivers come first, as
/// references for `&self` and `&var self` methods.
#[derive(Clone, Debug, PartialEq)]
pub enum Builtin {
    /// `ch.tx.send(x)`: `Result<(), T>` on `reject`, `()` otherwise.
    Send(ChannelId),
    /// `(core: Size) -> UInt64`: the handle of core `core`'s channel of a
    /// `PerCore` (SPEC E.21), whose index in `System::core_channels` the
    /// id gives. `core` is below the core count.
    CoreChannel(ChannelId),
    /// `ch.of(i).tx.send(x)` and the rest: as `Send`, `TrySend`, `TryRecv`
    /// and `Recv`, with the channel's handle first.
    CoreSend(ChannelId),
    CoreTrySend(ChannelId),
    CoreTryRecv(ChannelId),
    CoreRecv(ChannelId),
    /// `() -> Size`: this core's number, and how many there are.
    CoreId,
    CoreCount,
    /// Reply slots (SPEC E.22), whose index in `System::replies` the id
    /// gives. `() -> Option<UInt64>`: a ticket for one of this core's free
    /// slots, if any.
    ReplyReserve(ChannelId),
    /// `(ticket: UInt64, value: T) -> Bool`: whether the answer went in,
    /// on whichever core the ticket names.
    ReplyAnswer(ChannelId),
    /// `(ticket: UInt64) -> Bool`: whether the ticket is a reserved slot of
    /// this core's, as `ReplyWait` needs.
    ReplyOwns(ChannelId),
    /// `(ticket: UInt64) -> Option<T>`: one try of `wait(ticket).await`,
    /// which frees the slot once it has the answer.
    ReplyWait(ChannelId),
    /// `ch.tx.try_send(x) -> Result<(), T>`.
    TrySend(ChannelId),
    /// `ch.rx.take() -> T`, in a task released by `ch`.
    Take(ChannelId),
    /// `ch.rx.try_recv() -> T?`; also each step of `drain()`.
    TryRecv(ChannelId),
    /// One try of `ch.rx.recv().await -> T?`: an item, or `None` after
    /// telling the runtime to poll the task again when one arrives.
    Recv(ChannelId),
    /// One try of `sleep(d).await`: `(until: i64) -> Bool`, true once the
    /// clock reads `until`; otherwise it tells the runtime to poll the
    /// task again then.
    WaitUntil,
    /// `wait_signal(key) -> Bool`: one try of `js_event(key).await`; true
    /// once JavaScript has signalled `key` since the task began waiting.
    WaitSignal,
    /// `pool.take(init) -> Owned<T>?`.
    PoolTake(PoolId),
    /// `Vec.new()`, `Ring.new()`.
    VecNew,
    RingNew,
    /// `(&var v, x) -> Result<(), T>`.
    VecPush,
    /// `(&v) -> usize`.
    VecLen,
    /// `(&v, i) -> T?`.
    VecGet,
    /// `(&v, i) -> &T`, with `i < len`: one step of `for x in &v`.
    VecAt,
    /// `(&var r, x)`.
    RingPushOverwrite,
    RingLen,
    /// `(&r, i) -> &T`, oldest first, with `i < len`.
    RingAt,
    /// `(x, &var out) -> Bool`: `Box.new(x)` in heap `h`, written to `out`;
    /// false if the heap is at its limit, in which case `x` has been
    /// dropped. For `exhausted = raise` (SPEC F.13).
    BoxNew(HeapId),
    /// `(x) -> Result<Box<T, in h>, T>`: `x` back if the heap is at its
    /// limit. For `exhausted = error`.
    BoxTryNew(HeapId),
    /// `List.new()`: empty, with no buffer yet.
    ListNew,
    /// `(&var l, x) -> Bool`: false if the heap couldn't grow the list, in
    /// which case `x` has been dropped. For `exhausted = raise`.
    ListPush,
    /// `(&var l, x) -> Result<(), T>`: `x` back if the heap couldn't grow
    /// the list. For `exhausted = error`.
    ListTryPush,
    /// `(&var l) -> T?`: the last element, moved out.
    ListPop,
    /// `(&l) -> usize`.
    ListLen,
    /// `(&l, i) -> T?`.
    ListGet,
    /// `(&l, i) -> &T`, with `i < len`.
    ListAt,
    /// `Text.new()`.
    TextNew,
    /// `(&var t, refs to the placeholders' values...) -> Bool`: appends
    /// the formatted pieces, as `Log` prints them. False, with the text
    /// unchanged, if the heap couldn't grow it. For `exhausted = raise`.
    TextWrite {
        pieces: Vec<LogPiece>,
    },
    /// As `TextWrite`, but `-> Result<(), ()>`. For `exhausted = error`.
    TextTryWrite {
        pieces: Vec<LogPiece>,
    },
    /// `(&t) -> usize`: the length in bytes.
    TextLen,
    /// `(&var t)`: empties it, keeping the buffer.
    TextClear,
    /// `(&var l)`: drops the elements, keeping the buffer.
    ListClear,
    /// `(&var m)`: drops the entries, keeping the memory.
    MapClear,
    /// `HashMap.new()`.
    MapNew,
    /// `(&var m, k, v, &var V?) -> Bool`: the old value goes to the last
    /// argument. False, with `k` and `v` dropped, if the heap couldn't
    /// grow the map. For `exhausted = raise`.
    MapInsert,
    /// `(&var m, k, v) -> Result<V?, (K, V)>`. For `exhausted = error`.
    MapTryInsert,
    /// `(&m, &k) -> V?`.
    MapGet,
    /// `(&m, &k) -> Bool`.
    MapContains,
    /// `(&var m, &k) -> V?`: the stored key is dropped.
    MapRemove,
    /// `(&m) -> usize`.
    MapLen,
    /// `(&group) -> Size`: how many of a task group's tasks are running.
    GroupLen,
    /// `(&m, i) -> &(K, V)`, with `i < len`: one step of `for e in &m`.
    MapAt,
    /// A peripheral moved out of the board: `board.adc1`, `board.pins.pa5`.
    Peripheral(Vec<String>),
    /// `(&var adc, ch: u8) -> Result<u16, AdcError>`.
    AdcRead,
    /// `(&var uart, bytes: &[u8]) -> Result<(), UartError>`.
    UartRead,
    UartWrite,
    /// `(pin) -> OutputPin`.
    PinIntoOutput,
    PinSetHigh,
    PinSetLow,
    PinToggle,
    /// `log.<level>(...)`: the arguments are references to the values the
    /// placeholders name, in order.
    Log {
        level: &'static str,
        pieces: Vec<LogPiece>,
    },
    /// `clock.now() -> i64`.
    ClockNow,
    /// `fault_log.count() -> u16`.
    FaultLogCount,
    /// The start of each loop iteration: a point where the task may be
    /// preempted, or stopped (`TimingFault`) in the simulator. It can
    /// raise, so it has an unwind edge. Inserted by lowering.
    Tick,
    /// `par for` and `par { }` (SPEC E.16): `(env: &T, n: usize) -> ()`,
    /// calling function `body(env, i)` for each `i` in `0..n`, on several
    /// threads where there are some. The body takes the environment and
    /// the index, and returns `()`. It can raise, so it has an unwind edge.
    Par(FnId),
    /// `thread.scope(f)` (SPEC F.11): `(f) -> ()`, where `f` is the
    /// scope's closure, a `fn(usize)` taking the scope's handle. The
    /// runtime calls it, then runs the threads it spawned. It can raise.
    ThreadScope,
    /// `s.spawn(f)`: `(scope, f) -> ()`. Queues `f`, a `fn()` whose code is
    /// function `.0`, with a copy of its environment.
    Spawn(FnId),
    /// `(&packet, &var [u8]) -> Result<usize, EncodeError>`.
    Encode(AdtId),
    /// `P.decode(bytes) -> Result<P, DecodeError>` for packet `P`.
    Decode(AdtId),
    /// `Volt.from_counts(raw: u16, full_scale: f32, bits: u8) -> f32`.
    FromCounts,
    /// `T.try_from(x) -> Result<T, RangeError>`, into `lo..=hi`.
    TryFrom {
        lo: i128,
        hi: i128,
    },
    /// `T.clamp(x) -> T`, into `lo..=hi`.
    Clamp {
        lo: i128,
        hi: i128,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum LogPiece {
    Text(String),
    /// The next argument, how to print it, and the path written.
    Arg {
        path: String,
        format: LogFormat,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogFormat {
    /// Integers, floats, `Bool`, `Char`, `Str`.
    Plain,
    /// A quantity, with its base unit (SPEC 9.4).
    Quantity(aether_syntax::units::QuantityKind),
    /// `{x:?}`.
    Debug,
}

// ---- systems ---------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct System {
    /// The qualified name: `main.Obc`.
    pub name: String,
    pub channels: Vec<Channel>,
    pub pools: Vec<Pool>,
    pub tasks: Vec<Task>,
    /// Its `PerCore` channels (SPEC E.21): each a channel for every core.
    pub core_channels: Vec<Channel>,
    /// Its reply slots (SPEC E.22), each with `capacity` the slots a core
    /// has, and `overflow` unused.
    pub replies: Vec<Channel>,
    /// Its `ThreadPerCore` executor's cores (SPEC E.20): 0 for none,
    /// `u32::MAX` for `cores = all`.
    pub cores: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Channel {
    pub name: String,
    pub elem: Ty,
    pub capacity: u64,
    pub overflow: Overflow,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pool {
    pub name: String,
    pub elem: Ty,
    pub slots: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Task {
    pub name: String,
    pub release: Release,
    pub deadline_ns: i64,
    /// Higher runs first. Written priorities rank above assigned ones
    /// (SPEC 7.1), which are deadline-monotonic.
    pub rank: u32,
    /// The written priority, if any.
    pub priority: Option<u8>,
    pub wcet_ns: Option<i64>,
    pub on_fault: Option<FaultPolicy>,
    /// The names of the `owns` items and of the `state` items, in order:
    /// the fields of the two tuples the body borrows.
    pub owns: Vec<String>,
    pub state: Vec<String>,
    pub setup: FnId,
    pub init: FnId,
    pub body: FnId,
    /// `@executor(...)`: it runs on every core of the system's executor.
    pub every_core: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Release {
    Every {
        period_ns: i64,
    },
    /// Released by each item arriving on a channel.
    On {
        channel: ChannelId,
        min_interval_ns: i64,
    },
    /// An async task: started once, then polled until its body ends.
    Async,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaultPolicy {
    Restart,
    Ignore,
}
