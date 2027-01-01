use aether_resolve::{MemoryFs, check};
use aether_syntax::SourceFile;
use aether_types::{analyse, dump::dump};

/// Checks a program whose entry is `main.ae`, with other modules in `fs`.
/// Returns the dump and each error as "code: message @ line:col (label)",
/// followed by its notes and help.
fn run_with(src: &str, fs: MemoryFs) -> (String, Vec<String>) {
    let (program, res, diags) = check(SourceFile::new("main.ae", src), &fs);
    assert!(diags.is_empty(), "resolution errors: {diags:#?}");
    let res = res.unwrap();
    let (types, mut errors) = analyse(&program, &res);
    aether_resolve::sort(&program, &mut errors);
    let errors = errors
        .iter()
        .map(|d| {
            let l = d.main_label().unwrap();
            let mut s = format!(
                "{}: {} @ {}:{} ({})",
                d.code.unwrap_or("-"),
                d.message,
                l.line,
                l.column,
                l.text
            );
            for n in &d.notes {
                s.push_str(&format!(" note: {n}"));
            }
            for h in &d.help {
                s.push_str(&format!(" help: {h}"));
            }
            s
        })
        .collect();
    (dump(&program, &res, &types), errors)
}

fn run(src: &str) -> (String, Vec<String>) {
    run_with(src, MemoryFs::default())
}

/// The bindings listed under functions in the dump.
fn bindings(src: &str) -> Vec<String> {
    let (listing, errors) = run(src);
    assert!(errors.is_empty(), "{errors:#?}");
    listing
        .lines()
        .filter(|l| l.starts_with("    let ") || l.starts_with("    var "))
        .map(|l| l.trim().to_string())
        .collect()
}

fn ok(src: &str) {
    let (_, errors) = run(src);
    assert!(errors.is_empty(), "{src}\n{errors:#?}");
}

fn errors(src: &str) -> Vec<String> {
    run(src).1
}

/// The first error's code, message and location only.
fn first(src: &str) -> String {
    let e = errors(src);
    assert!(!e.is_empty(), "no errors for:\n{src}");
    e[0].split(" (").next().unwrap().to_string()
}

#[test]
fn literals_take_their_type_from_context_or_first_use() {
    assert_eq!(
        bindings(
            "fn f(x: UInt8, v: Volt) -> UInt8 {\n var n = 0\n n += x\n let k = 5\n let h = 2.5\n let w = v * 2\n let s = 1 + 2\n n\n}"
        ),
        [
            "var n: UInt8",
            "let k: Int32",
            "let h: Float32",
            "let w: Volt",
            "let s: Int32"
        ]
    );
    assert_eq!(
        bindings("fn f(a: Float64) {\n let x = 1\n let y = x * a\n}"),
        ["let x: Float64", "let y: Float64"]
    );
    ok("fn f() -> Int8 { -128 }");
}

#[test]
fn literals_must_fit() {
    assert_eq!(
        errors("fn f() {\n let x: UInt8 = 300\n}"),
        ["E0102: 300 doesn't fit `UInt8` @ 2:17 (`UInt8` holds 0 to 255)"]
    );
    // Decided by a later use, then checked.
    assert_eq!(
        errors("fn f(y: UInt8) {\n var n = 300\n n = y\n}"),
        ["E0102: 300 doesn't fit `UInt8` @ 2:10 (`UInt8` holds 0 to 255)"]
    );
    assert_eq!(
        first("fn f() -> UInt8 { -1 }"),
        "E0201: an unsigned `UInt8` can't be negative @ 1:19"
    );
}

#[test]
fn no_implicit_conversions() {
    assert_eq!(
        errors("fn f(a: UInt8, b: UInt16) -> UInt16 { a + b }"),
        [
            "E0201: `+` needs operands of the same type, found `UInt8` and `UInt16` @ 1:41 () note: there are no implicit conversions; convert one side with `as`"
        ]
    );
    assert_eq!(
        errors("fn f(a: UInt8) -> UInt16 { a }"),
        ["E0201: expected `UInt16`, found `UInt8` @ 1:28 (this is `UInt8`)"]
    );
    assert_eq!(
        first("fn f(a: Bool) -> Bool { a + a }"),
        "E0201: `+` can't be applied to `Bool` @ 1:27"
    );
    assert_eq!(
        first("fn f(a: Float32) -> Float32 { a & a }"),
        "E0201: `&` can't be applied to `Float32` @ 1:33"
    );
    ok("fn f(a: UInt8, b: Int32) -> UInt8 { a << b }");
    ok("fn f(a: Char) -> Bool { a < 'z' and not (a == 'q') }");
}

#[test]
fn quantities() {
    ok("fn p(v: Volt, i: Ampere) -> Watt { v * i }");
    ok("fn period(f: Hertz) -> Duration { 1.0 / f }");
    ok("fn speed(d: Meter, t: Duration) -> MeterPerSecond { d / t }");
    ok("fn ratio(a: Volt, b: Volt) -> Float { a / b }");
    ok("fn elapsed(a: Instant, b: Instant) -> Duration { a - b }");
    ok("fn later(a: Instant) -> Instant { a + 5 ms }");
    ok("fn warm(t: Celsius) -> Celsius { t + 1.5 K }");
    ok("fn delta(a: Celsius, b: Celsius) -> TempDelta { a - b }");
    ok("fn hot(t: Celsius) -> Bool { t > 40.0 degC }");
    ok("fn j(f: Newton, t: Duration) -> NewtonSecond { f * t }");
    ok("fn j(t: Duration, f: Newton) -> NewtonSecond { t * f }");
    ok("fn dv(j: NewtonSecond, m: Kilogram) -> MeterPerSecond { j / m }");
    ok("fn f(m: Kilogram, a: MeterPerSecondSquared) -> Newton { m * a }");
    ok("fn a(f: Newton, m: Kilogram) -> MeterPerSecondSquared { f / m }");
    ok("fn a(v: MeterPerSecond, t: Duration) -> MeterPerSecondSquared { v / t }");
    ok("fn v(a: MeterPerSecondSquared, t: Duration) -> MeterPerSecond { a * t }");
    ok("fn f(j: NewtonSecond, t: Duration) -> Newton { j / t }");
    ok("fn total() -> NewtonSecond { 1000 N*s + 100 lbf*s }");
    ok("fn p() -> Pascal { 101.3 kPa - 500 Pa }");
    assert_eq!(
        errors("fn f(a: Newton, b: NewtonSecond) -> Newton { a + b }"),
        [
            "E0203: cannot add `Newton` and `NewtonSecond` @ 1:48 () note: `Newton` is a force and `NewtonSecond` is an impulse; adding needs the same kind of quantity"
        ]
    );
    assert_eq!(
        errors("fn f(v: Volt, t: Duration) -> Volt { v * t }"),
        [
            "E0190: `Volt * Duration` has no named quantity @ 1:40 () note: its unit would be s·V; user-declared units are planned for a later version"
        ]
    );
    assert_eq!(
        errors("fn f(v: Volt, n: UInt8) -> Volt { v * n }"),
        [
            "E0201: a quantity can only be scaled by a float, found `UInt8` @ 1:37 () help: convert it with `as Float`"
        ]
    );
    assert_eq!(
        first("fn f(t: Celsius) -> Celsius { t * 2.0 }"),
        "E0203: cannot multiply an absolute temperature @ 1:33"
    );
    assert_eq!(
        errors("fn f(a: Celsius, b: Celsius) -> Celsius { a + b }"),
        [
            "E0203: cannot add two absolute temperatures @ 1:45 () note: a `Celsius` value is a point on a scale, so only differences between temperatures can be added help: subtract them to get a `TempDelta`, or add a `TempDelta` to one"
        ]
    );
    assert_eq!(
        errors("fn f(v: Volt) -> Volt { v + 1.0 }"),
        [
            "E0203: cannot add `Volt` and `Float32` @ 1:27 () note: `1.0` has no unit; write one, as in `1.0 V`"
        ]
    );
    assert_eq!(
        errors("fn f() -> Volt { 5 }"),
        [
            "E0201: expected `Volt`, found `Float32` @ 1:18 (this is `Float32`) help: write the unit, as in `5 V`"
        ]
    );
    assert_eq!(
        first("fn f(v: Volt, a: Ampere) -> Bool { v < a }"),
        "E0203: cannot compare `Volt` with `Ampere` @ 1:38"
    );
}

