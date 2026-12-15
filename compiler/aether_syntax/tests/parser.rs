use aether_syntax::{SourceFile, lex, parse_stmts, print};

/// Parses `src` as statements and prints them; fails on any error.
fn p(src: &str) -> String {
    let file = SourceFile::new("t.ae", src);
    let (tokens, lex_errors) = lex(&file);
    assert!(lex_errors.is_empty(), "lexer errors for {src:?}");
    let (stmts, errors) = parse_stmts(&file, &tokens);
    let rendered: Vec<String> = errors.iter().map(|e| e.render(Some(src))).collect();
    assert!(
        errors.is_empty(),
        "unexpected errors for {src:?}:\n{}",
        rendered.join("\n")
    );
    print::stmts(&stmts)
}

/// The rendered parse errors for `src`.
fn errors(src: &str) -> Vec<String> {
    let file = SourceFile::new("t.ae", src);
    let (tokens, _) = lex(&file);
    let (_, errors) = parse_stmts(&file, &tokens);
    errors.iter().map(|e| e.render(Some(src))).collect()
}

fn headlines(src: &str) -> Vec<String> {
    errors(src)
        .iter()
        .map(|e| e.lines().next().unwrap_or("").to_string())
        .collect()
}

#[test]
fn precedence() {
    let cases = [
        ("a + b * c", "(+ a (* b c))"),
        ("a * b + c", "(+ (* a b) c)"),
        ("a - b - c", "(- (- a b) c)"),
        ("a or b and c", "(or a (and b c))"),
        ("not a and b", "(and (not a) b)"),
        ("a < b and c == d", "(and (< a b) (== c d))"),
        ("a | b ^ c & d", "(| a (^ b (& c d)))"),
        ("a << 2 + 1", "(<< a (+ 2 1))"),
        ("x & 0xFF == 0", "(== (& x 255) 0)"),
        ("-a * b", "(* (- a) b)"),
        ("-x as Int32 + 1", "(+ (as (- x) Int32) 1)"),
        ("a.b.c(1).d", "(. (method (. a b) c 1) d)"),
        ("f(x)?.y", "(. (? (call f x)) y)"),
        ("*p + 1", "(+ (* p) 1)"),
        ("&var buf[0]", "(&var (index buf 0))"),
        ("1.0 / 10 Hz", "(/ 1.0 10Hz)"),
        ("~mask & bits", "(& (~ mask) bits)"),
        ("(a + b) * c", "(* (paren (+ a b)) c)"),
    ];
    for (src, want) in cases {
        assert_eq!(p(src), want, "{src}");
    }
}

#[test]
fn literals_and_compound_expressions() {
    let cases = [
        ("100 ms", "100ms"),
        ("3.7 V", "3.7V"),
        ("\"hi\"", "\"hi\""),
        ("'x'", "'x'"),
        ("true", "true"),
        ("self.count", "(. self count)"),
        (".Nominal", ".Nominal"),
        ("()", "(tuple)"),
        ("(a, b)", "(tuple a b)"),
        ("(a,)", "(tuple a)"),
        ("[1, 2, 3]", "[1, 2, 3]"),
        ("[0; 16]", "[0; 16]"),
        ("[]", "[]"),
        ("buf[2..len]", "(index buf (.. 2 len))"),
        ("buf[..=3]", "(index buf (..= _ 3))"),
        ("buf[4..]", "(index buf (.. 4 _))"),
        ("f(a, full_scale: 3.3 V)", "(call f a full_scale: 3.3V)"),
        (
            "Reading { temp, battery: 3.9 V }",
            "(struct Reading temp battery: 3.9V)",
        ),
        ("Point {}", "(struct Point)"),
        (
            "core.time.Instant { ticks: 0 }",
            "(struct (. (. core time) Instant) ticks: 0)",
        ),
        ("x as UInt8", "(as x UInt8)"),
    ];
    for (src, want) in cases {
        assert_eq!(p(src), want, "{src}");
    }
}

