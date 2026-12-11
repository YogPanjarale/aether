use aether_resolve::{MemoryFs, check};
use aether_syntax::SourceFile;
use aether_types::{collect, dump::dump, evaluate};

/// Resolves, lowers and evaluates one file. Returns the dump and each
/// error's headline, location and label.
fn run(src: &str) -> (String, Vec<String>) {
    let (program, res, diags) = check(SourceFile::new("main.ae", src), &MemoryFs::default());
    assert!(diags.is_empty(), "resolution errors: {diags:#?}");
    let res = res.unwrap();
    let (mut types, errs) = collect(&program, &res);
    assert!(errs.is_empty(), "lowering errors: {errs:#?}");
    let errors = evaluate(&program, &res, &mut types)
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
            s
        })
        .collect();
    (
        dump(&program, &res, &types)
            .trim_start_matches("--- main.ae\n")
            .to_string(),
        errors,
    )
}

fn ok(src: &str) -> String {
    let (listing, errors) = run(src);
    assert!(errors.is_empty(), "{errors:#?}");
    listing
}

fn errors(src: &str) -> Vec<String> {
    run(src).1
}

#[test]
fn integer_constants_in_any_order() {
    assert_eq!(
        ok("const B: UInt16 = A * 4 + 1\nconst A: UInt16 = 0x10\nconst C = 7\nconst D: Int8 = -128"),
        "const B: UInt16 = 65\nconst A: UInt16 = 16\nconst C: Int32 = 7\nconst D: Int8 = -128\n"
    );
    assert_eq!(
        ok(
            "const S: UInt8 = 1 << 7 | 3\nconst M: UInt8 = ~S\nconst Q: Int32 = -7 / 2\nconst R: Int32 = -7 % 2"
        ),
        "const S: UInt8 = 131\nconst M: UInt8 = 124\nconst Q: Int32 = -3\nconst R: Int32 = -1\n"
    );
}

#[test]
fn quantities_floats_and_booleans() {
    assert_eq!(
        ok(
            "const P: Duration = 2 * 50 ms\nconst V = 3.3 V - 300 mV\nconst F: Float64 = 1.5\nconst T = P > 10 ms and not false"
        ),
        "const P: Duration = 100 ms\nconst V: Volt = 3 V\nconst F: Float64 = 1.5\nconst T: Bool = true\n"
    );
    assert_eq!(
        ok("const D = 25.0 degC - 20.0 degC\nconst W = 20.0 degC + 1.5 K\nconst R = 10 ms / 2 ms"),
        "const D: TempDelta = 5 K\nconst W: Celsius = 21.5 °C\nconst R: Float32 = 5\n"
    );
}

#[test]
fn characters_and_strings() {
    assert_eq!(
        ok("const NL: Char = '\\n'\nconst MSG = \"hi\"\nconst LATER = 'b' > 'a'"),
        "const NL: Char = '\\n'\nconst MSG: Str = \"hi\"\nconst LATER: Bool = true\n"
    );
    assert_eq!(
        errors("const C: Char = \"x\""),
        ["E0201: expected `Char`, found `Str` @ 1:17 (this is `Str`)"]
    );
}

#[test]
fn casts() {
    assert_eq!(
        ok("const A: UInt8 = 200\nconst B = A as UInt32\nconst C = 5 as UInt8\nconst D = A as Float32"),
        "const A: UInt8 = 200\nconst B: UInt32 = 200\nconst C: UInt8 = 5\nconst D: Float32 = 200\n"
    );
    assert_eq!(
        errors("const A = 300 as UInt8"),
        [
            "E0205: `Int32` can't be converted to `UInt8` with `as` @ 1:11 (this conversion could lose the value)"
        ]
    );
    assert_eq!(
        errors("const A = 2.5 as Int32"),
        [
            "E0205: `Float32` can't be converted to `Int32` with `as` @ 1:11 (this conversion could lose the value)"
        ]
    );
}

#[test]
fn constants_inside_types_are_replaced_by_their_values() {
    assert_eq!(
        ok(
            "const N: Size = 4\nconst MAX: UInt8 = 18\nfn f(a: [UInt8; N * 2], b: Vec<Bool, N>, c: UInt8 range 0..=MAX) { }"
        ),
        "const N: Size = 4\nconst MAX: UInt8 = 18\nfn f(a: [UInt8; 8], b: Vec<Bool, 4>, c: UInt8 range 0..=18) -> ()\n"
    );
}