#[test]
fn calls() {
    let f = "fn add(a: UInt8, b: UInt8) -> UInt8 { a + b }\n";
    ok(&format!("{f}fn g() -> UInt8 {{ add(1, b: 2) }}"));
    assert_eq!(
        first(&format!("{f}fn g() -> UInt8 {{ add(1) }}")),
        "E0202: missing argument `b` in the call to `add` @ 2:19"
    );
    assert_eq!(
        first(&format!("{f}fn g() -> UInt8 {{ add(1, 2, 3) }}")),
        "E0202: `add` takes 2 arguments, but more were given @ 2:29"
    );
    // Both mistakes are reported: the unknown name, and the missing `b`.
    let e = errors(&format!("{f}fn g() -> UInt8 {{ add(1, c: 2) }}"));
    assert_eq!(e.len(), 2, "{e:#?}");
    assert!(
        e[1].starts_with("E0202: `add` has no parameter named `c` @ 2:26"),
        "{e:#?}"
    );
    assert_eq!(
        first(&format!("{f}fn g() -> UInt8 {{ add(1, 2, a: 3) }}")),
        "E0202: the argument `a` is given twice @ 2:29"
    );
    assert_eq!(
        first(&format!("{f}fn g() -> UInt8 {{ add(true, 2) }}")),
        "E0201: expected `UInt8`, found `Bool` @ 2:23"
    );
    assert_eq!(
        first(&format!("{f}fn g() -> UInt8 {{ let h = add\n h }}")),
        "E0201: expected `UInt8`, found `fn(UInt8, UInt8) -> UInt8` @ 3:2"
    );
}

#[test]
fn structs() {
    let s = "struct P { pub x: Int16\n pub y: Int16 }\n";
    ok(&format!(
        "{s}fn f(x: Int16) -> Int16 {{ let p = P {{ x, y: 2 }}\n p.x + p.y }}"
    ));
    ok(&format!("{s}fn f(p: &P) -> Int16 {{ p.y }}"));
    assert_eq!(
        first(&format!("{s}fn f() -> P {{ P {{ x: 1 }} }}")),
        "E0202: missing field `y` in `P` @ 3:15"
    );
    assert_eq!(
        first(&format!("{s}fn f() -> P {{ P {{ x: 1, y: 2, z: 3 }} }}")),
        "E0202: `P` has no field `z` @ 3:31"
    );
    assert_eq!(
        first(&format!("{s}fn f() -> P {{ P {{ x: 1, x: 1, y: 2 }} }}")),
        "E0202: the field `x` is given twice @ 3:25"
    );
    assert_eq!(
        errors(&format!("{s}fn f(p: P) -> Int16 {{ p.z }}")),
        ["E0204: `P` has no field `z` @ 3:25 (unknown field) note: its fields are `x` and `y`"]
    );
    assert_eq!(
        first("fn f(a: UInt8) -> UInt8 { a.x }"),
        "E0204: `UInt8` has no field `x` @ 1:29"
    );

    let mut fs = MemoryFs::default();
    fs.0.insert(
        "shapes.ae".into(),
        "pub struct Q { pub a: UInt8\n b: UInt8 }".into(),
    );
    let (_, errs) = run_with("import shapes.{Q}\nfn f(q: Q) -> UInt8 { q.b }", fs);
    assert_eq!(
        errs,
        [
            "E0114: the field `b` of `Q` is private @ 2:25 (private field) note: fields without `pub` are only visible in their own module"
        ]
    );
}

#[test]
fn mutability() {
    assert_eq!(
        errors("fn f() {\n let n = 1\n n = 2\n}"),
        [
            "E0305: cannot assign to `n`: it's a `let` binding @ 3:2 (not mutable) help: declare it with `var n`"
        ]
    );
    assert_eq!(
        first("fn f(n: UInt8) {\n n += 1\n}"),
        "E0305: cannot assign to `n`: it's a parameter @ 2:2"
    );
    assert_eq!(
        first("struct P { pub x: Int16 }\nfn f(p: &P) {\n p.x = 1\n}"),
        "E0305: cannot assign to this: it's behind a `&` borrow @ 3:2"
    );
    ok("struct P { pub x: Int16 }\nfn f(p: &var P) {\n p.x = 1\n}");
    ok(
        "struct P { pub x: Int16 }\nfn f() {\n var p = P { x: 0 }\n p.x += 3\n g(&var p)\n}\nfn g(p: &var P) { }",
    );
    assert_eq!(
        first("fn f() {\n let a = [0; 4]\n g(&var a)\n}\nfn g(a: &var [Int32; 4]) { }"),
        "E0305: cannot borrow as `&var` `a`: it's a `let` binding @ 3:9"
    );
    // `&var [T; N]` passes as `&[T]`.
    ok("fn f(a: &var [UInt8; 4]) {\n g(a)\n}\nfn g(a: &[UInt8]) { }");
    assert_eq!(
        first("fn f(t: Celsius) {\n var x = t\n x -= t\n}"),
        "E0201: `-=` gives `TempDelta`, but `x` is `Celsius` @ 3:4"
    );
}

