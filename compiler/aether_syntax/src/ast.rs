//! The abstract syntax tree (SPEC.md sections 3–6).
//!
//! The parser builds it without resolving names: `a.b` is always a field
//! access on `a`, even when `a` turns out to be a module or a type, and a
//! lone `None` in a pattern is an identifier pattern. Name resolution
//! (sitting 11) decides what each name means.
//!
//! Every node has a span. Nodes that failed to parse become `Error` nodes,
//! so later stages can skip them without reporting the same mistake again.

use crate::source::Span;
use crate::token::Number;
use crate::units::Unit;

#[derive(Clone, Debug, PartialEq)]
pub struct Ident {
    pub name: String,
    pub span: Span,
}

// ---- types ---------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct Type {
    pub kind: TypeKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TypeKind {
    /// `Volt`, `core.time.Instant`, `Channel<Reading, capacity = 16>`.
    Path {
        segments: Vec<Ident>,
        args: Vec<GenericArg>,
    },
    /// `[T; N]`
    Array {
        elem: Box<Type>,
        len: Box<Expr>,
    },
    /// `[T]`, only behind a borrow.
    Slice(Box<Type>),
    /// `dyn Shape`: a value of any type that implements the trait, only
    /// behind a borrow (SPEC F.12).
    Dyn(Ident),
    /// `&T` or `&var T`.
    Ref {
        mutable: bool,
        inner: Box<Type>,
    },
    /// `(A, B)`; `()` is the empty tuple.
    Tuple(Vec<Type>),
    /// `T?`
    Option(Box<Type>),
    /// `fn(Int32, Bool) -> Int32`: a function, or with `&`, a closure
    /// (SPEC F.9). Without `->`, it returns `()`.
    Fn {
        params: Vec<Type>,
        ret: Option<Box<Type>>,
    },
    /// `UInt8 range 0..19`
    Range {
        base: Box<Type>,
        lo: Box<Expr>,
        hi: Box<Expr>,
        inclusive: bool,
    },
    Error,
}

#[derive(Clone, Debug, PartialEq)]
pub enum GenericArg {
    Type(Type),
    /// A constant, such as the capacity in `Vec<T, 64>`.
    Const(Expr),
    /// `capacity = 16`, `overflow = drop_oldest`.
    Named {
        name: Ident,
        value: Expr,
    },
    /// `in main`: the heap a growable collection allocates from.
    In(Ident),
}

// ---- expressions -----------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Mul,
    Div,
    Rem,
    Add,
    Sub,
    Shl,
    Shr,
    BitAnd,
    BitXor,
    BitOr,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