#[test]
fn errors_in_constants() {
    let cases: &[(&str, &str)] = &[
        (
            "const A: UInt8 = 256",
            "E0102: 256 doesn't fit `UInt8` @ 1:18 (`UInt8` holds 0 to 255)",
        ),
        (
            "const A: UInt8 = 200\nconst B: UInt8 = A + 100",
            "E0102: this constant is 300, which doesn't fit `UInt8` @ 2:18 (`UInt8` holds 0 to 255)",
        ),
        (
            "const A: UInt8 = true",
            "E0201: expected `UInt8`, found `Bool` @ 1:18 (this is `Bool`)",
        ),
        (
            "const A: UInt8 = 1\nconst B: UInt16 = 2\nconst C = A + B",
            "E0201: `+` needs operands of the same type, found `UInt8` and `UInt16` @ 3:13 () note: there are no implicit conversions; convert one side with `as`",
        ),
        (
            "const A = 1 / 0",
            "E0131: division by zero in a constant @ 1:15 (this is zero)",
        ),
        (
            "fn f() -> UInt8 { 1 }\nconst A = f()",
            "E0131: this is not a constant expression @ 2:11 (not allowed in a constant) note: constants can use literals, other constants, arithmetic, comparisons, `and`, `or`, `not`, numeric `as`, a packet's `WIRE_SIZE` and `DATA_SIZE`, and arrays and indexes of these",
        ),
        (
            "const A = B\nconst B = A",
            "E0116: the constant `A` refers to itself @ 2:11 (used inside its own definition)",
        ),
        (
            "const T = 20.0 degC + 21.0 degC",
            "E0203: cannot add two absolute temperatures @ 1:21 () note: a `Celsius` value is a point on a scale, so only differences between temperatures can be added",
        ),
        (
            "const T = 3.3 V + 10 ms",
            "E0203: cannot add `Volt` and `Duration` @ 1:17 () note: `Volt` is a voltage and `Duration` is a duration; adding needs the same kind of quantity",
        ),
        (
            "type C = UInt8 range 0..19\nconst A: C = 19",
            "E0802: 19 is outside `UInt8 range 0..19` @ 2:14 (must be from 0 to 18)",
        ),
    ];
    for (src, want) in cases {
        assert_eq!(errors(src), [*want], "{src}");
    }
}

#[test]
fn comptime_asserts() {
    ok("const N: Size = 4\ncomptime assert N * 2 == 8");
    assert_eq!(
        errors("packet P { a: UInt8\n b: UInt32 }\ncomptime assert P.WIRE_SIZE <= 12"),
        ["E0130: `comptime assert` failed @ 3:17 (this is false) note: it compares 13 <= 12"]
    );
    assert_eq!(
        errors("comptime assert 1 + 1"),
        ["E0201: `comptime assert` needs a `Bool`, found `Int32` @ 1:17 (not a condition)"]
    );
}

#[test]
fn types_with_bad_constants() {
    assert_eq!(
        errors("fn f(v: Vec<UInt8, 0>) { }"),
        ["E0102: a capacity must be at least 1 @ 1:20 (this is 0)"]
    );
    assert_eq!(
        errors("type T = UInt8 range 5..5"),
        ["E0102: the range 5..5 is empty @ 1:22 (the low bound is above the high bound)"]
    );
    assert_eq!(
        errors("fn f(a: [UInt8; -1]) { }"),
        [
            "E0102: this constant is -1, which doesn't fit `Size` @ 1:17 (`Size` holds 0 to 18446744073709551615)"
        ]
    );
}

#[test]
fn enum_discriminants() {
    assert_eq!(
        ok("@repr(UInt8)\nenum M { A = 3\n B\n C = 10\n D }"),
        "enum M repr UInt8 { A = 3, B = 4, C = 10, D = 11 }\n"
    );
    assert_eq!(
        errors("@repr(UInt8)\nenum M { A = 255\n B }"),
        [
            "E0102: the discriminant of `B` is 256, which doesn't fit `UInt8` @ 3:2 (counted up from the previous variant)"
        ]
    );
    assert_eq!(
        errors("@repr(UInt8)\nenum M { A = 300 }"),
        ["E0102: 300 doesn't fit `UInt8` @ 2:14 (`UInt8` holds 0 to 255)"]
    );
    assert_eq!(
        errors("@repr(Volt)\nenum M { A }"),
        ["E0201: `@repr` needs an integer type, such as `@repr(UInt8)` @ 1:1 (not an integer type)"]
    );
    assert_eq!(
        errors("@repr(UInt8)\nenum M { A(UInt8) }"),
        ["E0190: `@repr` on an enum with payloads is not supported yet @ 2:10 (this variant has a payload)"]
    );
}

#[test]
fn task_headers_and_attributes() {
    let src = "import boards.SimSat\nconst PERIOD: Duration = 50 ms\n@budget(stack = 4 KiB, static = 1 KiB)\nsystem S {\n    board = SimSat.take()\n\
               @wcet(300 us)\n    task t every PERIOD * 2 deadline PERIOD priority 7 { }\n}";
    let listing = ok(src);
    assert!(
        listing.contains("system S budget stack 4096 B, pool -, static 1024 B"),
        "{listing}"
    );
    assert!(
        listing.contains("task t: every 100 ms, deadline 50 ms, priority 7, wcet 300 us"),
        "{listing}"
    );
    let bad = errors(
        &src.replace("priority 7", "priority 300")
            .replace("every PERIOD * 2", "every 5"),
    );
    assert_eq!(
        bad,
        [
            "E0201: expected `Duration`, found `Float32` @ 7:18 (this is `Float32`)",
            "E0102: 300 doesn't fit `UInt8` @ 7:45 (`UInt8` holds 0 to 255)",
        ]
    );
    assert_eq!(
        errors("@ccsds(apid = 0x900, kind = telemetry)\npacket P { a: UInt8 }"),
        [
            "E0102: APID 0x900 doesn't fit in 11 bits @ 1:15 (too large) note: CCSDS APIDs go from 0 to 0x7ff (2047)"
        ]
    );
}