#[test]
fn control_flow() {
    ok("fn f(c: Bool) -> UInt8 { if c { 1 } else { 2 } }");
    ok("fn f(c: Bool) -> UInt8 {\n if c { return 3 }\n 4\n}");
    ok("fn f() -> UInt8 {\n var i = 0\n loop {\n if i > 3 { break }\n i += 1\n }\n i\n}");
    ok("fn f() -> UInt16 { loop { break 7 } }");
    ok("fn f() -> Bool {\n var i: UInt8 = 0\n while i < 10 bound 10 { i += 1 }\n}");
    ok("fn f() -> UInt32 {\n var t: UInt32 = 0\n for i in 0..10 { t += i }\n t\n}");
    ok("fn f(a: &[UInt8; 4]) -> UInt8 {\n var t: UInt8 = 0\n for x in a { t += *x }\n t\n}");
    assert_eq!(
        first("fn f(c: UInt8) { if c { } }"),
        "E0201: expected `Bool`, found `UInt8` @ 1:21"
    );
    assert_eq!(
        first("fn f(c: Bool) -> UInt8 { let x = if c { 1 } else { true }\n x }"),
        "E0201: `if` and `else` have different types: `{integer}` and `Bool` @ 1:52"
    );
    assert_eq!(first("fn f() { break }"), "E0201: `break` outside a loop @ 1:10");
    assert_eq!(
        first("fn f() { while true { break 1 } }"),
        "E0201: `break` with a value only works in `loop` @ 1:29"
    );
    assert_eq!(
        first("fn f() -> UInt8 { return }"),
        "E0201: `return` needs a value: this function returns `UInt8` @ 1:19"
    );
    assert_eq!(
        first("fn f() -> UInt8 {\n let x = 1\n}"),
        "E0201: `f` must return `UInt8`, but its body ends without a value @ 1:11"
    );
    assert_eq!(
        errors("fn f(v: Vec<UInt8, 4>) { for x in v { } }"),
        [
            "E0201: can't iterate over `Vec<UInt8, 4>` @ 1:35 (this is `Vec<UInt8, 4>`) note: iterate over a borrow of it: `for x in &c`"
        ]
    );
}

#[test]
fn range_types() {
    let s = "type Ch = UInt8 range 0..19\nconst OK: UInt8 = 3\nfn read(c: Ch) -> UInt8 { c + 1 }\n";
    ok(&format!("{s}fn f() -> UInt8 {{ read(OK) + read(18) }}"));
    assert_eq!(
        errors(&format!("{s}fn f() -> UInt8 {{ read(19) }}")),
        ["E0802: 19 is outside `UInt8 range 0..19` @ 4:24 (must be from 0 to 18)"]
    );
    assert_eq!(
        errors(&format!("{s}fn f(x: UInt8) -> UInt8 {{ read(x) }}")),
        [
            "E0802: this `UInt8` might be outside `UInt8 range 0..19` @ 4:32 (can be from 0 to 255) help: convert it with a runtime check, using `try_from` or `clamp` on the range type"
        ]
    );
    ok(&format!("{s}fn f(x: UInt8 range 2..=5) -> UInt8 {{ read(x) }}"));
}

#[test]
fn casts() {
    ok("fn f(a: UInt8) -> UInt32 { a as UInt32 }");
    ok("fn f(a: UInt16) -> Float32 { a as Float32 }");
    ok("fn f(a: Size range 0..=10) -> UInt8 { a as UInt8 }");
    ok("fn f(a: Float32) -> Float64 { a as Float64 }");
    assert_eq!(
        errors("fn f(a: UInt32) -> UInt8 { a as UInt8 }"),
        [
            "E0205: `UInt32` can't be converted to `UInt8` with `as` @ 1:28 (this conversion could lose the value) help: use `UInt8.try_from(x)` to convert with a check"
        ]
    );
    assert_eq!(
        first("fn f(a: Int32) -> Float32 { a as Float32 }"),
        "E0205: `Int32` can't be converted to `Float32` with `as` @ 1:29"
    );
    assert_eq!(
        errors("fn f(a: Float32) -> Int32 { a as Int32 }"),
        [
            "E0205: `Float32` can't be converted to `Int32` with `as` @ 1:29 (this conversion could lose the value) note: `round()`, `floor()` and `ceil()` return `Int32` and saturate: a value past its limits becomes the limit, with no error help: round with `x.round()`, `x.floor()` or `x.ceil()`; if `x` may be past `Int32`'s limits, compare it with them before rounding"
        ]
    );
    for (to, help) in [
        (
            "Int16",
            "help: round, then check the range: `Int16.try_from(x.round())` gives a `Result`; `x.floor()` and `x.ceil()` work the same way",
        ),
        (
            "UInt32",
            "help: round, then check the range: `UInt32.try_from(x.round())` gives a `Result`; if `x` may be past `Int32`'s limits, compare it with them before rounding",
        ),
        (
            "Int64",
            "help: round, then widen: `x.round() as Int64`, or with `x.floor()` or `x.ceil()`; if `x` may be past `Int32`'s limits, compare it with them before rounding",
        ),
    ] {
        let e = errors(&format!("fn f(a: Float64) -> {to} {{ a as {to} }}"));
        assert!(e.len() == 1 && e[0].ends_with(help), "{e:?}");
    }
    // What the help says to write.
    ok("fn f(x: Float64) -> Result<Int16, RangeError> { Int16.try_from(x.round()) }");
    ok("fn f(x: Float32) -> Result<UInt32, RangeError> { UInt32.try_from(x.floor()) }");
    ok("fn f(x: Float32) -> Int64 { x.ceil() as Int64 }");
    assert_eq!(
        first("fn f(v: Volt) -> Float32 { v as Float32 }"),
        "E0205: `Volt` can't be converted to `Float32` with `as` @ 1:28"
    );
}

#[test]
fn indexing_and_slices() {
    ok("fn f(a: [UInt8; 8], i: Size) -> UInt8 { a[i] }");
    ok(
        "fn f(a: &[UInt8; 8], n: Size) -> UInt8 {\n let s = &a[0..n]\n g(s)\n}\nfn g(s: &[UInt8]) -> UInt8 { s[0] }",
    );
    assert_eq!(
        first("fn f(a: [UInt8; 8], i: UInt8) -> UInt8 { a[i] }"),
        "E0201: expected `Size`, found `UInt8` @ 1:44"
    );
    assert_eq!(
        first("fn f(a: UInt8) -> UInt8 { a[0] }"),
        "E0201: `UInt8` can't be indexed @ 1:27"
    );
}

#[test]
fn the_demo_checks() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/obc/src/main.ae");
    let src = std::fs::read_to_string(dir).unwrap();
    let (program, res, diags) = check(SourceFile::new(dir, src), &aether_resolve::RealFs);
    assert!(diags.is_empty());
    let (_, errors) = analyse(&program, &res.unwrap());
    assert!(errors.is_empty(), "{errors:#?}");
}

// ---- sitting 15: enums, patterns, `match`, `?` ---------------------------

const ENUMS: &str = "enum Mode { Nominal; Safe; Fault(UInt8) }\nstruct P { pub x: Int16\n pub y: Int16 }\n";

#[test]
fn enum_values() {
    ok(&format!("{ENUMS}fn f() -> Mode {{ Mode.Nominal }}"));
    ok(&format!("{ENUMS}fn f() -> Mode {{ .Safe }}"));
    ok(&format!("{ENUMS}fn f(c: UInt8) -> Mode {{ .Fault(c) }}"));
    ok(&format!(
        "{ENUMS}fn f(c: UInt8) -> Mode {{ let m = Mode.Fault(c + 1)\n m }}"
    ));
    assert_eq!(
        errors(&format!("{ENUMS}fn f() -> Mode {{ Mode.Off }}")),
        [
            "E0204: `Mode` has no variant `Off` @ 4:23 (unknown variant) note: its variants are `Nominal`, `Safe` and `Fault`"
        ]
    );
    assert_eq!(
        errors(&format!("{ENUMS}fn f() -> Mode {{ Mode.Fault }}")),
        [
            "E0202: `Mode.Fault` carries 1 value @ 4:18 (missing its values) help: write `Mode.Fault(_)` with the values"
        ]
    );
    assert_eq!(
        first(&format!("{ENUMS}fn f() -> Mode {{ Mode.Fault(1, 2) }}")),
        "E0202: `Mode.Fault` carries 1 value, but 2 given @ 4:18"
    );
    assert_eq!(
        first(&format!("{ENUMS}fn f() -> Mode {{ Mode.Fault(true) }}")),
        "E0201: expected `UInt8`, found `Bool` @ 4:29"
    );
    assert_eq!(
        errors(&format!("{ENUMS}fn f() {{ let m = .Safe }}")),
        [
            "E0201: the enum of `.Safe` isn't known here @ 4:18 (the type isn't known) help: write the enum's name, as in `Mode.Safe`"
        ]
    );
    ok("packet H { a: UInt8\n b: UInt16 }\nfn f() -> Size { H.WIRE_SIZE }");
}

