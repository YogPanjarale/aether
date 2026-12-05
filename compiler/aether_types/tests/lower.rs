use aether_resolve::{MemoryFs, check};
use aether_syntax::SourceFile;
use aether_types::{collect, dump::dump};

/// Resolves and lowers one file. Returns the signature dump and each
/// error's headline, location and help.
fn run(src: &str) -> (String, Vec<String>) {
    let (program, res, diags) = check(SourceFile::new("main.ae", src), &MemoryFs::default());
    assert!(diags.is_empty(), "resolution errors: {diags:#?}");
    let res = res.unwrap();
    let (types, errors) = collect(&program, &res);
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
            for h in &d.help {
                s.push_str(&format!(" help: {h}"));
            }
            s
        })
        .collect();
    (dump(&program, &res, &types), errors)
}

fn sigs(src: &str) -> String {
    let (listing, errors) = run(src);
    assert!(errors.is_empty(), "{errors:#?}");
    listing.trim_start_matches("--- main.ae\n").to_string()
}

fn errors(src: &str) -> Vec<String> {
    run(src).1
}

#[test]
fn scalars_quantities_and_aliases() {
    assert_eq!(
        sigs(
            "type Celsius16 = Int16\nconst A: Int = 1\nfn f(a: Float, b: Celsius16, c: Volt, d: Duration) -> Bool { true }"
        ),
        "type Celsius16 = Int16\nconst A: Int32\nfn f(a: Float32, b: Int16, c: Volt, d: Duration) -> Bool\n"
    );
    // Aliases of aliases expand fully, in any order.
    assert_eq!(
        sigs("type A = B\ntype B = UInt8?"),
        "type A = UInt8?\ntype B = UInt8?\n"
    );
}

#[test]
fn compound_and_builtin_generic_types() {
    let src = "const N: Size = 4\n\
               fn f(a: [UInt8; 4], b: &[UInt8], c: &var (Bool, Char), d: Vec<UInt8, N>, e: Result<(), Full<UInt8>>) { }";
    assert_eq!(
        sigs(src),
        "const N: Size\nfn f(a: [UInt8; 4], b: &[UInt8], c: &var (Bool, Char), d: Vec<UInt8, N>, e: Result<(), Full<UInt8>>) -> ()\n"
    );
}

#[test]
fn range_types() {
    assert_eq!(
        sigs("const MAX: UInt8 = 18\ntype Ch = UInt8 range 0..=MAX\nfn f(c: Ch, d: Size range 0..10) { }"),
        "const MAX: UInt8\ntype Ch = UInt8 range 0..=MAX\nfn f(c: UInt8 range 0..=MAX, d: Size range 0..10) -> ()\n"
    );
    assert_eq!(
        errors("type T = Volt range 0..5"),
        [
            "E0201: `range` needs an integer type, found `Volt` @ 1:10 (not an integer type) help: range types are for integers in M1; check a quantity's bounds with a comparison"
        ]
    );
    assert_eq!(
        errors("type T = Bool range 0..1"),
        ["E0201: `range` needs an integer type, found `Bool` @ 1:10 (not an integer type)"]
    );
}

#[test]
fn user_types_and_signatures() {
    let src = "struct P { pub x: Int32\n y: Int32 }\nenum E { A\n B(P, UInt8) }\n\
               extend P {\n    fn get(&self) -> Int32 { self.x }\n    fn new() -> Self { P { x: 0, y: 0 } }\n}";
    assert_eq!(
        sigs(src),
        "struct P { pub x: Int32, y: Int32 }\nenum E { A, B(P, UInt8) }\nfn P.get(&self) -> Int32\nfn P.new() -> P\n"
    );
}

#[test]
fn systems() {
    let src = "import boards.SimSat\nsystem S {\n    board = SimSat.take()\n\
               channel c: Channel<UInt8, capacity = 4, overflow = block>\n    pool p: Pool<UInt8, 2>\n\
               task t every 1 s\n        state n: UInt8 range 0..10 = 0\n    { }\n}";
    assert_eq!(
        sigs(src),
        "system S\n    channel c: Channel<UInt8, capacity = 4, overflow = block>\n    pool p: Pool<UInt8, 2>\n    task t state n: UInt8 range 0..10\n"
    );
}

#[test]
fn generic_argument_errors() {
    let cases: &[(&str, &str)] = &[
        (
            "fn f(x: Option) { }",
            "E0202: `Option` takes 1 positional argument, but 0 were given @ 1:9 (expected `Option<T>`) help: write it as `Option<T>`",
        ),
        (
            "fn f(x: Result<UInt8>) { }",
            "E0202: `Result` takes 2 positional arguments, but 1 was given @ 1:9 (expected `Result<T, E>`)",
        ),
        (
            "fn f(x: UInt8<Bool>) { }",
            "E0202: `UInt8` takes no type arguments @ 1:9 (remove the `<...>`)",
        ),
        (
            "struct S { }\nfn f(x: S<UInt8>) { }",
            "E0202: `S` takes no type arguments @ 2:9 (remove the `<...>`)",
        ),
        (
            "fn f(x: Vec<UInt8, Bool>) { }",
            "E0202: expected a capacity for `Vec`, found a type @ 1:20 (not a constant)",
        ),
        (
            "fn f(x: Option<4>) { }",
            "E0202: expected a type argument for `Option`, found a value @ 1:16 (not a type)",
        ),
    ];
    for (src, want) in cases {
        assert_eq!(errors(src), [*want], "{src}");
    }
}

#[test]
fn channel_argument_errors() {
    let channel = |args: &str| errors(&format!("system S {{\n    channel c: Channel<{args}>\n}}"));
    assert_eq!(
        channel("UInt8, capacty = 4, overflow = reject"),
        [
            "E0202: `Channel` has no argument `capacty` @ 2:31 (unknown argument) help: a similar name exists: `capacity`"
        ]
    );
    assert_eq!(
        channel("UInt8, capacity = 4"),
        ["E0202: `Channel` needs `overflow` @ 2:16 (expected `Channel<T, capacity = N, overflow = P>`)"]
    );
    assert_eq!(
        channel("UInt8, capacity = 4, capacity = 5, overflow = reject"),
        ["E0202: `capacity` is given more than once @ 2:45 (given again here)"]
    );
    assert_eq!(
        channel("UInt8, capacity = 4, overflow = drop_newest"),
        [
            "E0202: unknown overflow policy `drop_newest` @ 2:56 (not a policy) help: the policies are `drop_oldest`, `reject` and `block`"
        ]
    );
}

#[test]
fn alias_cycles_are_reported_once() {
    assert_eq!(
        errors("type A = B\ntype B = A"),
        ["E0116: the type alias `A` refers to itself @ 2:10 (used inside its own definition)"]
    );
    assert_eq!(
        errors("type L = [L; 2]"),
        ["E0116: the type alias `L` refers to itself @ 1:11 (used inside its own definition)"]
    );
}
