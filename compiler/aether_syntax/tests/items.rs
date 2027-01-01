use aether_syntax::{SourceFile, lex, parse_file, print};

/// Parses `src` as a file and prints it; fails on any error.
fn p(src: &str) -> String {
    let file = SourceFile::new("t.ae", src);
    let (tokens, lex_errors) = lex(&file);
    assert!(lex_errors.is_empty(), "lexer errors for {src:?}");
    let (ast, errors) = parse_file(&file, &tokens);
    let rendered: Vec<String> = errors.iter().map(|e| e.render(Some(src))).collect();
    assert!(
        errors.is_empty(),
        "unexpected errors for {src:?}:\n{}",
        rendered.join("\n")
    );
    print::file(&ast)
}

fn errors(src: &str) -> Vec<String> {
    let file = SourceFile::new("t.ae", src);
    let (tokens, _) = lex(&file);
    let (_, errors) = parse_file(&file, &tokens);
    errors.iter().map(|e| e.render(Some(src))).collect()
}

fn headlines(src: &str) -> Vec<String> {
    errors(src)
        .iter()
        .map(|e| e.lines().next().unwrap_or("").to_string())
        .collect()
}

#[test]
fn imports() {
    assert_eq!(p("import boards.SimSat"), "(import boards.SimSat)");
    assert_eq!(p("import types.{Reading, Mode}"), "(import types {Reading Mode})");
    assert_eq!(
        p("import boards.SimSat.{Adc, AdcError}"),
        "(import boards.SimSat {Adc AdcError})"
    );
    assert_eq!(p("import a.{\n  B,\n  C,\n}"), "(import a {B C})");
}

#[test]
fn consts_types_and_asserts() {
    assert_eq!(p("const BATTERY_CH: UInt8 = 0"), "(const BATTERY_CH : UInt8 0)");
    assert_eq!(p("const FRAME_BYTES = 256"), "(const FRAME_BYTES 256)");
    assert_eq!(
        p("comptime assert Housekeeping.WIRE_SIZE <= FRAME_BYTES"),
        "(comptime-assert (<= (. Housekeeping WIRE_SIZE) FRAME_BYTES))"
    );
    assert_eq!(p("type Celsius16 = Int16"), "(type Celsius16 Int16)");
    assert_eq!(
        p("type BatteryPct = Int range 0..=100"),
        "(type BatteryPct (Int range 0 ..= 100))"
    );
    assert_eq!(p("pub const A = 1; const B = 2"), "pub (const A 1)\n(const B 2)");
}

#[test]
fn structs() {
    let src = "@derive(Copy, Eq, Debug)
pub struct Reading {
    pub temp: Celsius
    battery: Volt; taken_at: Instant
}";
    assert_eq!(
        p(src),
        "@derive(Copy, Eq, Debug) pub (struct Reading (pub temp Celsius) (battery Volt) (taken_at Instant))"
    );
    assert_eq!(p("struct Empty {}"), "(struct Empty)");
    assert_eq!(
        p("struct Frame { bytes: [UInt8; 256] }"),
        "(struct Frame (bytes [UInt8; 256]))"
    );
}

#[test]
fn enums() {
    let src = "@repr(UInt8)
@derive(Copy, Eq, Debug)
pub enum Mode {
    Nominal = 1
    Safe = 2
}

@fault
pub enum SensorFault {
    ReadFailed
    Implausible(Celsius)
    Both(Code, UInt8)
}

enum Align { Right = 0; Left = 1 }";
    assert_eq!(
        p(src),
        "@repr(UInt8) @derive(Copy, Eq, Debug) pub (enum Mode (Nominal = 1) (Safe = 2))\n\
         @fault pub (enum SensorFault (ReadFailed) (Implausible Celsius) (Both Code UInt8))\n\
         (enum Align (Right = 0) (Left = 1))"
    );
}

#[test]
fn functions() {
    assert_eq!(p("fn f() { }"), "(fn f {})");
    assert_eq!(
        p("fn add(a: Int32, b: Int32) -> Int32 { a + b }"),
        "(fn add (a Int32) (b Int32) -> Int32 {(+ a b)})"
    );
    assert_eq!(
        p("pub fn read(adc: &var Adc) -> Result<Reading, AdcError> uses hw, block(100 us) { x }"),
        "pub (fn read (adc &var Adc) -> Result<Reading, AdcError> uses hw, block(100us) {x})"
    );
    assert_eq!(
        p("fn f() uses raise(SensorFault), alloc(frames) { }"),
        "(fn f uses raise(SensorFault), alloc(frames) {})"
    );
    assert_eq!(
        p("fn f() -> Housekeeping? { None }"),
        "(fn f -> Housekeeping? {None})"
    );
    // Rule 4: a header may span lines up to its `{`.
    let src = "fn read_volts(
    adc: &var Adc,
    ch: UInt8 range 0..19,
) -> Result<Volt, AdcError>
    uses hw, block(50 us)
{
    adc.read(ch)
}";
    assert_eq!(
        p(src),
        "(fn read_volts (adc &var Adc) (ch (UInt8 range 0 .. 19)) -> Result<Volt, AdcError> uses hw, block(50us) {(method adc read ch)})"
    );
    // Doc comments before items are fine.
    assert_eq!(p("/// Adds.\nfn f() { }"), "(fn f {})");
}