#[test]
fn options_and_results() {
    assert_eq!(
        bindings(
            "fn f(c: Bool) -> UInt8? {\n let a = Some(3)\n let b: UInt16? = None\n var r = Ok(1)\n r = Err(true)\n if c { None } else { Some(4) }\n}"
        ),
        ["let a: Int32?", "let b: UInt16?", "var r: Result<Int32, Bool>"]
    );
    assert_eq!(
        errors("fn f() {\n let n = None\n}"),
        [
            "E0201: the type of this isn't known @ 2:10 (nothing decides its type) help: write the type on the binding, as in `let x: UInt8? = None`"
        ]
    );
    assert_eq!(
        first("fn f() -> UInt8? { Some(true) }"),
        "E0201: expected `UInt8`, found `Bool` @ 1:25"
    );
    assert_eq!(
        errors("fn f() -> UInt8? { Some }"),
        ["E0202: `Some` carries a value @ 1:20 (missing its value) help: write `Some(x)`"]
    );
}

#[test]
fn question_mark() {
    let g =
        "enum E { Bad }\nenum F { Worse }\nfn g() -> Result<UInt8, E> { Ok(1) }\nfn h() -> UInt8? { None }\n";
    ok(&format!(
        "{g}fn f() -> Result<UInt8, E> {{ let x = g()?\n Ok(x + 1) }}"
    ));
    ok(&format!(
        "{g}fn f() -> UInt16? {{ let x = h()?\n Some(x as UInt16) }}"
    ));
    assert_eq!(
        errors(&format!("{g}fn f() -> Result<UInt8, F> {{ Ok(g()?) }}")),
        [
            "E0201: `?` passes on errors of type `E`, but `f` returns errors of type `F` @ 5:36 (the error here is `E`) note: `?` doesn't convert errors; handle this one with `match`"
        ]
    );
    assert_eq!(
        errors(&format!("{g}fn f() -> UInt8 {{ g()? }}")),
        [
            "E0201: `?` on a `Result` needs a function that returns a `Result` @ 5:22 (can't pass this on) note: `f` returns `UInt8`"
        ]
    );
    assert_eq!(
        first(&format!("{g}fn f(x: UInt8) -> UInt8? {{ x? }}")),
        "E0201: `?` needs a `Result` or an option, found `UInt8` @ 5:29"
    );
}

#[test]
fn patterns_and_match() {
    // Matching on a borrow looks through it, `None` included; bindings are
    // borrows.
    assert_eq!(
        bindings("fn f(o: UInt8?) {\n match &o {\n Some(x) => {}\n None => {}\n }\n}"),
        ["let x: &UInt8"]
    );
    assert_eq!(
        bindings(&format!(
            "{ENUMS}fn f(m: Mode, p: P, o: (UInt8, Bool)?) -> Int16 {{\n let a = match m {{ .Fault(c) => c as Int16\n _ => 0 }}\n let b = match p {{ P {{ x, .. }} => x }}\n let d = match o {{ Some((n, true)) => n as Int16\n Some((_, false)) | None => 0 }}\n a + b + d\n}}"
        )),
        [
            "let c: UInt8",
            "let a: Int16",
            "let x: Int16",
            "let b: Int16",
            "let n: UInt8",
            "let d: Int16"
        ]
    );
    // Matching behind a borrow binds borrows.
    assert_eq!(
        bindings(&format!(
            "{ENUMS}fn f(m: &Mode) -> UInt8 {{ match m {{ .Fault(c) => *c\n _ => 0 }} }}"
        )),
        ["let c: &UInt8"]
    );
    ok("fn f(n: UInt8) -> Bool { match n { 0 => true\n 1..=9 => false\n _ => true } }");
    ok("fn f(c: Char) -> Bool { match c { 'a'..='z' => true\n _ => false } }");
    assert_eq!(
        first(&format!(
            "{ENUMS}fn f(m: Mode) -> UInt8 {{ match m {{ .Nominal => 1\n .Safe => true\n _ => 3 }} }}"
        )),
        "E0201: expected `UInt8`, found `Bool` @ 5:11"
    );
    assert_eq!(
        first(&format!(
            "{ENUMS}fn f(m: Mode) -> UInt8 {{ match m {{ 0 => 1\n _ => 3 }} }}"
        )),
        "E0201: the value is `Mode`, but this pattern is `{integer}` @ 4:36"
    );
    assert_eq!(
        errors(&format!(
            "{ENUMS}fn f(m: Mode) -> UInt8 {{ match m {{ .Fault => 1\n _ => 3 }} }}"
        )),
        [
            "E0202: `.Fault` carries 1 value, but the pattern has 0 @ 4:36 (needs 1) help: match it with `.Fault(_)`"
        ]
    );
    assert_eq!(
        first(&format!(
            "{ENUMS}fn f(p: P) -> Int16 {{ match p {{ P {{ x }} => x }} }}"
        )),
        "E0202: missing field `y` in the `P` pattern @ 4:33"
    );
    ok("fn f(r: Result<UInt8, Bool>) -> UInt8 { match r { Ok(n) => n\n Err(_) => 0 } }");
}

#[test]
fn exhaustiveness() {
    assert_eq!(
        errors(&format!(
            "{ENUMS}fn f(m: Mode) -> UInt8 {{ match m {{ .Nominal => 1\n .Safe => 2 }} }}"
        )),
        [
            "E0207: `match` does not cover every value of `Mode` @ 4:32 (pattern `.Fault(_)` not covered) help: add an arm: `.Fault(_) => ...`"
        ]
    );
    assert_eq!(
        first(&format!(
            "{ENUMS}fn f(o: Mode?) -> UInt8 {{ match o {{ Some(.Safe) => 1\n None => 2 }} }}"
        )),
        "E0207: `match` does not cover every value of `Mode?` @ 4:33"
    );
    assert_eq!(
        errors(&format!(
            "{ENUMS}fn f(o: Mode?) -> UInt8 {{ match o {{ Some(.Safe) => 1\n None => 2 }} }}"
        ))[0]
            .split(" (")
            .nth(1)
            .unwrap(),
        "patterns `Some(.Nominal)` and `Some(.Fault(_))` not covered) help: add arms for them, or a `_` arm"
    );
    assert_eq!(
        first("fn f(n: UInt8) -> Bool { match n { 0 => true\n 1..=255 => false } }"),
        "E0207: `match` does not cover every value of `UInt8` @ 1:32"
    );
    assert_eq!(
        first("fn f(b: Bool, c: Bool) -> UInt8 { match (b, c) { (true, _) => 1\n (false, true) => 2 } }"),
        "E0207: `match` does not cover every value of `(Bool, Bool)` @ 1:41"
    );
    // A guarded arm doesn't count.
    assert_eq!(
        first("fn f(b: Bool, n: UInt8) -> UInt8 { match b { true if n > 2 => 1\n false => 2 } }"),
        "E0207: `match` does not cover every value of `Bool` @ 1:42"
    );
    ok("fn f(b: Bool) -> UInt8 { match b { true => 1\n false => 2 } }");
    assert_eq!(
        errors("fn f(o: UInt8?) {\n let Some(x) = o\n}"),
        [
            "E0207: the pattern of `let` does not cover every value of `UInt8?` @ 2:6 (pattern `None` not covered) help: use `let ... else { ... }` to leave when it doesn't match, or `if let`"
        ]
    );
}

