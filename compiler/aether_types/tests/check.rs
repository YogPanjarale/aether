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
    assert_eq!(
        errors("fn f(v: Volt, t: Duration) -> Volt { v * t }"),
        [
            "E0190: `Volt * Duration` has no named quantity in M1 @ 1:40 () note: its unit would be s·V; user-declared units come after M1"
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
        "E0201: `add` is a function, not a value @ 2:27"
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
            "E0205: `Float32` can't be converted to `Int32` with `as` @ 1:29 (this conversion could lose the value) help: round with `x.round()`, `x.floor()` or `x.ceil()`"
        ]
    );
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
fn not_yet_checked_parts_stay_quiet() {
    // Methods, variants, `match`, `?` and `if let` come in later sittings.
    ok(
        "enum E { A; B(UInt8) }\nfn f(e: E) -> UInt8 {\n let x = match e { .A => 1, .B(n) => n }\n if let Some(y) = g() { }\n x\n}\nfn g() -> UInt8? { None }",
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