#[test]
fn statements() {
    let cases = [
        ("let x = 5", "(let x 5)"),
        ("var n: UInt32 = 0", "(var n : UInt32 0)"),
        (
            "let _ = frames.tx.send(f)",
            "(let _ (method (. frames tx) send f))",
        ),
        ("let (a, b) = pair", "(let (tuple a b) pair)"),
        (
            "let Some(frame) = frames.take(init) else { return }",
            "(let (Some frame) (method frames take init) else {(return)})",
        ),
        ("n += 1", "(+= n 1)"),
        ("self.buf[i] = b", "(= (index (. self buf) i) b)"),
        ("break", "(break)"),
        ("break n * 2", "(break (* n 2))"),
        ("return", "(return)"),
        ("return Ok(v)", "(return (call Ok v))"),
        ("raise ArithmeticFault", "(raise ArithmeticFault)"),
        ("continue", "(continue)"),
        ("a; b", "a\nb"),
    ];
    for (src, want) in cases {
        assert_eq!(p(src), want, "{src}");
    }
}

#[test]
fn control_flow() {
    let cases = [
        ("if a { b } else { c }", "(if a {b} else {c})"),
        (
            "if a { b } else if c { d } else { e }",
            "(if a {b} else (if c {d} else {e}))",
        ),
        ("if let Some(x) = opt { x }", "(if (let (Some x) opt) {x})"),
        ("if x == Point { y }", "(if (== x Point) {y})"),
        (
            "while i < n bound 64 { i += 1 }",
            "(while (< i n) bound 64 {(+= i 1)})",
        ),
        ("while busy() { }", "(while (call busy) {})"),
        ("loop { break 1 }", "(loop {(break 1)})"),
        ("for i in 0..n { sum += i }", "(for i (.. 0 n) {(+= sum i)})"),
        ("for r in &window { }", "(for r (& window) {})"),
        ("for (i, x) in pairs { }", "(for (tuple i x) pairs {})"),
    ];
    for (src, want) in cases {
        assert_eq!(p(src), want, "{src}");
    }
}

#[test]
fn match_arms_and_patterns() {
    let src = "match m {
    .Nominal => 1
    .Safe(reason) if reason > 3 => 2,
    Mode.Fault(code) => { log(code) }
    0..=9 | 20 => 3
    -1 => 4
    Reading { temp, battery: v, .. } => 5
    (a, _) => 6
    var x => x
    None => 0
}";
    assert_eq!(
        p(src),
        "(match m [.Nominal => 1] [(.Safe reason) if (> reason 3) => 2] [(Mode.Fault code) => {(call log code)}] \
         [(| (..= 0 9) 20) => 3] [(- 1) => 4] [({} Reading temp battery: v ..) => 5] [(tuple a _) => 6] \
         [(var x) => x] [None => 0])"
    );
    assert_eq!(p("match x { }"), "(match x)");
    assert_eq!(
        p("match x { 'a' => 1; \"s\" => 2 }"),
        "(match x ['a' => 1] [\"s\" => 2])"
    );
}

#[test]
fn types() {
    let cases = [
        (
            "let c: Channel<Reading, capacity = 16, overflow = drop_oldest> = x",
            "Channel<Reading, capacity = 16, overflow = drop_oldest>",
        ),
        (
            "let c: Channel<Owned<TelemetryFrame>, capacity = 8> = x",
            "Channel<Owned<TelemetryFrame>, capacity = 8>",
        ),
        ("let v: Vec<Vec<UInt8>> = x", "Vec<Vec<UInt8>>"),
        ("let p: Pool<TelemetryFrame, 32> = x", "Pool<TelemetryFrame, 32>"),
        ("let a: [UInt8; 4] = x", "[UInt8; 4]"),
        ("let s: &[UInt8] = x", "&[UInt8]"),
        ("let r: &var Adc = x", "&var Adc"),
        ("let h: Housekeeping? = x", "Housekeeping?"),
        ("let t: (UInt8, Bool) = x", "(UInt8, Bool)"),
        ("let ch: UInt8 range 0..19 = x", "(UInt8 range 0 .. 19)"),
        ("let i: core.time.Instant = x", "core.time.Instant"),
    ];
    for (src, want) in cases {
        let got = p(src);
        let ty = got
            .split(" : ")
            .nth(1)
            .and_then(|r| r.strip_suffix(" x)"))
            .unwrap_or(&got);
        assert_eq!(ty, want, "{src}");
    }
}