#[test]
fn if_let_and_let_else() {
    assert_eq!(
        bindings(
            "fn f(o: UInt8?) -> UInt8 {\n if let Some(a) = o { return a }\n let Some(b) = o else { return 0 }\n b\n}"
        ),
        ["let a: UInt8", "let b: UInt8"]
    );
    assert_eq!(
        errors("fn f(o: UInt8?) -> UInt8 {\n let Some(b) = o else { }\n b\n}"),
        [
            "E0201: the `else` of `let ... else` must not finish normally @ 2:23 (the block can finish here) help: end it with `return`, `break`, `continue` or `raise`"
        ]
    );
    ok("fn f(o: UInt8?) {\n var n: UInt8 = 0\n while let Some(x) = o bound 4 { n += x }\n}");
}

#[test]
fn simsat_error_enums() {
    ok("import boards.SimSat.{AdcError}\nfn f(e: AdcError) -> UInt8 { match e { .Timeout => 1 } }");
    assert_eq!(
        first("import boards.SimSat.{UartError}\nfn f(e: UartError) -> UInt8 { match e { .Busy => 1 } }"),
        "E0207: `match` does not cover every value of `UartError` @ 2:37"
    );
}

// ---- sitting 16: methods, built-in functions, known intervals --------------

const COUNTER: &str = "struct Counter { pub n: UInt8 }\nextend Counter {\n pub fn new() -> Counter { Counter { n: 0 } }\n pub fn get(&self) -> UInt8 { self.n }\n pub fn bump(&var self, by: UInt8) { self.n += by }\n}\n";

#[test]
fn user_methods() {
    ok(&format!(
        "{COUNTER}fn f() -> UInt8 {{\n var c = Counter.new()\n c.bump(2)\n c.bump(by: 1)\n c.get()\n}}"
    ));
    ok(&format!(
        "{COUNTER}fn f(c: &var Counter) -> UInt8 {{ c.bump(1)\n c.get() }}"
    ));
    assert_eq!(
        bindings(&format!(
            "{COUNTER}fn f() {{ let c = Counter.new()\n let n = c.get() }}"
        )),
        ["let c: Counter", "let n: UInt8"]
    );
    assert_eq!(
        first(&format!(
            "{COUNTER}fn f() {{ let c = Counter.new()\n c.bump(1) }}"
        )),
        "E0305: cannot call `bump`, which takes `&var self`, on `c`: it's a `let` binding @ 8:2"
    );
    assert_eq!(
        errors(&format!("{COUNTER}fn f(c: &Counter) {{ c.bump(1) }}")),
        [
            "E0305: cannot call `bump`, which takes `&var self`, on this: it's behind a `&` borrow @ 7:21 (this is `&Counter`) help: borrow it with `&var` instead"
        ]
    );
    assert_eq!(
        errors(&format!("{COUNTER}fn f(c: Counter) -> UInt8 {{ c.size() }}")),
        [
            "E0204: `Counter` has no method `size` @ 7:31 (unknown method) note: its methods are `get` and `bump`"
        ]
    );
    assert_eq!(
        errors(&format!("{COUNTER}fn f() -> UInt8 {{ Counter.get() }}")),
        [
            "E0204: `get` is a method of `Counter`, not an associated function @ 7:27 (needs a value) help: call it on a `Counter` value: `x.get(...)`"
        ]
    );
    assert_eq!(
        errors(&format!("{COUNTER}fn f(c: Counter) -> Counter {{ c.new() }}")),
        [
            "E0204: `new` is an associated function of `Counter`, not a method @ 7:33 (not a method) help: call it on the type: `Counter.new(...)`"
        ]
    );
    assert_eq!(
        errors(&format!("{COUNTER}fn f() -> Counter {{ Counter.make() }}")),
        [
            "E0204: `Counter` has no function `make` @ 7:29 (unknown function) note: its associated functions are `new`"
        ]
    );
    assert_eq!(
        first(&format!("{COUNTER}fn f(c: &var Counter) {{ c.bump() }}")),
        "E0202: missing argument `by` in the call to `bump` @ 7:25"
    );
    assert_eq!(
        errors(&format!("{COUNTER}fn f() -> UInt8 {{ Counter.n }}")),
        [
            "E0204: `Counter` has no constant `n` @ 7:27 (unknown name) help: to call a function, write `Counter.n(...)`"
        ]
    );
}

#[test]
fn methods_from_other_modules() {
    let mut fs = MemoryFs::default();
    fs.0.insert(
        "m.ae".into(),
        "pub struct S { pub x: UInt8 }\nextend S {\n pub fn x2(&self) -> UInt8 { self.x * 2 }\n fn hidden(&self) -> UInt8 { 0 }\n}\npub fn make() -> S { S { x: 1 } }\n".into(),
    );
    let (listing, errors) = run_with(
        "import m\nfn f() -> UInt8 {\n let s = m.make()\n s.x2() + s.hidden()\n}",
        fs,
    );
    assert!(listing.contains("let s: S"), "{listing}");
    assert_eq!(
        errors,
        [
            "E0114: the function `hidden` is private @ 4:13 (private function) note: functions without `pub` are only visible in their own module"
        ]
    );
}

#[test]
fn collections() {
    assert_eq!(
        bindings(
            "fn f() -> Size {\n var v: Vec<UInt8, 4> = Vec.new()\n let r = v.push(3)\n let g = v.get(0)\n var w: Ring<UInt8, 3> = Ring.new()\n w.push_overwrite(1)\n let n = w.len()\n v.len()\n}"
        ),
        [
            "var v: Vec<UInt8, 4>",
            "let r: Result<(), Full<UInt8>>",
            "let g: UInt8?",
            "var w: Ring<UInt8, 3>",
            "let n: Size range 0..=3",
        ]
    );
    assert_eq!(
        errors("fn f() { let v = Vec.new() }"),
        [
            "E0201: the element type and capacity of `Vec.new()` aren't known here @ 1:18 (the type isn't known) help: write the type on the binding, as in `let v: Vec<UInt8, 8> = Vec.new()`"
        ]
    );
    assert_eq!(
        first("fn f(v: &var Vec<UInt8, 4>) { let r = v.push(true) }"),
        "E0201: expected `UInt8`, found `Bool` @ 1:46"
    );
    assert_eq!(
        errors("fn f(r: &var Ring<UInt8, 4>) { r.push(1) }"),
        [
            "E0204: `Ring<UInt8, 4>` has no method `push` @ 1:34 (unknown method) note: its methods are `push_overwrite`, `len` and `iter`"
        ]
    );
    assert_eq!(
        first("fn f(v: &Vec<UInt8, 4>) { let r = v.push(1) }"),
        "E0305: cannot call `push`, which takes `&var self`, on this: it's behind a `&` borrow @ 1:35"
    );
    // `len()` is `0..=N`, so it converts to a smaller type.
    ok("fn f(r: &Ring<UInt8, 10>) -> UInt8 { r.len() as UInt8 }");
}