impl BinOp {
    pub fn as_str(self) -> &'static str {
        match self {
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Rem => "%",
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Shl => "<<",
            BinOp::Shr => ">>",
            BinOp::BitAnd => "&",
            BinOp::BitXor => "^",
            BinOp::BitOr => "|",
            BinOp::Eq => "==",
            BinOp::Ne => "!=",
            BinOp::Lt => "<",
            BinOp::Le => "<=",
            BinOp::Gt => ">",
            BinOp::Ge => ">=",
            BinOp::And => "and",
            BinOp::Or => "or",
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
    Neg,
    Not,
    BitNot,
    Deref,
}

impl UnOp {
    pub fn as_str(self) -> &'static str {
        match self {
            UnOp::Neg => "-",
            UnOp::Not => "not",
            UnOp::BitNot => "~",
            UnOp::Deref => "*",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Arg {
    /// `Some` for a named argument: `full_scale: 3.3 V`.
    pub name: Option<Ident>,
    pub value: Expr,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FieldInit {
    pub name: Ident,
    /// `None` for the shorthand `Reading { temp }`.
    pub value: Option<Expr>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Arm {
    pub pat: Pat,
    pub guard: Option<Expr>,
    pub body: Expr,
    pub span: Span,
}

/// The head of an `if` or `while`: a condition, or `let pattern = value`.
#[derive(Clone, Debug, PartialEq)]
pub enum Cond {
    Expr(Expr),
    Let { pat: Pat, value: Expr },
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExprKind {
    Number(Number),
    Quantity(Number, &'static Unit),
    Str(String),
    /// `b"GET"`: a `[UInt8; N]` (SPEC 2.5).
    Bytes(Vec<u8>),
    Char(char),
    Bool(bool),
    Name(Ident),
    /// `self`
    SelfValue,
    /// `.Nominal`: a variant of an enum known from context.
    Variant(Ident),
    Field {
        base: Box<Expr>,
        name: Ident,
    },
    Call {
        callee: Box<Expr>,
        args: Vec<Arg>,
    },
    MethodCall {
        receiver: Box<Expr>,
        name: Ident,
        args: Vec<Arg>,
    },
    /// `e.await`, in an async function or task.
    Await(Box<Expr>),
    Index {
        base: Box<Expr>,
        index: Box<Expr>,
    },
    /// `a..b`, `a..=b`, `..b`, `a..`; only inside `[]` and `for`.
    Range {
        lo: Option<Box<Expr>>,
        hi: Option<Box<Expr>>,
        inclusive: bool,
    },
    Unary {
        op: UnOp,
        expr: Box<Expr>,
    },
    Borrow {
        mutable: bool,
        expr: Box<Expr>,
    },
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    Cast {
        expr: Box<Expr>,
        ty: Type,
    },
    /// `expr?`
    Try(Box<Expr>),
    /// `Reading { temp, battery: 3.9 V }`; `ty` is the path before the braces.
    Struct {
        ty: Box<Expr>,
        fields: Vec<FieldInit>,
    },
    Array(Vec<Expr>),
    ArrayRepeat {
        value: Box<Expr>,
        count: Box<Expr>,
    },
    /// `(a, b)`; `()` is the unit value.
    Tuple(Vec<Expr>),
    Paren(Box<Expr>),
    Block(Block),
    If {
        cond: Box<Cond>,
        then: Block,
        else_: Option<Box<Expr>>,
    },
    Match {
        scrutinee: Box<Expr>,
        arms: Vec<Arm>,
    },
    /// `for`, or with `par`, `par for` (SPEC E.16): the body runs on
    /// several threads.
    For {
        pat: Box<Pat>,
        iter: Box<Expr>,
        body: Block,
        par: bool,
    },
    /// `par { ... }` (SPEC E.16): each statement of the block runs on a
    /// thread of its own, and the block ends when they all have.
    Par(Block),
    While {
        cond: Box<Cond>,
        bound: Option<Box<Expr>>,
        body: Block,
    },
    Loop(Block),
    Break(Option<Box<Expr>>),
    Continue,
    Return(Option<Box<Expr>>),
    Raise(Box<Expr>),
    /// `|a, b: Int32| a + b`, or `|x| -> Int32 { ... }` (SPEC F.9).
    Closure(Box<Closure>),
    Error,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Closure {
    pub params: Vec<ClosureParam>,
    pub ret: Option<Type>,
    pub body: Expr,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ClosureParam {
    pub name: Ident,
    pub ty: Option<Type>,
}

// ---- statements ------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stmt {
    pub kind: StmtKind,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssignOp {
    Set,
    Add,
    Sub,
    Mul,
    Div,
}

impl AssignOp {
    pub fn as_str(self) -> &'static str {
        match self {
            AssignOp::Set => "=",
            AssignOp::Add => "+=",
            AssignOp::Sub => "-=",
            AssignOp::Mul => "*=",
            AssignOp::Div => "/=",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum StmtKind {
    /// `let` (immutable) or `var` (mutable), with an optional `else` block.
    Let {
        mutable: bool,
        pat: Pat,
        ty: Option<Type>,
        value: Expr,
        else_: Option<Block>,
    },
    Assign {
        target: Expr,
        op: AssignOp,
        value: Expr,
    },
    Expr(Expr),
    Error,
}

// ---- patterns ----------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct Pat {
    pub kind: PatKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FieldPat {
    pub name: Ident,
    /// `None` for the shorthand `Reading { temp }`.
    pub pat: Option<Pat>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PatKind {
    Wild,
    /// `x`, `var x`, or a unit variant such as `None`; resolution decides.
    Ident {
        name: Ident,
        mutable: bool,
    },
    /// A literal: number, quantity, string, character or Boolean. Negative
    /// numbers are `Unary(Neg, Number)`.
    Literal(Expr),
    Range {
        lo: Expr,
        hi: Expr,
        inclusive: bool,
    },
    /// `.Variant`, `.Variant(p)`, `Some(p)`, `Mode.Fault(p)`. `dot` marks
    /// the leading-dot form, whose type comes from context.
    Variant {
        dot: bool,
        path: Vec<Ident>,
        name: Ident,
        args: Option<Vec<Pat>>,
    },
    Struct {
        path: Vec<Ident>,
        fields: Vec<FieldPat>,
        rest: bool,
    },
    Tuple(Vec<Pat>),
    Or(Vec<Pat>),
    Error,
}

// ---- items -----------------------------------------------------------------

/// One parsed file.
#[derive(Clone, Debug, PartialEq)]
pub struct File {
    pub imports: Vec<Import>,
    pub items: Vec<Item>,
}

/// `import a.b` or `import a.b.{C, D}`.
#[derive(Clone, Debug, PartialEq)]
pub struct Import {
    pub path: Vec<Ident>,
    /// The names in braces; empty for the plain form.
    pub names: Vec<Ident>,
    pub span: Span,
}

/// `@name` or `@name(args)`. Arguments are expressions, optionally named
/// with `=`: `@budget(stack = 8 KiB)`, `@derive(Copy, Eq)`.
#[derive(Clone, Debug, PartialEq)]
pub struct Attribute {
    pub name: Ident,
    pub args: Vec<Arg>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub attrs: Vec<Attribute>,
    pub is_pub: bool,
    pub kind: ItemKind,
    pub span: Span,
}

/// One of an item's parameters in `<...>`: a type parameter `T`, with
/// the traits it's bounded by (`T: Shape + Named`), or a constant parameter
/// `const N: Size` (`ty` is its type).
#[derive(Clone, Debug, PartialEq)]
pub struct GenericParam {
    pub name: Ident,
    pub ty: Option<Type>,
    pub bounds: Vec<TraitRef>,
}

/// A trait named as a bound, after `impl` or after `dyn`, with its type
/// arguments: `Convert<Celsius>` (SPEC F.14). `args` is empty for a trait
/// without parameters.
#[derive(Clone, Debug, PartialEq)]
pub struct TraitRef {
    pub name: Ident,
    pub args: Vec<Type>,
}

/// `T: Shape + Named` in a function's `where` clause, or `T.Output: Debug`
/// on an associated type.
#[derive(Clone, Debug, PartialEq)]
pub struct WherePred {
    pub param: Ident,
    /// `Output` in `T.Output: Debug`.
    pub assoc: Option<Ident>,
    pub bounds: Vec<TraitRef>,
}

impl GenericParam {
    pub fn is_const(&self) -> bool {
        self.ty.is_some()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FieldDef {
    pub is_pub: bool,
    pub name: Ident,
    pub ty: Type,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VariantDef {
    pub name: Ident,
    /// Positional payload types: `Implausible(Celsius)`.
    pub payload: Vec<Type>,
    /// `Nominal = 1`
    pub value: Option<Expr>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelfParam {
    /// `self`
    Value,
    /// `&self`
    Ref,
    /// `&var self`
    RefVar,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Param {
    pub name: Ident,
    pub ty: Type,
}

/// An entry in `uses`: `hw`, `block`, `block(50 us)`, `raise(SensorFault)`.
#[derive(Clone, Debug, PartialEq)]
pub struct Effect {
    pub name: Ident,
    pub args: Option<Vec<Expr>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FnDecl {
    /// `async fn`: calling it gives a future, which `.await` runs.
    pub is_async: bool,
    /// Declared in `extern "js" { }`: implemented in JavaScript, with an
    /// empty body here. Its attributes are the block's (`@js(module = ...)`).
    pub extern_js: bool,
    /// Declared in `extern "rt" { }`: implemented in the runtime, as
    /// `aether_rt_<name>`. Only standard modules may declare one (`net.tcp`).
    pub extern_rt: bool,
    pub name: Ident,
    /// Type parameters: `fn first<T>(...)`.
    pub generics: Vec<GenericParam>,
    pub self_param: Option<SelfParam>,
    pub params: Vec<Param>,
    pub ret: Option<Type>,
    pub effects: Vec<Effect>,
    /// `where T: Shape, U: Named`: bounds on its type parameters, or on
    /// its `extend` block's.
    pub where_: Vec<WherePred>,
    pub body: Block,
    /// Whether a body was written. Only a trait's methods (where it's the
    /// default, SPEC F.5) and `extern` functions may leave it out.
    pub has_body: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ItemKind {
    Const {
        name: Ident,
        ty: Option<Type>,
        value: Expr,
    },
    ComptimeAssert(Expr),
    TypeAlias {
        name: Ident,
        ty: Type,
    },
    /// `struct Pair<A, B> { ... }`: `generics` are the type parameters.
    Struct {
        name: Ident,
        generics: Vec<GenericParam>,
        fields: Vec<FieldDef>,
    },
    Enum {
        name: Ident,
        generics: Vec<GenericParam>,
        variants: Vec<VariantDef>,
    },
    Fn(FnDecl),
    System {
        name: Ident,
        members: Vec<SystemMember>,
    },
    Device {
        name: Ident,
        regs: Vec<Register>,
    },
    Board {
        name: Ident,
        members: Vec<BoardMember>,
    },
    Packet {
        name: Ident,
        fields: Vec<PacketField>,
    },
    /// `extend Type { fn ... }`; the items are functions. For a generic
    /// type, `extend Pair<A, B> { ... }` names its type parameters for the
    /// block: `generics`.
    /// `extend Type { ... }`, or `impl Trait for Type { ... }` with
    /// `trait_` set: methods added to a struct or enum.
    Extend {
        ty: Ident,
        generics: Vec<GenericParam>,
        items: Vec<Item>,
        trait_: Option<Ident>,
        /// `Celsius` in `impl Convert<Celsius> for Reading`.
        trait_args: Vec<Type>,
    },
    /// `trait Shape { fn area(&self) -> Int32 }`: method signatures, whose
    /// bodies are empty blocks.
    /// `trait Convert<T> { ... }` has `generics` (SPEC F.14).
    Trait {
        name: Ident,
        generics: Vec<GenericParam>,
        items: Vec<Item>,
    },
    /// `type Output` in a trait: a type each implementation names with
    /// `type Output = Celsius`, a `TypeAlias` in the `impl` block. It can
    /// have bounds the named type must meet (`type Output: Debug`) and a
    /// default for blocks that don't name it (`type Output = Int32`).
    AssocType {
        name: Ident,
        bounds: Vec<TraitRef>,
        default: Option<Type>,
    },
    /// An item that was skipped: not parsed yet, or broken beyond recovery.
    Error,
}

/// A register or field access mode (SPEC 3.8).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Read,
    Write,
    ReadWrite,
    WriteOnly,
}

impl Access {
    pub fn from_word(word: &str) -> Option<Access> {
        Some(match word {
            "read" => Access::Read,
            "write" => Access::Write,
            "read_write" => Access::ReadWrite,
            "write_only" => Access::WriteOnly,
            _ => return None,
        })
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Access::Read => "read",
            Access::Write => "write",
            Access::ReadWrite => "read_write",
            Access::WriteOnly => "write_only",
        }
    }
}

/// `reg SR @ 0x00: UInt32 read { field eoc: Bool @ 1 }`
#[derive(Clone, Debug, PartialEq)]
pub struct Register {
    pub name: Ident,
    pub offset: Expr,
    pub ty: Type,
    pub access: Access,
    pub fields: Vec<RegField>,
    pub span: Span,
}

/// `field sq1: UInt8 range 0..19 @ 0..5`
#[derive(Clone, Debug, PartialEq)]
pub struct RegField {
    pub name: Ident,
    pub ty: Type,
    /// A bit number, or a `Range` expression for several bits.
    pub bits: Expr,
    /// When absent, the field has its register's access.
    pub access: Option<Access>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum BoardMember {
    /// `adc1: Adc @ 0x4001_2000`; the address is optional on simulated boards.
    Peripheral {
        name: Ident,
        ty: Type,
        address: Option<Expr>,
    },
    /// `clock = 84 MHz`
    Setting { name: Ident, value: Expr },
}

/// `temp: Celsius as Int16 per 0.01 degC`
#[derive(Clone, Debug, PartialEq)]
pub struct PacketField {
    pub name: Ident,
    pub ty: Type,
    pub wire: Option<Type>,
    pub per: Option<Expr>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SystemMember {
    /// `board = SimSat.take()`
    Board {
        value: Expr,
        span: Span,
    },
    /// `channel readings: Channel<Reading, capacity = 16, overflow = drop_oldest>`
    Channel {
        name: Ident,
        ty: Type,
        span: Span,
    },
    /// `pool frame_pool: Pool<TelemetryFrame, 32>`
    Pool {
        name: Ident,
        ty: Type,
        span: Span,
    },
    /// `heap main: Heap<limit = 64 MiB, exhausted = raise>`; `heap` is a
    /// keyword only here.
    Heap {
        name: Ident,
        ty: Type,
        span: Span,
    },
    /// `executor cores: ThreadPerCore<cores = all>`; `executor` is a
    /// keyword only here (SPEC E.20).
    Executor {
        name: Ident,
        ty: Type,
        span: Span,
    },
    Task(Box<TaskDecl>),
}

/// When a task runs.
#[derive(Clone, Debug, PartialEq)]
pub enum Release {
    /// `every 100 ms`
    Every(Expr),
    /// `on to_health.rx min_interval 100 ms`
    On { source: Vec<Ident>, min_interval: Expr },
    /// `async task`: started once, when the system starts, and run until
    /// its body ends, waiting with `.await`.
    Async,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaultPolicy {
    Restart,
    Ignore,
}

/// `owns adc = board.adc1`
#[derive(Clone, Debug, PartialEq)]
pub struct Owns {
    pub name: Ident,
    pub value: Expr,
}

/// `state window: Ring<Reading, 10> = Ring.new()`
#[derive(Clone, Debug, PartialEq)]
pub struct StateDecl {
    pub name: Ident,
    pub ty: Type,
    pub value: Expr,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TaskDecl {
    pub attrs: Vec<Attribute>,
    pub name: Ident,
    pub release: Release,
    pub deadline: Option<Expr>,
    pub priority: Option<Expr>,
    pub owns: Vec<Owns>,
    pub state: Vec<StateDecl>,
    pub on_fault: Option<FaultPolicy>,
    pub body: Block,
    pub span: Span,
}