#[test]
fn newlines() {
    // A newline ends a statement.
    assert_eq!(p("a\nb"), "a\nb");
    assert_eq!(p("a\n-b"), "a\n(- b)");
    // Inside () and [] newlines are ignored.
    assert_eq!(p("f(\n  a,\n  b\n)"), "(call f a b)");
    assert_eq!(p("[\n1,\n2,\n]"), "[1, 2]");
    // After a token that can't end a statement.
    assert_eq!(p("a +\n b"), "(+ a b)");
    assert_eq!(p("a and\n b"), "(and a b)");
    assert_eq!(p("a >\n b"), "(> a b)");
    assert_eq!(p("let x =\n 5"), "(let x 5)");
    assert_eq!(p("a.\nb"), "(. a b)");
    // Before `else`.
    assert_eq!(p("if a {\n b\n}\nelse {\n c\n}"), "(if a {b} else {c})");
    // Blocks keep newlines significant, even inside parentheses.
    assert_eq!(p("f({\n a\n b\n})"), "(call f {a; b})");
    // Struct literals span lines.
    assert_eq!(p("R {\n a: 1,\n b\n}"), "(struct R a: 1 b)");
    // Doc comments between statements are skipped.
    assert_eq!(p("a\n/// doc\nb"), "a\nb");
}

#[test]
fn error_messages() {
    let cases: &[(&str, &[&str])] = &[
        (
            "a < b < c",
            &["error[E0101]: comparison operators cannot be chained"],
        ),
        ("let = 5", &["error[E0101]: expected a pattern, found `=`"]),
        ("let x 5", &["error[E0101]: expected `=`, found a number"]),
        (
            "f(a b)",
            &["error[E0101]: expected `,` or `)`, found identifier `b`"],
        ),
        (
            "a b",
            &["error[E0101]: expected end of line, found identifier `b`"],
        ),
        ("x = )", &["error[E0101]: expected an expression, found `)`"]),
        ("if a b", &["error[E0101]: expected `{`, found identifier `b`"]),
        ("#emit(x)", &["error[E0190]: macros are not supported yet"]),
        (
            "match x { 1 2 }",
            &["error[E0101]: expected `=>`, found a number"],
        ),
        (
            "(1 + 2",
            &["error[E0101]: expected `,` or `)`, found end of file"],
        ),
    ];
    for (src, want) in cases {
        assert_eq!(headlines(src), *want, "{src}");
    }
}

#[test]
fn unknown_unit_gets_help() {
    let errs = errors("let m = 5 kg");
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert!(
        errs[0].starts_with("error[E0101]: expected end of line, found identifier `kg`"),
        "{}",
        errs[0]
    );
    assert!(
        errs[0].contains("help: `kg` is not a unit; units in M1 are ns, us, ms"),
        "{}",
        errs[0]
    );
    // On the next line it is just a new statement.
    assert_eq!(p("let m = 5\nkg"), "(let m 5)\nkg");
}

#[test]
fn rendering() {
    let errs = errors("let x = a +\n");
    assert_eq!(
        errs,
        [
            "error[E0101]: expected an expression, found end of file\n --> t.ae:2:1\n  |\n2 |\n  | ^ expected an expression\n"
        ]
    );
}