#[test]
fn simsat_peripherals() {
    let i = "import boards.SimSat.{Adc, Uart, UartError, Gpio, OutputPin}\n";
    ok(&format!(
        "{i}fn f(adc: &var Adc) -> UInt16 {{ match adc.read(3) {{ Ok(v) => v\n Err(.Timeout) => 0 }} }}"
    ));
    ok(&format!(
        "{i}fn f(u: &var Uart, b: [UInt8; 4]) -> Bool {{ match u.write(&b[0..2]) {{ Ok(_) => true\n Err(.Busy) => false\n Err(.Disconnected) => false }} }}"
    ));
    ok(&format!(
        "{i}fn f(g: Gpio) -> OutputPin {{ var p = g.pa5.into_output()\n p.set_high()\n p.toggle()\n p }}"
    ));
    assert_eq!(
        first(&format!("{i}fn f(adc: &var Adc) {{ let r = adc.read(19) }}")),
        "E0802: 19 is outside `UInt8 range 0..19` @ 2:40"
    );
    assert_eq!(
        first(&format!("{i}fn f(adc: &Adc) {{ let r = adc.read(1) }}")),
        "E0305: cannot call `read`, which takes `&var self`, on this: it's behind a `&` borrow @ 2:27"
    );
    assert_eq!(
        errors(&format!("{i}fn f(g: Gpio) {{ let p = g.pc1 }}")),
        [
            "E0204: `Gpio` has no field `pc1` @ 2:27 (unknown field) note: its fields are `pa0` to `pa15` and `pb0` to `pb15`"
        ]
    );
    assert_eq!(
        errors(&format!("{i}fn f(adc: &var Adc) {{ adc.reset() }}")),
        ["E0204: `Adc` has no method `reset` @ 2:27 (unknown method) note: its methods are `read`"]
    );
}

#[test]
fn number_functions() {
    ok("fn f(raw: UInt16) -> Volt { Volt.from_counts(raw, full_scale: 3.3 V, bits: 12) }");
    ok("fn f(v: Volt, d: Duration) -> Float { v.value_in(mV) + d.value_in(ms) }");
    ok("fn f(x: Float) -> Int { x.round() + x.floor() + x.ceil() }");
    assert_eq!(
        errors("fn f(v: Volt) -> Float { v.value_in(ms) }"),
        ["E0201: `ms` is a unit of `Duration`, not `Volt` @ 1:37 (a `Duration` unit)"]
    );
    assert_eq!(
        errors("fn f(v: Volt) -> Float { v.value_in(3) }"),
        [
            "E0201: `value_in` takes a unit symbol @ 1:26 (needs a unit) help: write the unit, as in `value_in(mV)`"
        ]
    );
    assert_eq!(
        first("fn f(raw: UInt8) -> Volt { Volt.from_counts(raw, full_scale: 3.3 V, bits: 12) }"),
        "E0201: expected `UInt16`, found `UInt8` @ 1:45"
    );
    let ch = "type Ch = UInt8 range 0..19\n";
    ok(&format!(
        "{ch}fn f(n: UInt16) -> Result<Ch, RangeError> {{ Ch.try_from(n) }}"
    ));
    ok(&format!("{ch}fn f(n: UInt16) -> Ch {{ Ch.clamp(n) }}"));
    ok(&format!(
        "{ch}fn f(n: UInt16) -> Result<UInt8, RangeError> {{ let x = UInt8.try_from(n)?\n Ok(x) }}"
    ));
    ok("fn f(n: Int) -> UInt8 { match UInt8.try_from(n) { Ok(x) => x\n Err(.OutOfRange) => 0 } }");
    assert_eq!(
        first(&format!("{ch}fn f() -> Ch {{ Ch.clamp(true) }}")),
        "E0201: `Ch.clamp` takes an integer, found `Bool` @ 2:25"
    );
    ok("fn f(x: Float) -> Float { x.sqrt() + x.abs() + x.sin() + x.cos() }");
    ok("fn f(x: Float64) -> Float64 { x.sin() }");
    assert_eq!(
        errors("fn f(x: Float) -> Float { x.tan() }"),
        [
            "E0204: `Float32` has no method `tan` @ 1:29 (unknown method) note: its methods are `round`, `floor`, `ceil`, `abs`, `sqrt`, `sin` and `cos`"
        ]
    );
}

#[test]
fn services_and_packets() {
    ok("fn f() -> Instant { log.info(\"hello\")\n let n: UInt16 = fault_log.count()\n clock.now() }");
    assert_eq!(
        errors("fn f() { log.info(3) }"),
        ["E0202: `log.info` takes one string literal @ 1:10 (needs a string literal)"]
    );
    assert_eq!(
        errors("fn f() -> Instant { clock.later() }"),
        ["E0204: `clock` has no function `later` @ 1:27 (unknown function) note: its functions are `now`"]
    );
    ok(
        "packet H { a: UInt8\n b: UInt16 }\nfn f(h: H) -> Size {\n var buf: [UInt8; 16] = [0; 16]\n match h.encode(&var buf) { Ok(n) => n\n Err(.Range) => 0\n Err(.BufferTooSmall) => H.WIRE_SIZE }\n}",
    );
}

#[test]
fn known_intervals() {
    ok("fn f(n: UInt8) -> UInt8 range 0..19 { n % 19 }");
    ok("fn f(a: UInt8 range 0..10, b: UInt8 range 0..5) -> UInt8 range 0..14 { a + b }");
    ok("fn f(a: UInt8 range 0..10) -> UInt8 range 1..11 { a + 1 }");
    ok("fn f(a: UInt8 range 0..10) -> UInt8 { (a as UInt16 * 20) as UInt8 }");
    ok("fn f(a: UInt16) -> UInt8 { (a / 256) as UInt8 }");
    assert_eq!(
        errors("fn f(n: UInt8) -> UInt8 range 0..19 { n % 20 }"),
        [
            "E0802: this `UInt8` might be outside `UInt8 range 0..19` @ 1:39 (can be from 0 to 19) help: convert it with a runtime check, using `try_from` or `clamp` on the range type"
        ]
    );
    assert_eq!(
        first("fn f(a: UInt8 range 0..10) -> UInt8 { (a as UInt16 * 30) as UInt8 }"),
        "E0205: `UInt16` can't be converted to `UInt8` with `as` @ 1:39"
    );
}

// ---- sitting 17: systems and tasks -----------------------------------------