#[test]
fn extend_and_self() {
    let src = "extend TelemetryFrame {
    pub fn empty() -> TelemetryFrame { TelemetryFrame { bytes: [0; 256], len: 0 } }
    pub fn clear(&var self) { self.len = 0 }
    fn len(&self) -> Size { self.len }
    fn take(self, n: Size) { }
}";
    assert_eq!(
        p(src),
        "(extend TelemetryFrame pub (fn empty -> TelemetryFrame {(struct TelemetryFrame bytes: [0; 256] len: 0)}) \
         pub (fn clear &var self {(= (. self len) 0)}) (fn len &self -> Size {(. self len)}) (fn take self (n Size) {}))"
    );
}

#[test]
fn traits_and_impls() {
    let src = "pub trait Shape {
    /// The area.
    fn area(&self) -> Int32
    fn grow(&var self, by: Int32) uses io

    fn make() -> Self
    fn twice(&self) -> Int32 { self.area() * 2 }
}
impl Shape for Pair<A, B> {
    fn area(&self) -> Int32 { 1 }
}
trait Marker {}";
    assert_eq!(
        p(src),
        "pub (trait Shape (fn area &self -> Int32 {}) (fn grow &var self (by Int32) uses io {}) (fn make -> Self {}) (fn twice &self -> Int32 {(* (method self area) 2)}))\n\
         (impl Shape for Pair <A B> (fn area &self -> Int32 {1}))\n\
         (trait Marker)"
    );
}

#[test]
fn bounds_and_where() {
    let src = "fn f<T: Shape + Named, U>(x: T, y: U) -> Int32\n    where U: Shape, T: Eq\n{ 1 }";
    assert_eq!(
        p(src),
        "(fn f <(T: Shape + Named) U> (x T) (y U) -> Int32 (where U Shape) (where T Eq) {1})"
    );
}

#[test]
fn associated_types() {
    let src = "trait Source {\n    type Item\n    fn take(&var self) -> Self.Item\n}\n\
               impl Source for C {\n    type Item = Int32\n}\n\
               fn f<S: Source>(s: &var S) -> S.Item where S.Item: Debug { s.take() }";
    assert_eq!(
        p(src),
        "(trait Source (type Item) (fn take &var self -> Self.Item {}))\n\
         (impl Source for C (type Item Int32))\n\
         (fn f <(S: Source)> (s &var S) -> S.Item (where S.Item Debug) {(method s take)})"
    );
}

#[test]
fn generic_traits() {
    let src = "trait Convert<T> {\n    fn convert(&self) -> T\n}\n\
               impl Convert<Int32> for Raw<A> { }\n\
               fn f<T, C: Convert<T>>(c: &C) -> T where C: Mix<T, Int32> { c.convert() }\n\
               fn g<C: Convert<List<UInt8, in main>>>(c: &C) { }";
    assert_eq!(
        p(src),
        "(trait Convert <T> (fn convert &self -> T {}))\n\
         (impl (Convert Int32) for Raw <A>)\n\
         (fn f <T (C: (Convert T))> (c &C) -> T (where C (Mix T Int32)) {(method c convert)})\n\
         (fn g <(C: (Convert List<UInt8, in main>))> (c &C) {})"
    );
}

#[test]
fn associated_type_bounds_and_defaults() {
    let src = "trait S {\n    type Output: Debug + Convert<Int32>\n    type Unit = Int32\n    type Both: Copy = Self\n    type Plain\n}";
    assert_eq!(
        p(src),
        "(trait S (type Output (: Debug) (: (Convert Int32))) (type Unit (= Int32)) (type Both (: Copy) (= Self)) (type Plain))"
    );
}

#[test]
fn attribute_arguments_may_be_keywords() {
    assert_eq!(
        p("@budget(stack = 8 KiB, pool = 16 KiB, static = 8 KiB)\nfn f() { }"),
        "@budget(stack = 8KiB, pool = 16KiB, static = 8KiB) (fn f {})"
    );
    assert_eq!(
        p("@ccsds(apid = 0x042, kind = telemetry)\nfn f() { }"),
        "@ccsds(apid = 66, kind = telemetry) (fn f {})"
    );
}

