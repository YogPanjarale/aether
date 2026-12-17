//! Lowering into AIR, the validator and the backend interface.

use aether_air::backend::{self, Backend, OptLevel, Output, Request, Target};
use aether_air::*;
use aether_resolve::{FileSystem, MemoryFs, RealFs};
use aether_syntax::SourceFile;

/// Checks a program fully, lowers it and validates the result.
fn lower_with(name: &str, src: String, fs: &dyn FileSystem) -> Module {
    let (program, res, diags) = aether_resolve::check(SourceFile::new(name, src), fs);
    assert!(diags.is_empty(), "{diags:#?}");
    let res = res.unwrap();
    let (types, errors) = aether_types::analyse(&program, &res);
    assert!(errors.is_empty(), "{errors:#?}");
    let errors = aether_analysis::check(&program, &res, &types);
    assert!(errors.is_empty(), "{errors:#?}");
    let module = lower(&program, &res, &types);
    let problems = validate::module(&module);
    assert!(problems.is_empty(), "{problems:#?}");
    module
}

fn air(src: &str) -> Module {
    lower_with("main.ae", src.to_string(), &MemoryFs::default())
}

fn function<'m>(m: &'m Module, name: &str) -> &'m Function {
    m.functions
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no `{name}`"))
}

fn asserts(f: &Function, fault: RuntimeFault) -> usize {
    f.blocks
        .iter()
        .filter(|b| matches!(&b.term, Terminator::Assert { fault: x, .. } if *x == fault))
        .count()
}

/// `BLESS=1` rewrites the recorded AIR of the demo.
#[test]
fn the_demo_lowers_to_its_recorded_air() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let path = format!("{root}/examples/obc/src/main.ae");
    let src = std::fs::read_to_string(&path).unwrap();
    let module = lower_with(&path, src, &RealFs);
    let text = dump::module(&module);
    let expected = format!("{}/tests/obc.air", env!("CARGO_MANIFEST_DIR"));
    if std::env::var_os("BLESS").is_some_and(|v| v != "0") {
        std::fs::write(&expected, &text).unwrap();
    }
    let recorded = std::fs::read_to_string(&expected).unwrap_or_default();
    assert!(
        text == recorded,
        "the demo's AIR changed; run with BLESS=1 and review the diff of {expected}"
    );
    // Five tasks, each with setup, init and body.
    assert_eq!(module.systems[0].tasks.len(), 5);
    assert_eq!(
        module
            .functions
            .iter()
            .filter(|f| f.kind == FnKind::TaskBody)
            .count(),
        5
    );
}

#[test]
fn checks_are_left_out_when_proven() {
    let m = air(
        "fn f(a: [UInt8; 4], i: Size, j: Size range 0..4) -> UInt8 {\n a[j] + a[2] + a[i]\n}\n@profile(realtime)\nsystem S {}",
    );
    let f = function(&m, "main.f");
    // Only `a[i]` is checked; the two additions are.
    assert_eq!(asserts(f, RuntimeFault::Contract), 1);
    assert_eq!(asserts(f, RuntimeFault::Arithmetic), 2);
    // Float arithmetic is never checked.
    let m = air("fn g(v: Volt) -> Volt { v * 2.0 + 1.0 V }\n@profile(realtime)\nsystem S {}");
    assert_eq!(asserts(function(&m, "main.g"), RuntimeFault::Arithmetic), 0);
}

/// A counter that starts at 0 and goes up by 1 at most once an iteration
/// of a `for` can't overflow, so its `+= 1` has no check; each way of
/// breaking the rules keeps the check (`aether_air/src/build/counter.rs`).
#[test]
fn loop_counters_need_no_overflow_check() {
    let src = "
fn slice(xs: &[Bool]) -> Size {
    var c: Size = 0
    for x in xs {
        if *x {
            c += 1
        }
    }
    c
}
fn exclusive(n: UInt8) -> UInt8 {
    var c: UInt8 = 0
    for _ in 0..n {
        c += 1
    }
    c
}
fn wider(n: UInt8) -> UInt16 {
    var c: UInt16 = 0
    for _ in 0..=n {
        c += 1
    }
    c
}
fn inclusive(n: UInt8) -> UInt8 {
    var c: UInt8 = 0
    for _ in 0..=n {
        c += 1
    }
    c
}
fn start(n: UInt8) -> UInt8 {
    var c: UInt8 = 1
    for _ in 0..n {
        c += 1
    }
    c
}
fn twice(n: UInt8) -> UInt8 {
    var c: UInt8 = 0
    for _ in 0..n {
        c += 1
        c += 1
    }
    c
}
fn nested(n: UInt8) -> UInt8 {
    var c: UInt8 = 0
    for _ in 0..n {
        var k: UInt8 = 0
        while k < 2 bound 2 {
            c += 1
            k = k + 1
        }
    }
    c
}
fn between(n: UInt8) -> UInt8 {
    var c: UInt8 = 0
    c = 3
    for _ in 0..n {
        c += 1
    }
    c
}
fn signed(n: Int8) -> Int8 {
    var c: Int8 = 0
    for _ in 0..n {
        c += 1
    }
    c
}
fn narrow(xs: &[Bool]) -> UInt32 {
    var c: UInt32 = 0
    for _ in xs {
        c += 1
    }
    c
}
@profile(native)
system S {}";
    let m = air(src);
    let checks = |name: &str| asserts(function(&m, &format!("main.{name}")), RuntimeFault::Arithmetic);
    for f in ["slice", "exclusive", "wider"] {
        assert_eq!(checks(f), 0, "`{f}` needs no check");
    }
    for f in ["inclusive", "start", "twice", "between", "signed", "narrow"] {
        assert!(checks(f) > 0, "`{f}` keeps its check");
    }
    // In `nested`, `k = k + 1` is checked either way; `c += 1` is too.
    assert_eq!(checks("nested"), 2);
}