/// A system with two tasks: `a` (with `owns adc` and `state n`) and `b`,
/// released by `c.rx`. Their bodies are line 16 and line 21.
fn system(a: &str, b: &str) -> String {
    format!(
        "import boards.SimSat\n\
         @fault\nenum F {{ Bad; Hot(UInt8) }}\n\
         enum Plain {{ A }}\n\
         @profile(realtime)\nsystem S {{\n\
         board = SimSat.take()\n\
         channel c: Channel<UInt8, capacity = 4, overflow = drop_oldest>\n\
         channel r: Channel<UInt8, capacity = 4, overflow = reject>\n\
         pool p: Pool<UInt16, 2>\n\
         task a every 10 ms\n owns adc = board.adc1\n state n: UInt8 = 0\n on fault restart\n{{\n\
         {a}\n}}\n\
         task b on c.rx min_interval 10 ms\n on fault ignore\n{{\n\
         {b}\n}}\n}}\n"
    )
}

#[test]
fn tasks() {
    assert_eq!(
        bindings(&system(
            "n += 1\n c.tx.send(n)\n let sent = r.tx.send(n)\n let got = r.rx.try_recv()\n let s = p.take(7)",
            "let x = c.rx.take()"
        )),
        [
            "let sent: Result<(), Full<UInt8>>",
            "let got: UInt8?",
            "let s: Owned<UInt16>?",
            "let x: UInt8",
        ]
    );
    let (listing, _) = run(&system("", ""));
    assert!(listing.contains("task a owns adc: Adc"), "{listing}");
    ok(&system(
        "for v in r.rx.drain() { n += v }\n let w = adc.read(1)",
        "",
    ));
    assert_eq!(
        first(&system("n = true", "")),
        "E0201: expected `UInt8`, found `Bool` @ 16:5"
    );
}

#[test]
fn board_and_state() {
    ok(
        "import boards.SimSat\n@profile(realtime)\nsystem S {\n board = SimSat.take()\n task a every 10 ms\n owns led = board.pins.pa5.into_output()\n owns u = board.uart2\n { led.toggle() }\n}",
    );
    assert_eq!(
        errors(
            "import boards.SimSat\n@profile(realtime)\nsystem S {\n board = SimSat.take()\n task a every 10 ms\n owns x = board.can1\n { }\n}"
        ),
        [
            "E0204: `SimSat` has no field `can1` @ 6:17 (unknown field) note: its fields are `adc1`, `uart1`, `uart2` and `pins`"
        ]
    );
    assert_eq!(
        errors("import boards.SimSat\nfn f() { let b = SimSat.take() }"),
        [
            "E0190: `SimSat.take()` is only supported as `board = SimSat.take()` in a system @ 2:18 (not in a system's `board` item) help: take peripherals with `owns x = board.adc1` in a task"
        ]
    );
    assert_eq!(
        errors(
            "fn g() -> UInt8 { 3 }\n@profile(realtime)\nsystem S {\n task a every 10 ms\n state n: UInt8 = g()\n { }\n}"
        ),
        [
            "E0131: a `state` initializer must be a constant or an associated function call @ 5:19 (not a constant) note: it runs once at system start, before any task, as in `Ring.new()`"
        ]
    );
    assert_eq!(
        first("@profile(realtime)\nsystem S {\n task a every 10 ms\n state n: UInt8 = 300\n { }\n}"),
        "E0102: 300 doesn't fit `UInt8` @ 4:19"
    );
}

#[test]
fn channels() {
    assert_eq!(
        errors(&system("c.tx.send(true)", "")),
        [
            "E0602: message type does not match channel `c` @ 16:11 (expected `UInt8`, found `Bool`) note: `c` is declared as `Channel<UInt8, capacity = 4, overflow = drop_oldest>` at main.ae:8"
        ]
    );
    assert_eq!(
        errors(&system("let x = r.rx.take()", "")),
        [
            "E0604: `r.rx.take()` is only allowed in a task released by `r` @ 16:9 (this task isn't released by `r`) help: release the task with `on r.rx min_interval ...`, or use `try_recv()`"
        ]
    );
    assert_eq!(
        errors(&system("c.tx.send(1)", "c.tx.send(2)")),
        [
            "E0601: channel endpoint `c.tx` is used by two tasks @ 21:1 (also used by task `b`) help: `senders = many` is not supported yet; give each task its own channel"
        ]
    );
    assert_eq!(
        errors(&system("let x = c.rx.try_recv()", "")),
        [
            "E0601: channel endpoint `c.rx` is used by two tasks @ 18:11 (also used by task `b`) help: only one task can receive from a channel; give each task its own channel"
        ]
    );
    assert_eq!(
        errors(&system("r.rx.send(1)", "")),
        [
            "E0204: `Channel<UInt8, capacity = 4, overflow = reject>.rx` has no method `send` @ 16:6 (unknown method) note: its methods are `recv`, `try_recv`, `drain` and `take`"
        ]
    );
    assert_eq!(
        errors(&system("c.out.send(1)", "")),
        [
            "E0204: `Channel<UInt8, capacity = 4, overflow = drop_oldest>` has no field `out` @ 16:3 (unknown field) note: a channel's endpoints are `tx` and `rx`"
        ]
    );
}

#[test]
fn faults() {
    ok(&system("raise F.Hot(n)", ""));
    ok(&system("let v = adc.read(1).or_raise(F.Bad)", ""));
    assert_eq!(
        errors(&system("raise Plain.A", "")),
        [
            "E0201: `raise` needs a fault value, found `Plain` @ 16:7 (this is `Plain`) help: mark `Plain` with `@fault` to raise its values"
        ]
    );
    assert_eq!(
        errors(&system("let v = adc.read(1).or_raise(3)", "")),
        [
            "E0201: `or_raise` needs a fault value, found `Int32` @ 16:30 (this is `Int32`) note: fault values are variants of an enum marked `@fault`"
        ]
    );
    // Functions can raise too; requiring a handler is checked with effects.
    ok("@fault\nenum F { Bad }\nfn f(x: UInt8) -> UInt8 { if x > 3 { raise F.Bad }\n x }");
}

#[test]
fn log_formats() {
    ok(&system(
        "log.info(\"n is {n}, {{literal}}\")\n log.warn(\"n {n:?}\")",
        "",
    ));
    ok("struct P { pub x: Volt }\nfn f(p: &P, t: (UInt8, Bool)) { log.debug(\"x = {p.x}, {t.0}\") }");
    assert_eq!(
        errors("struct P { pub x: Volt }\nfn f(p: P) { log.info(\"p = {p}\") }"),
        [
            "E0201: `P` can't be formatted with `{p}` @ 2:29 (this is `P`) help: add `@derive(Debug)` to `P`, then print it with `{p:?}`"
        ]
    );
    assert_eq!(
        errors("struct P { pub x: Volt }\nfn f(p: P) { log.info(\"{p.y}\") }"),
        ["E0204: `P` has no field `y` @ 2:27 (unknown field) note: its fields are `x`"]
    );
    assert_eq!(
        errors("fn f(n: UInt8) { log.info(\"{n:>4}\") }"),
        [
            "E0190: the placeholder `{n:>4}` is not supported @ 1:28 (not `{name}` or `{name:?}`) note: a placeholder holds a name or a field path: `{x}`, `{r.temp}` or `{e:?}`"
        ]
    );
    assert_eq!(
        errors("fn f(n: UInt8) { log.info(\"{n\") }"),
        ["E0102: unclosed `{` in a format string @ 1:28 (never closed) help: write `{{` for a literal brace"]
    );
}

