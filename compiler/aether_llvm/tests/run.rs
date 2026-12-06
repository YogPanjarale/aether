//! Compiles programs with the LLVM backend and runs them in LLVM's JIT.
//!
//! The runtime functions compiled code calls are stand-ins here: they
//! record each raise and each returned pool slot for the test to check.

use std::cell::RefCell;

use aether_air::backend::{self, OptLevel, Request, Target};
use aether_llvm::inkwell::OptimizationLevel;
use aether_llvm::inkwell::context::Context;
use aether_llvm::inkwell::execution_engine::ExecutionEngine;
use aether_llvm::{FAULT_ARITHMETIC, FAULT_CONTRACT, LlvmBackend};
use aether_resolve::MemoryFs;
use aether_syntax::SourceFile;

const BASICS: &str = include_str!("programs/basics.ae");

thread_local! {
    static RAISED: RefCell<Vec<(u32, Vec<u8>)>> = const { RefCell::new(Vec::new()) };
    static DROPPED: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

extern "C" fn rt_raise(kind: u32, _variant: u32, value: *const u8, size: u64) {
    let bytes = if value.is_null() {
        Vec::new()
    } else {
        unsafe { std::slice::from_raw_parts(value, size as usize) }.to_vec()
    };
    RAISED.with(|r| r.borrow_mut().push((kind, bytes)));
}

extern "C" fn rt_owned_drop(slot: *mut u8) {
    DROPPED.with(|d| d.borrow_mut().push(slot as usize));
}

/// The cycle count compiled code adds to (`aether_rt_cycles`). Tests run
/// in parallel, so it only ever grows here; no test reads it.
static CYCLES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A loop iteration: never stops the activation here.
extern "C" fn rt_tick() -> u8 {
    0
}

extern "C" fn rt_missing() {
    panic!("a test called a runtime function the JIT tests don't have");
}

/// What was raised and dropped since the last call.
fn raised() -> Vec<(u32, Vec<u8>)> {
    RAISED.with(|r| std::mem::take(&mut *r.borrow_mut()))
}

fn dropped() -> Vec<usize> {
    DROPPED.with(|d| std::mem::take(&mut *d.borrow_mut()))
}

fn air(src: &str) -> aether_air::Module {
    let fs = MemoryFs::default();
    let (program, res, diags) = aether_resolve::check(SourceFile::new("main.ae", src.to_string()), &fs);
    assert!(diags.is_empty(), "{diags:#?}");
    let res = res.unwrap();
    let (types, errors) = aether_types::analyse(&program, &res);
    assert!(errors.is_empty(), "{errors:#?}");
    let errors = aether_analysis::check(&program, &res, &types);
    assert!(errors.is_empty(), "{errors:#?}");
    aether_air::lower(&program, &res, &types)
}

struct Jit {
    ee: ExecutionEngine<'static>,
    air: aether_air::Module,
}

impl Jit {
    fn new(src: &str) -> Jit {
        let air = air(src);
        assert_eq!(aether_air::validate::module(&air), Vec::<String>::new());
        let context: &'static Context = Box::leak(Box::new(Context::create()));
        let machine = aether_llvm::machine(Target::SimSat, OptLevel::Debug).unwrap();
        let module = aether_llvm::codegen(context, &air, &machine, "main").unwrap();
        let ee = module
            .create_jit_execution_engine(OptimizationLevel::None)
            .unwrap();
        if let Some(f) = module.get_function(aether_llvm::RT_RAISE) {
            ee.add_global_mapping(&f, rt_raise as *const () as usize);
        }
        if let Some(f) = module.get_function(aether_llvm::RT_OWNED_DROP) {
            ee.add_global_mapping(&f, rt_owned_drop as *const () as usize);
        }
        if let Some(f) = module.get_function(aether_llvm::RT_TICK) {
            ee.add_global_mapping(&f, rt_tick as *const () as usize);
        }
        if let Some(g) = module.get_global(aether_llvm::RT_CYCLES) {
            ee.add_global_mapping(&g, CYCLES.as_ptr() as usize);
        }
        // The rest of the runtime isn't here; no test calls it.
        for (name, _) in aether_llvm::RUNTIME {
            if let Some(f) = module.get_function(name)
                && *name != aether_llvm::RT_RAISE
                && *name != aether_llvm::RT_OWNED_DROP
                && *name != aether_llvm::RT_TICK
            {
                ee.add_global_mapping(&f, rt_missing as *const () as usize);
            }
        }
        Jit { ee, air }
    }

    /// A compiled function, by its name after `main.`.
    fn f(&self, name: &str) -> usize {
        self.ee
            .get_function_address(&format!("main.{name}"))
            .unwrap_or_else(|e| panic!("no `{name}`: {e:?}"))
    }

    fn adt(&self, name: &str) -> u32 {
        self.air
            .adts
            .iter()
            .position(|a| a.name == format!("main.{name}"))
            .unwrap() as u32
    }
}

macro_rules! call {
    ($jit:expr, $name:literal, fn($($t:ty),*) -> $r:ty, $($a:expr),*) => {{
        #[allow(unused_unsafe)]
        let f: unsafe extern "C" fn(*mut $r, $($t),*) -> bool =
            unsafe { std::mem::transmute($jit.f($name)) };
        let mut out = std::mem::MaybeUninit::<$r>::zeroed();
        let raised = unsafe { f(out.as_mut_ptr(), $($a),*) };
        if raised { Err(raised_kinds()) } else { Ok(unsafe { out.assume_init() }) }
    }};
}

fn raised_kinds() -> Vec<u32> {
    raised().into_iter().map(|(k, _)| k).collect()
}

fn basics() -> Jit {
    Jit::new(BASICS)
}

#[test]
fn integer_arithmetic_is_checked() {
    let j = basics();
    assert_eq!(call!(j, "add", fn(i32, i32) -> i32, 2, 3), Ok(5));
    assert_eq!(
        call!(j, "add", fn(i32, i32) -> i32, i32::MAX, 1),
        Err(vec![FAULT_ARITHMETIC])
    );
    assert_eq!(call!(j, "add", fn(i32, i32) -> i32, -5, -7), Ok(-12));
    assert_eq!(call!(j, "div", fn(i32, i32) -> i32, -7, 2), Ok(-3));
    assert_eq!(
        call!(j, "div", fn(i32, i32) -> i32, 7, 0),
        Err(vec![FAULT_ARITHMETIC])
    );
    assert_eq!(
        call!(j, "div", fn(i32, i32) -> i32, i32::MIN, -1),
        Err(vec![FAULT_ARITHMETIC])
    );
    assert_eq!(call!(j, "rem", fn(u8, u8) -> u8, 200, 7), Ok(4));
    assert_eq!(
        call!(j, "rem", fn(u8, u8) -> u8, 1, 0),
        Err(vec![FAULT_ARITHMETIC])
    );
    assert_eq!(call!(j, "shl", fn(u8, u8) -> u8, 3, 7), Ok(128));
    assert_eq!(
        call!(j, "shl", fn(u8, u8) -> u8, 3, 8),
        Err(vec![FAULT_ARITHMETIC])
    );
    assert_eq!(call!(j, "neg", fn(i8) -> i8, 5), Ok(-5));
    assert_eq!(
        call!(j, "neg", fn(i8) -> i8, i8::MIN),
        Err(vec![FAULT_ARITHMETIC])
    );
}

#[test]
fn floats_conversions_and_bools() {
    let j = basics();
    assert_eq!(call!(j, "avg", fn(f32, f32) -> f32, 1.0, 4.0), Ok(2.5));
    assert_eq!(call!(j, "widen", fn(u8) -> u32, 250), Ok(250));
    assert_eq!(call!(j, "to_float", fn(i32) -> f64, -3), Ok(-3.0));
    // Rounding is half away from zero, and saturates.
    assert_eq!(call!(j, "rounded", fn(f32) -> i32, 2.5), Ok(3));
    assert_eq!(call!(j, "rounded", fn(f32) -> i32, -2.5), Ok(-3));
    assert_eq!(call!(j, "rounded", fn(f32) -> i32, 1e10), Ok(i32::MAX));
    assert_eq!(call!(j, "floored", fn(f64) -> i32, -0.5), Ok(-1));
    assert_eq!(call!(j, "both", fn(bool, bool) -> bool, true, false), Ok(true));
    assert_eq!(call!(j, "both", fn(bool, bool) -> bool, true, true), Ok(false));
}

#[test]
fn control_flow() {
    let j = basics();
    let classify = |n| call!(j, "classify", fn(i32) -> u8, n).unwrap();
    assert_eq!([0, 1, 2, 5, 9, -4, 10].map(classify), [0, 1, 1, 2, 2, 3, 4]);
    assert_eq!(call!(j, "count_up", fn(u32) -> u32, 42), Ok(42));
    // The bound ends the loop first.
    assert_eq!(call!(j, "count_up", fn(u32) -> u32, 500), Ok(999));
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
struct Point {
    x: i32,
    y: i32,
}

/// `Shape`: a `u8` tag, then the largest payload `(Int32, Int32)`.
#[repr(C)]
#[derive(Clone, Copy)]
struct Shape {
    tag: u8,
    a: i32,
    b: i32,
}

#[repr(C)]
#[derive(Debug, PartialEq)]
struct Opt<T> {
    tag: u8,
    value: T,
}

#[repr(C)]
struct Slice {
    ptr: *const i32,
    len: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Str {
    ptr: *const u8,
    len: u64,
}

impl Str {
    fn new(s: &'static str) -> Str {
        Str {
            ptr: s.as_ptr(),
            len: s.len() as u64,
        }
    }
}

#[test]
fn records_enums_arrays_and_slices() {
    let j = basics();
    let mut p = Point { x: 1, y: 2 };
    assert_eq!(
        call!(j, "swap", fn(*mut Point) -> Point, &mut p),
        Ok(Point { x: 2, y: 1 })
    );
    let mut s = Shape { tag: 2, a: 6, b: 7 };
    assert_eq!(call!(j, "area", fn(*mut Shape) -> i32, &mut s), Ok(42));
    let mut s = Shape { tag: 1, a: 9, b: 0 };
    assert_eq!(call!(j, "area", fn(*mut Shape) -> i32, &mut s), Ok(9));
    // `Mode.Nominal = 5` is stored as 5.
    let mut m = 5u8;
    assert_eq!(call!(j, "mode_index", fn(*mut u8) -> u8, &mut m), Ok(20));

    let mut xs = [1, 2, 3, 4];
    assert_eq!(call!(j, "sum", fn(*mut [i32; 4]) -> i32, &mut xs), Ok(10));
    let mut sl = Slice {
        ptr: xs.as_ptr(),
        len: 3,
    };
    assert_eq!(call!(j, "sum_slice", fn(*mut Slice) -> i32, &mut sl), Ok(6));
    assert_eq!(call!(j, "at", fn(*mut [i32; 4], u64) -> i32, &mut xs, 3), Ok(4));
    assert_eq!(
        call!(j, "at", fn(*mut [i32; 4], u64) -> i32, &mut xs, 4),
        Err(vec![FAULT_CONTRACT])
    );

    let r = call!(j, "find", fn(*const [i32; 4], i32) -> Opt<u64>, &xs, 3).unwrap();
    assert_eq!((r.tag, r.value), (1, 2));
    assert_eq!(
        call!(j, "find", fn(*const [i32; 4], i32) -> Opt<u64>, &xs, 7)
            .unwrap()
            .tag,
        0
    );
    assert_eq!(
        call!(j, "maybe", fn(i32) -> Opt<i32>, 5),
        Ok(Opt { tag: 1, value: 5 })
    );
    assert_eq!(call!(j, "maybe", fn(i32) -> Opt<i32>, -5).map(|o| o.tag), Ok(0));
    #[repr(C)]
    #[derive(Debug, PartialEq)]
    struct Pair(i32, bool);
    assert_eq!(call!(j, "pair", fn(i32) -> Pair, 3), Ok(Pair(3, true)));
}

#[test]
fn equality_compares_field_by_field() {
    let j = basics();
    let (mut a, mut b) = (Point { x: 1, y: 2 }, Point { x: 1, y: 2 });
    assert_eq!(
        call!(j, "same", fn(*mut Point, *mut Point) -> bool, &mut a, &mut b),
        Ok(true)
    );
    b.y = 3;
    assert_eq!(
        call!(j, "same", fn(*mut Point, *mut Point) -> bool, &mut a, &mut b),
        Ok(false)
    );
    // Same variant, same payload; the unused payload bytes don't count.
    let mut s = Shape { tag: 1, a: 4, b: 100 };
    let mut t = Shape { tag: 1, a: 4, b: -7 };
    let same_shape = |s: &mut Shape, t: &mut Shape| {
        call!(j, "same_shape", fn(*mut Shape, *mut Shape) -> bool, s, t).unwrap()
    };
    assert!(same_shape(&mut s, &mut t));
    t.a = 5;
    assert!(!same_shape(&mut s, &mut t));
    t = Shape { tag: 0, a: 4, b: 100 };
    assert!(!same_shape(&mut s, &mut t));
    let same_text = |a: &'static str, b: &'static str| {
        let (mut a, mut b) = (Str::new(a), Str::new(b));
        call!(j, "same_text", fn(*mut Str, *mut Str) -> bool, &mut a, &mut b).unwrap()
    };
    assert!(same_text("obc", "obc"));
    assert!(!same_text("obc", "obd"));
    assert!(!same_text("obc", "ob"));
}

#[test]
fn raising_records_the_fault_and_leaves_every_caller() {
    let j = basics();
    let oops = j.adt("Oops");
    assert_eq!(call!(j, "check", fn(u16) -> u16, 7), Ok(7));
    let f: unsafe extern "C" fn(*mut u16, u16) -> bool = unsafe { std::mem::transmute(j.f("checked_twice")) };
    let mut out = 0;
    assert!(!unsafe { f(&mut out, 50) });
    assert_eq!(out, 101);
    // The second call raises `Oops.Bad(101)`: tag 0, a padding byte, then
    // the `UInt16`.
    assert!(unsafe { f(&mut out, 100) });
    let r = raised();
    assert_eq!(r.len(), 1);
    let (kind, bytes) = &r[0];
    assert_eq!(
        (*kind, bytes.len(), bytes[0], &bytes[2..]),
        (oops, 4, 0, &[101, 0][..])
    );
}

#[repr(C)]
struct Buf {
    data: [u8; 4],
    len: u64,
}

#[test]
fn owned_values_are_dropped_on_every_way_out() {
    let j = basics();
    dropped();
    let mut a = Buf { data: [0; 4], len: 3 };
    let mut b = Buf { data: [0; 4], len: 4 };
    let (pa, pb) = (&mut a as *mut Buf, &mut b as *mut Buf);
    assert_eq!(call!(j, "keep", fn(*mut Buf, bool) -> u64, pa, false), Ok(3));
    assert_eq!(dropped(), [pa as usize]);
    // Raising drops it too.
    assert_eq!(
        call!(j, "keep", fn(*mut Buf, bool) -> u64, pa, true),
        Err(vec![j.adt("Oops")])
    );
    assert_eq!(dropped(), [pa as usize]);
    // `first` returns `a` and drops `b`.
    assert_eq!(
        call!(j, "first", fn(*mut Buf, *mut Buf) -> *mut Buf, pa, pb),
        Ok(pa)
    );
    assert_eq!(dropped(), [pb as usize]);
    // A pattern that moves the slot out of the `Option` drops it with the
    // binding.
    let mut some = Opt { tag: 1, value: pa };
    assert_eq!(call!(j, "pick", fn(*mut Opt<*mut Buf>) -> u64, &mut some), Ok(3));
    assert_eq!(dropped(), [pa as usize]);
    let mut none = Opt {
        tag: 0,
        value: std::ptr::null_mut::<Buf>(),
    };
    assert_eq!(call!(j, "pick", fn(*mut Opt<*mut Buf>) -> u64, &mut none), Ok(0));
    assert_eq!(dropped(), Vec::<usize>::new());
}

#[test]
fn the_backend_writes_object_files() {
    let module = air(BASICS);
    let dir = std::env::temp_dir().join(format!("aether-llvm-{}", std::process::id()));
    for opt in [OptLevel::Debug, OptLevel::Release] {
        let request = Request {
            module: &module,
            name: "basics",
            target: Target::SimSat,
            opt,
            out_dir: &dir,
            link: false,
        };
        let out = backend::build(&mut LlvmBackend, &request).unwrap();
        assert_eq!(out.objects, [dir.join("basics.o")]);
        let bytes = std::fs::read(&out.objects[0]).unwrap();
        assert_eq!(&bytes[..4], b"\x7fELF");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

const COLLECTIONS: &str = include_str!("programs/collections.ae");

#[test]
fn vec_and_ring_operations_compile_inline() {
    let j = Jit::new(COLLECTIONS);
    // Pushes 0..n into a `Vec<U16, 4>`; the result is the length and the
    // first value that didn't fit, or 99.
    assert_eq!(call!(j, "fill", fn(u16) -> (u64, u16), 3), Ok((3, 99)));
    assert_eq!(call!(j, "fill", fn(u16) -> (u64, u16), 6), Ok((4, 4)));
    // `get` past the end is `None`, given as 0 here.
    assert_eq!(call!(j, "nth", fn(u64) -> u16, 1), Ok(11));
    assert_eq!(call!(j, "nth", fn(u64) -> u16, 7), Ok(0));
    // A `Ring<U16, 3>` keeps the newest three, oldest first.
    assert_eq!(call!(j, "ring_sum", fn(u16) -> u32, 2), Ok(1));
    assert_eq!(call!(j, "ring_sum", fn(u16) -> u32, 5), Ok(2 + 3 + 4));
    assert_eq!(call!(j, "ring_first", fn(u16) -> u16, 5), Ok(2));
    assert_eq!(raised(), Vec::new());
}

#[test]
fn a_program_with_systems_gets_tables_and_a_main() {
    let module = air(
        "@profile(realtime)\nsystem S {\n task t every 10 ms {\n  let n = clock.now()\n  let _ = n\n }\n}",
    );
    let context = Context::create();
    let machine = aether_llvm::machine(Target::SimSat, OptLevel::Debug).unwrap();
    let m = aether_llvm::codegen(&context, &module, &machine, "main").unwrap();
    assert!(m.get_function("main").is_some());
    assert!(m.get_global("aether_program").is_some());
    assert!(m.get_function("aether_rt_clock_now").is_some());
}

const MORE: &str = include_str!("programs/more.ae");

#[test]
fn every_owned_value_is_dropped_once() {
    let j = Jit::new(MORE);
    dropped();
    let mut a = Buf {
        data: [9, 0, 0, 0],
        len: 3,
    };
    let mut b = Buf { data: [0; 4], len: 4 };
    let (pa, pb) = (&mut a as *mut Buf, &mut b as *mut Buf);
    // A callee's raise drops the caller's slot.
    assert_eq!(call!(j, "hold", fn(*mut Buf, u16) -> u16, pa, 5), Ok(5));
    assert_eq!(dropped(), [pa as usize]);
    assert_eq!(
        call!(j, "hold", fn(*mut Buf, u16) -> u16, pa, 500),
        Err(vec![j.adt("Oops")])
    );
    assert_eq!(dropped(), [pa as usize]);
    // A partial move: `a` is returned, and `b` dropped with the rest.
    let mut two = [pa, pb];
    assert_eq!(
        call!(j, "take_a", fn(*mut [*mut Buf; 2]) -> *mut Buf, &mut two),
        Ok(pa)
    );
    assert_eq!(dropped(), [pb as usize]);
    // Options, arrays and enums holding slots.
    let mut some = Opt { tag: 1, value: pa };
    let f: unsafe extern "C" fn(*mut Opt<*mut Buf>) -> bool = unsafe { std::mem::transmute(j.f("ignore")) };
    assert!(!unsafe { f(&mut some) });
    assert_eq!(dropped(), [pa as usize]);
    let mut none = Opt { tag: 0, value: pa };
    assert!(!unsafe { f(&mut none) });
    assert_eq!(dropped(), Vec::<usize>::new());
    let f: unsafe extern "C" fn(*mut [*mut Buf; 2]) -> bool =
        unsafe { std::mem::transmute(j.f("ignore_all")) };
    let mut both = [pa, pb];
    assert!(!unsafe { f(&mut both) });
    assert_eq!(dropped(), [pa as usize, pb as usize]);
    // `Msg.Data` is variant 0 and `Msg.Empty` variant 1.
    let f: unsafe extern "C" fn(*mut Opt<*mut Buf>) -> bool =
        unsafe { std::mem::transmute(j.f("ignore_msg")) };
    let mut data = Opt { tag: 0, value: pb };
    assert!(!unsafe { f(&mut data) });
    assert_eq!(dropped(), [pb as usize]);
    let mut empty = Opt { tag: 1, value: pb };
    assert!(!unsafe { f(&mut empty) });
    assert_eq!(dropped(), Vec::<usize>::new());
    let mut data = Opt { tag: 0, value: pa };
    assert_eq!(
        call!(j, "size_of_msg", fn(*mut Opt<*mut Buf>) -> u64, &mut data),
        Ok(3)
    );
    assert_eq!(dropped(), [pa as usize]);
}

#[test]
fn references_patterns_and_loops() {
    let j = Jit::new(MORE);
    let mut p = Point { x: 1, y: 2 };
    assert_eq!(
        call!(j, "bumped", fn(*mut Point) -> Point, &mut p),
        Ok(Point { x: 2, y: 4 })
    );
    let b = Buf {
        data: [9, 0, 0, 0],
        len: 3,
    };
    assert_eq!(call!(j, "first_byte", fn(*const Buf) -> u8, &b), Ok(9));
    let opt = |v: Option<i32>| match v {
        Some(v) => Opt { tag: 1, value: v },
        None => Opt { tag: 0, value: 0 },
    };
    assert_eq!(
        call!(j, "or_zero", fn(*mut Opt<i32>) -> i32, &mut opt(Some(4))),
        Ok(4)
    );
    assert_eq!(
        call!(j, "or_zero", fn(*mut Opt<i32>) -> i32, &mut opt(None)),
        Ok(0)
    );
    assert_eq!(
        call!(j, "plus_one", fn(*mut Opt<i32>) -> Opt<i32>, &mut opt(Some(4))),
        Ok(opt(Some(5)))
    );
    assert_eq!(
        call!(j, "plus_one", fn(*mut Opt<i32>) -> Opt<i32>, &mut opt(None)).map(|o| o.tag),
        Ok(0)
    );
    assert_eq!(
        call!(j, "countdown", fn(*mut Opt<i32>) -> i32, &mut opt(Some(3))),
        Ok(4)
    );
    assert_eq!(
        call!(j, "countdown", fn(*mut Opt<i32>) -> i32, &mut opt(None)),
        Ok(0)
    );
    let xs: [u8; 8] = [1, 2, 3, 4, 5, 6, 7, 8];
    let middle = |lo, hi| call!(j, "middle", fn(*const [u8; 8], u64, u64) -> u8, &xs, lo, hi);
    assert_eq!(middle(2, 5), Ok(3 + 4 + 5));
    assert_eq!(middle(4, 4), Ok(0));
    assert_eq!(middle(5, 2), Err(vec![FAULT_CONTRACT]));
    assert_eq!(middle(0, 9), Err(vec![FAULT_CONTRACT]));
}

#[test]
fn durations_strings_and_conversions() {
    let j = Jit::new(MORE);
    // Durations are nanoseconds.
    assert_eq!(call!(j, "ms", fn(i64) -> f32, 1_500_000), Ok(1.5));
    assert_eq!(call!(j, "twice", fn(i64) -> i64, 3), Ok(6));
    // `d * 2` scales by a float and rounds; a result outside `Int64`, or
    // not a number, raises like integer overflow.
    assert_eq!(
        call!(j, "twice", fn(i64) -> i64, i64::MAX),
        Err(vec![FAULT_ARITHMETIC])
    );
    assert_eq!(
        call!(j, "twice", fn(i64) -> i64, i64::MIN),
        Err(vec![FAULT_ARITHMETIC])
    );
    assert_eq!(call!(j, "twice", fn(i64) -> i64, 1 << 61), Ok(1 << 62));
    assert_eq!(call!(j, "scaled", fn(i64) -> i64, 1_000_000), Ok(1_500_000));
    assert_eq!(call!(j, "per", fn(i64, f32) -> i64, 1_000, 4.0), Ok(250));
    assert_eq!(
        call!(j, "per", fn(i64, f32) -> i64, 1_000, 0.0),
        Err(vec![FAULT_ARITHMETIC])
    );
    assert_eq!(
        call!(j, "per", fn(i64, f32) -> i64, 0, 0.0),
        Err(vec![FAULT_ARITHMETIC])
    );
    assert_eq!(call!(j, "zeros", fn() -> [u8; 8],), Ok([7; 8]));
    let s = call!(j, "name", fn() -> Str,).unwrap();
    assert_eq!(
        unsafe { std::slice::from_raw_parts(s.ptr, s.len as usize) },
        b"obc"
    );
    assert_eq!(call!(j, "letter", fn(u32) -> bool, 'x' as u32), Ok(true));
    assert_eq!(call!(j, "letter", fn(u32) -> bool, 'y' as u32), Ok(false));
    let fit = |n| call!(j, "fit", fn(i32) -> u8, n).unwrap();
    assert_eq!([300, -5, 17].map(fit), [255, 0, 17]);
}

/// Every program the tests, the guide and the demo have that passes
/// `check` compiles to valid LLVM IR.
#[test]
fn every_checked_program_compiles() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let mut files = vec![format!("{root}/examples/obc/src/main.ae")];
    let mut dirs = vec![std::path::PathBuf::from(format!("{root}/tests/ui"))];
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                if p.file_name().unwrap() != "auxiliary" {
                    dirs.push(p);
                }
            } else if p.extension().is_some_and(|x| x == "ae") {
                files.push(p.to_string_lossy().into_owned());
            }
        }
    }
    files.sort();
    let mut compiled = 0;
    for path in &files {
        let src = std::fs::read_to_string(path).unwrap();
        let (program, res, diags) =
            aether_resolve::check(SourceFile::new(path, src), &aether_resolve::RealFs);
        let Some(res) = res.filter(|_| diags.is_empty()) else {
            continue;
        };
        let (types, errors) = aether_types::analyse(&program, &res);
        if !errors.is_empty() || !aether_analysis::check(&program, &res, &types).is_empty() {
            continue;
        }
        let module = aether_air::lower(&program, &res, &types);
        let context = Context::create();
        let machine = aether_llvm::machine(Target::SimSat, OptLevel::Debug).unwrap();
        if let Err(e) = aether_llvm::codegen(&context, &module, &machine, "main") {
            panic!("{path}: {}", e.message);
        }
        compiled += 1;
    }
    // The demo and the programs in tests/ui that pass `check`.
    assert!(compiled >= 10, "only {compiled} programs compiled");
}

/// Stack use: a frame holds its locals, and a caller's stack includes the
/// deepest of its callees plus the return address.
#[test]
fn stacks_follow_the_deepest_call_path() {
    let module = air("fn leaf(i: Size) -> UInt8 {
    var buf: [UInt8; 256] = [0; 256]
    buf[i] = 1
    buf[0]
}

fn small() -> UInt8 { 1 }

fn caller(i: Size) -> UInt8 {
    let a = small()
    let b = leaf(i)
    a + b
}

fn top(i: Size) -> UInt8 {
    caller(i)
}
");
    let find = |stacks: &[(aether_air::FnId, u64)], name: &str| {
        let i = module
            .functions
            .iter()
            .position(|f| f.name == format!("main.{name}"))
            .unwrap();
        stacks.iter().find(|(f, _)| f.0 as usize == i).unwrap().1
    };
    for opt in [OptLevel::Debug, OptLevel::Release] {
        let (stacks, _) = aether_llvm::stack_sizes(&module, opt).unwrap();
        let (leaf, small, caller, top) = (
            find(&stacks, "leaf"),
            find(&stacks, "small"),
            find(&stacks, "caller"),
            find(&stacks, "top"),
        );
        assert!(leaf >= 256, "{opt:?}: leaf {leaf}");
        assert!(small < 64, "{opt:?}: small {small}");
        if opt == OptLevel::Debug {
            // Without inlining, each level adds its frame and a return address.
            assert!(caller >= leaf + 8, "caller {caller}, leaf {leaf}");
            assert!(top >= caller + 8, "top {top}, caller {caller}");
        } else {
            assert!(top >= leaf, "top {top}, leaf {leaf}");
        }
        println!("{opt:?}: leaf {leaf}, small {small}, caller {caller}, top {top}");
    }
}

#[test]
fn a_field_moved_out_leaves_the_rest_usable() {
    let j = Jit::new(MORE);
    dropped();
    let mut bufs: Vec<Buf> = (0..5).map(|i| Buf { data: [0; 4], len: i }).collect();
    let p: Vec<*mut Buf> = bufs.iter_mut().map(|b| b as *mut Buf).collect();
    let addr = |i: usize| p[i] as usize;
    // Moved on one path: each slot is dropped once either way, and `b` is
    // still there to read.
    for pick in [true, false] {
        let mut two = [p[0], p[1]];
        assert_eq!(
            call!(
                j,
                "branch_move",
                fn(*mut [*mut Buf; 2], bool) -> u64,
                &mut two,
                pick
            ),
            Ok(1)
        );
        assert_eq!(dropped(), [addr(0), addr(1)], "pick {pick}");
    }
    // A nested field: the others go at the end.
    let mut nest = [p[0], p[1], p[2]];
    assert_eq!(
        call!(j, "nested", fn(*mut [*mut Buf; 3]) -> *mut Buf, &mut nest),
        Ok(p[1])
    );
    let mut d = dropped();
    d.sort();
    assert_eq!(d, [addr(0), addr(2)]);
    // Replacing the whole value drops what was left of the old one.
    let (mut t, mut u) = ([p[0], p[1]], [p[2], p[3]]);
    assert_eq!(
        call!(
            j,
            "reassign",
            fn(*mut [*mut Buf; 2], *mut [*mut Buf; 2]) -> u64,
            &mut t,
            &mut u
        ),
        Ok(0)
    );
    assert_eq!(dropped(), [addr(1), addr(0), addr(2), addr(3)]);
    // Out and back in a loop: nothing dropped until the end.
    for n in [0, 3] {
        let mut two = [p[4], p[1]];
        assert_eq!(
            call!(j, "looped", fn(*mut [*mut Buf; 2], u8) -> u64, &mut two, n),
            Ok(4)
        );
        assert_eq!(dropped(), [addr(4), addr(1)], "n {n}");
    }
}