#[test]
fn raising_drops_what_the_activation_owns() {
    let m = air(
        "struct B { x: UInt8 }\n@fault\nenum F { Full }\n@profile(realtime)\nsystem S {\n pool p: Pool<B, 2>\n task t every 10 ms on fault ignore {\n  let Some(b) = p.take(B { x: 0 }) else { return }\n  if b.x == 0 { raise F.Full }\n }\n}",
    );
    let f = function(&m, "main.S.t.body");
    let raise = f
        .blocks
        .iter()
        .find_map(|b| match &b.term {
            Terminator::Raise { unwind, .. } => Some(*unwind),
            _ => None,
        })
        .unwrap();
    let Unwind::Cleanup(c) = raise else {
        panic!("`b` holds a pool slot, so the raise needs a cleanup block")
    };
    let cleanup = &f.blocks[c.0 as usize];
    assert!(cleanup.cleanup);
    assert_eq!(cleanup.term, Terminator::Resume);
    let dropped: Vec<&LocalKind> = cleanup
        .stmts
        .iter()
        .filter_map(|s| match s {
            Stmt::Drop { place, flag: Some(_) } => Some(&f.local(place.local).kind),
            _ => None,
        })
        .collect();
    assert!(
        dropped
            .iter()
            .any(|k| matches!(k, LocalKind::Named { name, .. } if name == "b")),
        "{dropped:?}"
    );
}

#[test]
fn tasks_rank_written_priorities_above_assigned_ones() {
    let m = air(
        "@profile(realtime)\nsystem S {\n task a every 10 ms {}\n task b every 10 ms deadline 5 ms {}\n task c every 50 ms priority 1 {}\n}",
    );
    let ranks: Vec<(String, u32)> = m.systems[0]
        .tasks
        .iter()
        .map(|t| (t.name.clone(), t.rank))
        .collect();
    assert_eq!(ranks, [("a".into(), 1), ("b".into(), 2), ("c".into(), 1001)]);
}

#[test]
fn the_validator_finds_malformed_air() {
    let mut m = air("fn f(x: UInt8) -> UInt8 { x }\n@profile(realtime)\nsystem S {}");
    assert!(validate::module(&m).is_empty());
    let f = m.functions.iter_mut().find(|f| f.name == "main.f").unwrap();
    // Return a `bool` from a `u8` function, and jump nowhere.
    f.blocks[0].stmts.push(Stmt::Assign(
        Place::local(Local(0)),
        Rvalue::Use(Operand::Const(Const::Bool(true))),
    ));
    f.blocks[0].term = Terminator::Goto(BlockId(9));
    let problems = validate::module(&m);
    assert_eq!(
        problems,
        [
            "`main.f` bb0: assignment to `_0`: expected `u8`, found `bool`",
            "`main.f` bb0: no block bb9",
        ]
    );
}

#[test]
fn the_validator_checks_built_in_calls() {
    let mut m = air("fn f() {\n var i = 0\n while i < 3 { i += 1 }\n}\n@profile(realtime)\nsystem S {}");
    assert!(validate::module(&m).is_empty());
    let f = m.functions.iter_mut().find(|f| f.name == "main.f").unwrap();
    // Turn the loop's tick into a `clamp` of a `bool` into `()`.
    let call = f
        .blocks
        .iter_mut()
        .find(|b| {
            matches!(
                b.term,
                Terminator::Call {
                    callee: Callee::Builtin(Builtin::Tick),
                    ..
                }
            )
        })
        .unwrap();
    let Terminator::Call { callee, args, .. } = &mut call.term else {
        unreachable!()
    };
    *callee = Callee::Builtin(Builtin::Clamp { lo: 0, hi: 1 });
    args.push(Operand::Const(Const::Bool(true)));
    let problems = validate::module(&m);
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(
        problems[0].ends_with("argument 1 to built-in `clamp`: expected an integer, found `bool`"),
        "{problems:?}"
    );
    assert!(
        problems[1].ends_with("result of built-in `clamp`: expected an integer, found `()`"),
        "{problems:?}"
    );
}

struct Counting(usize);

impl Backend for Counting {
    fn name(&self) -> &'static str {
        "counting"
    }

    fn targets(&self) -> &[Target] {
        &[Target::SimSat]
    }

    fn build(&mut self, request: &Request) -> Result<Output, backend::Error> {
        self.0 = request.module.functions.len();
        Ok(Output::default())
    }
}

#[test]
fn backends_get_valid_modules_for_their_targets() {
    let m = air("fn f() {}\n@profile(realtime)\nsystem S {}");
    let mut b = Counting(0);
    let dir = std::env::temp_dir();
    let request = |target| Request {
        module: &m,
        name: "main",
        target,
        opt: OptLevel::Debug,
        out_dir: &dir,
        link: false,
    };
    assert_eq!(
        backend::build(&mut b, &request(Target::SimSat)),
        Ok(Output::default())
    );
    assert_eq!(b.0, m.functions.len());
    assert_eq!(
        backend::build(&mut b, &request(Target::Wasm32))
            .unwrap_err()
            .message,
        "the counting backend can't build for `wasm32`"
    );
    let mut broken = m.clone();
    broken.functions[0].blocks.clear();
    let err = backend::build(
        &mut b,
        &Request {
            module: &broken,
            name: "main",
            target: Target::SimSat,
            opt: OptLevel::Debug,
            out_dir: &dir,
            link: false,
        },
    )
    .unwrap_err();
    assert!(
        err.message.starts_with("invalid AIR (1 problem)"),
        "{}",
        err.message
    );
}