#[test]
fn error_messages() {
    let cases: &[(&str, &[&str])] = &[
        (
            "let x = 1",
            &["error[E0101]: expected an item, found a variable declaration"],
        ),
        ("x + 1", &["error[E0101]: expected an item, found identifier `x`"]),
        (
            "impl Foo { }",
            &["error[E0101]: expected `for` and a type after the trait"],
        ),
        (
            "impl<T> Shape for P<T> { }",
            &["error[E0101]: `impl` takes no parameters before the trait"],
        ),
        (
            "fn f(c: &dyn Convert<Int32>) { }",
            &["error[E0190]: trait objects of generic traits are not supported yet"],
        ),
        (
            "fn f<C: Convert<3>>(c: &C) { }",
            &["error[E0202]: a trait takes only type arguments"],
        ),
        (
            "trait S { const X = 1 }",
            &["error[E0101]: only method signatures and associated types can go in a trait"],
        ),
        (
            "impl S for T { const X = 1 }",
            &["error[E0101]: only functions and associated types can go in `impl`"],
        ),
        (
            "extend T { type X = Int32 }",
            &["error[E0101]: only functions can go in `extend`"],
        ),
        (
            "fn f<T: >(x: T) { }",
            &["error[E0101]: expected a trait name, found `>`"],
        ),
        (
            "fn id<const N>(x: Int32) -> Int32 { x }",
            &["error[E0101]: expected `:`, found `>`"],
        ),
        (
            "struct P { a: Int32, b: Int32 }",
            &["error[E0101]: members are separated by new lines or `;`, not `,`"],
        ),
        (
            "enum E { A { x: Int32 } }",
            &["error[E0190]: variants with named fields are not supported yet"],
        ),
        (
            "fn f(a: Int32, &self) { }",
            &["error[E0101]: `self` must be the first parameter"],
        ),
        ("fn f(x) { }", &["error[E0101]: expected `:`, found `)`"]),
        (
            "fn f() requires x > 0 { }",
            &["error[E0190]: `requires` contracts are not supported yet"],
        ),
        (
            "fn f(x: Int32) { assert x > 0 }",
            &["error[E0190]: `assert` is not supported yet"],
        ),
        (
            "fn f(x: Int32) {\n assert(x > 0, \"positive\")\n assert x < 9, \"small\"\n}",
            &[
                "error[E0190]: `assert` is not supported yet",
                "error[E0190]: `assert` is not supported yet",
            ],
        ),
        ("import a.*", &["error[E0190]: `*` imports are not supported"]),
        (
            "task t every 1 s { }",
            &["error[E0101]: a task must be inside a `system`"],
        ),
        (
            "extend T { const X = 1 }",
            &["error[E0101]: only functions can go in `extend`"],
        ),
        (
            "fn f() { } fn g() { }",
            &["error[E0101]: expected end of line, found keyword `fn`"],
        ),
    ];
    for (src, want) in cases {
        assert_eq!(headlines(src), *want, "{src}");
    }
}

#[test]
fn keyword_as_name_explains_why() {
    let errs = errors("fn f(mode: Mode) { }");
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert!(
        errs[0].contains("help: `mode` is a reserved keyword and can't be used as a name"),
        "{}",
        errs[0]
    );
}

#[test]
fn recovery_resumes_at_the_next_item() {
    let src = "const A = )\n\nstruct S {\n    a Int32\n    b: Int32\n}\n\nsystem Obc {\n    task t every { }\n}\n\nfn ok() { }\nfn bad( { }\nconst Z = 1";
    let heads = headlines(src);
    assert_eq!(heads.len(), 4, "{heads:#?}");
    let file = SourceFile::new("t.ae", src);
    let (tokens, _) = lex(&file);
    let (ast, _) = parse_file(&file, &tokens);
    let printed = print::file(&ast);
    assert!(printed.contains("(struct S (b Int32))"), "{printed}");
    assert!(printed.contains("(fn ok {})"), "{printed}");
    assert!(printed.ends_with("(const Z 1)"), "{printed}");
}

#[test]
fn errors_inside_extend_stay_inside() {
    let src = "extend T {\n    fn a() { let = 1 }\n    fn b() { }\n}\nfn c() { }";
    let heads = headlines(src);
    assert_eq!(heads, ["error[E0101]: expected a pattern, found `=`"]);
    let file = SourceFile::new("t.ae", src);
    let (tokens, _) = lex(&file);
    let (ast, _) = parse_file(&file, &tokens);
    assert_eq!(ast.items.len(), 2, "{}", print::file(&ast));
}

#[test]
fn fuzz_no_panics() {
    let pieces = [
        "fn", "struct", "enum", "extend", "const", "type", "comptime", "assert", "import", "pub", "packet",
        "system", "trait", "impl", "for", "@", "derive", "(", ")", "{", "}", "[", "]", "<", ">", ">>", ",",
        ";", ":", ".", "=", "->", "uses", "self", "&", "var", "let", "a", "B", "1", "5 ms", "\n", "range",
        "..", "*", "requires",
    ];
    let mut seed: u64 = 0x2545_F491_4F6C_DD1D;
    for _ in 0..20_000 {
        let mut src = String::new();
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let len = (seed % 32) as usize;
        for _ in 0..len {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            src.push_str(pieces[(seed % pieces.len() as u64) as usize]);
            src.push(' ');
        }
        let file = SourceFile::new("t.ae", src.clone());
        let (tokens, _) = lex(&file);
        let (_, errors) = parse_file(&file, &tokens);
        for e in &errors {
            let _ = e.render(Some(&src));
        }
    }
}