#[test]
fn recovery_reports_each_mistake_once() {
    let src = "let a = )\nlet b = 2\nf(1 2)\nlet c = 3 4\nok()";
    let heads = headlines(src);
    assert_eq!(heads.len(), 3, "{heads:?}");
    // Statements after the errors are still parsed.
    let file = SourceFile::new("t.ae", src);
    let (tokens, _) = lex(&file);
    let (stmts, _) = parse_stmts(&file, &tokens);
    let printed = print::stmts(&stmts);
    assert!(
        printed.contains("(let b 2)") && printed.ends_with("(call ok)"),
        "{printed}"
    );
}

#[test]
fn missing_brace_inside_block_recovers_at_the_close() {
    let heads = headlines("if a {\n let = 1\n b\n}\nc");
    assert_eq!(heads, ["error[E0101]: expected a pattern, found `=`"]);
}

#[test]
fn spans_cover_the_expression() {
    let src = "x = foo.bar(1, 2) + 3";
    let file = SourceFile::new("t.ae", src);
    let (tokens, _) = lex(&file);
    let (stmts, errors) = parse_stmts(&file, &tokens);
    assert!(errors.is_empty());
    assert_eq!(file.slice(stmts[0].span), src);
    let aether_syntax::ast::StmtKind::Assign { value, .. } = &stmts[0].kind else {
        panic!()
    };
    assert_eq!(file.slice(value.span), "foo.bar(1, 2) + 3");
}

/// Random token soup must never panic or hang, and every error must render.
#[test]
fn fuzz_no_panics() {
    let pieces = [
        "a", "b", "1", "2.5", "3 ms", "\"s\"", "'c'", "(", ")", "[", "]", "{", "}", ",", ";", ":", ".", "..",
        "..=", "=", "==", "<", ">", ">>", "+", "-", "*", "/", "&", "|", "?", "@", "#", "->", "=>", "\n",
        "let", "var", "if", "else", "match", "for", "in", "while", "bound", "loop", "break", "return",
        "raise", "not", "and", "as", "self", "Self", "true", "_", "Vec", "range", " ",
    ];
    let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
    for _ in 0..20_000 {
        let mut src = String::new();
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let len = (seed % 24) as usize;
        for _ in 0..len {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            src.push_str(pieces[(seed % pieces.len() as u64) as usize]);
            src.push(' ');
        }
        let file = SourceFile::new("t.ae", src.clone());
        let (tokens, _) = lex(&file);
        let (_, errors) = parse_stmts(&file, &tokens);
        for e in &errors {
            let _ = e.render(Some(&src));
        }
    }
}

#[test]
fn features_outside_m1_get_one_clear_error() {
    let cases: &[(&str, &[&str])] = &[
        (
            "let n = size_of<Reading>() == 16",
            &["error[E0190]: explicit type arguments are not supported yet"],
        ),
        (
            "let x = a < b < c < d",
            &["error[E0101]: comparison operators cannot be chained"],
        ),
    ];
    for (src, want) in cases {
        assert_eq!(headlines(src), *want, "{src}");
    }
}

/// Closures and function types (SPEC F.9).
#[test]
fn closures() {
    let cases: &[(&str, &str)] = &[
        ("f(|x| x + 1, done)", "(call f (closure (x) (+ x 1)) done)"),
        ("g(|| 3)", "(call g (closure () 3))"),
        (
            "let h = |a: Int32, b| a * b",
            "(let h (closure (a: Int32 b) (* a b)))",
        ),
        (
            "xs.each(|x| -> Int32 { x })",
            "(method xs each (closure (x) -> Int32 {x}))",
        ),
        (
            "status.with(|s| s.dropped += 1)",
            "(method status with (closure (s) {(+= (. s dropped) 1)}))",
        ),
    ];
    for (src, want) in cases {
        let file = SourceFile::new("t.ae", *src);
        let (tokens, _) = lex(&file);
        let (stmts, diags) = parse_stmts(&file, &tokens);
        assert!(diags.is_empty(), "{src}: {diags:?}");
        assert_eq!(print::stmts(&stmts), *want, "{src}");
    }
}