// ---- sitting 18: attributes, derives, unused values ------------------------

#[test]
fn attributes() {
    assert_eq!(
        errors("@repr(UInt8)\nstruct S { pub x: UInt8 }"),
        ["E0115: `@repr` is not allowed on a struct @ 1:1 (not allowed here) note: `@repr` goes on an enum"]
    );
    assert_eq!(
        errors("@wcet(1 ms)\nfn f() { }"),
        ["E0115: `@wcet` is not allowed on a function @ 1:1 (not allowed here) note: `@wcet` goes on a task"]
    );
    assert_eq!(
        errors("@inline\nfn f() { }"),
        [
            "E0190: the attribute `@inline` is not supported yet @ 1:2 (not an attribute yet) note: the attributes are `@profile`, `@budget`, `@wcet`, `@derive`, `@repr`, `@fault`, `@ccsds`, `@js`, `@export`, `@executor` and `@default_alloc`"
        ]
    );
    assert_eq!(
        errors("@fault\n@fault\nenum F { A }"),
        ["E0115: `@fault` is given twice @ 2:1 (given again here)"]
    );
    assert_eq!(
        errors("system S { }"),
        [
            "E0115: the system `S` needs `@profile(realtime)` @ 1:8 (no profile) help: write `@profile(realtime)` on the line before `system`"
        ]
    );
    assert_eq!(
        errors("@profile(browser)\nsystem S { }"),
        [
            "E0190: the profile `browser` is not supported yet @ 1:10 (not supported) note: the profiles are `realtime`, `wasm_browser` and `native`"
        ]
    );
    assert_eq!(
        errors("@profile(realtime)\nsystem S {\n @derive(Copy)\n task a every 1 s { }\n}"),
        [
            "E0115: `@derive` is not allowed on a task @ 3:2 (not allowed here) note: `@derive` goes on a struct or enum"
        ]
    );
    assert_eq!(
        errors("@derive(Copy, Ord)\nstruct S { pub x: UInt8 }"),
        [
            "E0190: deriving `Ord` is not supported yet @ 1:15 (not derivable) note: types can derive `Copy`, `Eq`, `Debug`, `Hash` and `Default`"
        ]
    );
    // An attribute mistake doesn't hide the type errors after it.
    assert_eq!(errors("@inline\nfn f() -> UInt8 { true }").len(), 2);
}

#[test]
fn derives() {
    ok(
        "@derive(Copy, Eq, Debug)\nstruct P { pub x: UInt8\n pub v: Volt\n pub t: (Bool, [Char; 2]) }\n@derive(Copy, Eq)\nenum E { A(P); B(UInt8?) }",
    );
    assert_eq!(
        errors("@derive(Copy)\nstruct S { pub v: Vec<UInt8, 4> }"),
        [
            "E0304: `S` derives `Copy`, but its field `v` is `Vec<UInt8, 4>` @ 2:19 (`Vec<UInt8, 4>` is not `Copy`) note: every field of a type that derives `Copy` must be `Copy` too"
        ]
    );
    assert_eq!(
        errors("struct Inner { pub x: UInt8 }\n@derive(Eq)\nenum E { A(Inner) }"),
        [
            "E0304: `E` derives `Eq`, but its variant `A` carries `Inner` @ 3:12 (`Inner` is not `Eq`) help: add `Eq` to the `@derive` of `Inner`"
        ]
    );
    assert_eq!(
        first("import boards.SimSat.{Adc}\n@derive(Debug)\nstruct S { pub a: &var Adc }"),
        "E0304: `S` derives `Debug`, but its field `a` is `&var Adc` @ 3:19"
    );
}

#[test]
fn uses_of_derives() {
    ok("@derive(Eq)\nenum M { A; B }\nfn f(a: M, b: M) -> Bool { a == b and Some(a) != None }");
    assert_eq!(
        errors("enum M { A; B }\nfn f(a: M, b: M) -> Bool { a == b }"),
        ["E0201: `==` needs `M` to be `Eq` @ 2:30 (`M` is not `Eq`) help: add `@derive(Eq)` to `M`"]
    );
    assert_eq!(
        errors("enum M { A }\nfn f(a: M?) -> Bool { a != None }"),
        ["E0201: `!=` needs `M?` to be `Eq` @ 2:25 (`M?` is not `Eq`) note: every part of `M?` must be `Eq`"]
    );
    assert_eq!(
        errors("struct P { pub x: UInt8 }\nfn f(p: P) { log.info(\"{p:?}\") }"),
        [
            "E0201: `{p:?}` needs `P` to be `Debug` @ 2:25 (`P` is not `Debug`) help: add `@derive(Debug)` to `P`"
        ]
    );
    ok("import boards.SimSat.{UartError}\nfn f(e: UartError, n: UInt8?) { log.warn(\"{e:?} {n:?}\") }");
    assert_eq!(
        errors("struct P { pub x: UInt8 }\nfn f(v: &Vec<P, 4>) -> P? { v.get(0) }"),
        ["E0201: `get` needs `P` to be `Copy` @ 2:31 (`P` is not `Copy`) help: add `@derive(Copy)` to `P`"]
    );
    ok("fn f(v: &Vec<UInt8, 4>) -> UInt8? { v.get(0) }");
}

#[test]
fn unused_values() {
    assert_eq!(
        errors("fn f(v: &var Vec<UInt8, 4>) {\n v.push(1)\n}"),
        [
            "E0206: unused value of type `Result<(), Full<UInt8>>` @ 2:2 (this value is never used) note: a `Result` can hold an error: handle it with `match`, `?` or `or_raise` help: use it, or discard it explicitly with `let _ = ...`"
        ]
    );
    assert_eq!(
        errors("fn g() -> UInt8 { 1 }\nfn f() {\n g()\n let x = 2\n}"),
        [
            "E0206: unused value of type `UInt8` @ 3:2 (this value is never used) help: use it, or discard it explicitly with `let _ = ...`"
        ]
    );
    assert_eq!(
        first("fn f(x: UInt8) {\n x == 3\n}"),
        "E0206: unused value of type `Bool` @ 2:2"
    );
    // Branches, arms and loop bodies in statement position.
    assert_eq!(
        errors("fn g() -> UInt8 { 1 }\nfn f(c: Bool, o: UInt8?) {\n if c { g() }\n match o { Some(n) => g()\n None => {} }\n for i in 0..3 { g() }\n}")
            .iter()
            .map(|e| e.split(" (").next().unwrap())
            .collect::<Vec<_>>(),
        [
            "E0206: unused value of type `UInt8` @ 3:9",
            "E0206: unused value of type `UInt8` @ 4:23",
            "E0206: unused value of type `UInt8` @ 6:18",
        ]
    );
    ok("fn g() -> UInt8 { 1 }\nfn f(v: &var Vec<UInt8, 4>) {\n let _ = v.push(1)\n let _ = g()\n}");
    ok("fn g() -> UInt8 { 1 }\nfn f(c: Bool) -> UInt8 { if c { g() } else { 2 } }");
}
