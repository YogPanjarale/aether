use aether_syntax::token::{Keyword as K, Number as N, TokenKind as T};
use aether_syntax::units::QuantityKind as Q;
use aether_syntax::{SourceFile, lex};

/// Token kinds of `src`, without the final `Eof`; fails on any error.
fn kinds(src: &str) -> Vec<T> {
    let file = SourceFile::new("t.ae", src);
    let (tokens, errors) = lex(&file);
    let rendered: Vec<String> = errors.iter().map(|e| e.render(Some(src))).collect();
    assert!(
        errors.is_empty(),
        "unexpected errors for {src:?}:\n{}",
        rendered.join("\n")
    );
    assert_eq!(tokens.last().map(|t| &t.kind), Some(&T::Eof));
    tokens
        .into_iter()
        .map(|t| t.kind)
        .filter(|k| *k != T::Eof)
        .collect()
}

/// The rendered errors for `src`.
fn errors(src: &str) -> Vec<String> {
    let file = SourceFile::new("t.ae", src);
    let (_, errors) = lex(&file);
    errors.iter().map(|e| e.render(Some(src))).collect()
}

fn ident(s: &str) -> T {
    T::Ident(s.into())
}

fn quantity(src: &str) -> (N, Q, &'static str) {
    match kinds(src).as_slice() {
        [T::Quantity(n, u)] => (*n, u.kind, u.symbol),
        other => panic!("{src:?} lexed as {other:?}"),
    }
}

#[test]
fn identifiers_keywords_and_contextual_words() {
    assert_eq!(
        kinds("let var_1 _x every owns Self self"),
        vec![
            T::Keyword(K::Let),
            ident("var_1"),
            ident("_x"),
            ident("every"),
            T::Keyword(K::Owns),
            T::Keyword(K::SelfType),
            T::Keyword(K::SelfValue)
        ]
    );
}

#[test]
fn integers() {
    assert_eq!(
        kinds("0 42 1_000_000"),
        vec![
            T::Number(N::Int(0)),
            T::Number(N::Int(42)),
            T::Number(N::Int(1_000_000))
        ]
    );
    assert_eq!(
        kinds("0x4001_2000 0XfF 0b1010"),
        vec![
            T::Number(N::Int(0x4001_2000)),
            T::Number(N::Int(255)),
            T::Number(N::Int(10))
        ]
    );
    assert_eq!(kinds("18446744073709551615"), vec![T::Number(N::Int(u64::MAX))]);
}

#[test]
fn floats() {
    assert_eq!(
        kinds("3.25 1.0e-3 2.5E6 1_000.5"),
        vec![
            T::Number(N::Float(3.25)),
            T::Number(N::Float(1.0e-3)),
            T::Number(N::Float(2.5e6)),
            T::Number(N::Float(1000.5))
        ]
    );
}

#[test]
fn ranges_and_dots_are_not_floats() {
    assert_eq!(
        kinds("0..8"),
        vec![T::Number(N::Int(0)), T::DotDot, T::Number(N::Int(8))]
    );
    assert_eq!(
        kinds("0..=100"),
        vec![T::Number(N::Int(0)), T::DotDotEq, T::Number(N::Int(100))]
    );
    assert_eq!(kinds("1.max"), vec![T::Number(N::Int(1)), T::Dot, ident("max")]);
}

#[test]
fn quantities() {
    assert_eq!(quantity("100 ms"), (N::Int(100), Q::Duration, "ms"));
    assert_eq!(quantity("3.7V"), (N::Float(3.7), Q::Volt, "V"));
    assert_eq!(quantity("21.5\tdegC"), (N::Float(21.5), Q::Celsius, "degC"));
    assert_eq!(quantity("1.0 K"), (N::Float(1.0), Q::TempDelta, "K"));
    assert_eq!(quantity("16 KiB"), (N::Int(16), Q::Bytes, "KiB"));
    assert_eq!(quantity("7.66 km/s"), (N::Float(7.66), Q::MeterPerSecond, "km/s"));
    assert_eq!(quantity("2 m/s"), (N::Int(2), Q::MeterPerSecond, "m/s"));
    assert_eq!(quantity("0x10 B"), (N::Int(16), Q::Bytes, "B"));
    assert_eq!(quantity("500 kg"), (N::Int(500), Q::Kilogram, "kg"));
    assert_eq!(quantity("250 g"), (N::Int(250), Q::Kilogram, "g"));
    assert_eq!(quantity("2.2 kN"), (N::Float(2.2), Q::Newton, "kN"));
    assert_eq!(quantity("1 lbf"), (N::Int(1), Q::Newton, "lbf"));
    assert_eq!(quantity("66000 N*s"), (N::Int(66000), Q::NewtonSecond, "N*s"));
    assert_eq!(quantity("3 kN*s"), (N::Int(3), Q::NewtonSecond, "kN*s"));
    assert_eq!(quantity("100 lbf*s"), (N::Int(100), Q::NewtonSecond, "lbf*s"));
    assert_eq!(
        quantity("9.81 m/s^2"),
        (N::Float(9.81), Q::MeterPerSecondSquared, "m/s^2")
    );
    assert_eq!(quantity("101 kPa"), (N::Int(101), Q::Pascal, "kPa"));
}

#[test]
fn compound_units_need_the_whole_symbol() {
    // `N * s` with spaces is a multiplication.
    assert!(
        matches!(kinds("5 N * s").as_slice(), [T::Quantity(_, u), T::Star, T::Ident(_)] if u.symbol == "N")
    );
    // `N*speed` is newtons times `speed`.
    assert!(
        matches!(kinds("5 N*speed").as_slice(), [T::Quantity(_, u), T::Star, T::Ident(_)] if u.symbol == "N")
    );
    // `m/s^20` is not `m/s^2` followed by `0`.
    assert!(
        matches!(kinds("5 m/s^20").as_slice(), [T::Quantity(_, u), T::Caret, T::Number(N::Int(20))] if u.symbol == "m/s")
    );
}

#[test]
fn quantity_edge_cases() {
    // A division is not a compound unit.
    assert!(
        matches!(kinds("7.66 km / 1 s").as_slice(), [T::Quantity(_, a), T::Slash, T::Quantity(_, b)] if a.symbol == "km" && b.symbol == "s")
    );
    // `m/sec` is metres divided by `sec`.
    assert!(
        matches!(kinds("2 m/sec").as_slice(), [T::Quantity(_, u), T::Slash, T::Ident(_)] if u.symbol == "m")
    );
    // A unit symbol always wins after a number, even if a variable has that name.
    assert!(matches!(kinds("x * 2 m").as_slice(), [_, T::Star, T::Quantity(_, u)] if u.symbol == "m"));
    // Keywords and other words after a number are separate tokens.
    assert_eq!(kinds("0 and"), vec![T::Number(N::Int(0)), T::Keyword(K::And)]);
    assert_eq!(kinds("3 on"), vec![T::Number(N::Int(3)), ident("on")]);
    assert_eq!(kinds("5 lb"), vec![T::Number(N::Int(5)), ident("lb")]);
    // A newline ends the number: the unit must be on the same line.
    assert_eq!(
        kinds("5\nms"),
        vec![T::Number(N::Int(5)), T::Newline, ident("ms")]
    );
    // Units are case-sensitive.
    assert_eq!(kinds("5 MS"), vec![T::Number(N::Int(5)), ident("MS")]);
    // `1e3` without a fraction is a number and a word.
    assert_eq!(kinds("1e3"), vec![T::Number(N::Int(1)), ident("e3")]);
}

#[test]
fn strings_and_chars() {
    assert_eq!(kinds(r#""nominal""#), vec![T::Str("nominal".into())]);
    assert_eq!(kinds(r#""a\n\t\\\"\'\0""#), vec![T::Str("a\n\t\\\"'\0".into())]);
    assert_eq!(kinds(r#""\u{48}\u{1F600}""#), vec![T::Str("H\u{1F600}".into())]);
    assert_eq!(kinds(r#""temp = {t} °C""#), vec![T::Str("temp = {t} °C".into())]);
    assert_eq!(
        kinds(r"'A' '\n' '°' '\u{41}'"),
        vec![T::Char('A'), T::Char('\n'), T::Char('°'), T::Char('A')]
    );
}

#[test]
fn comments_and_newlines() {
    assert_eq!(
        kinds("a // comment\n\n   // another\nb\r\n/// docs here\n//// not docs\nc"),
        vec![
            ident("a"),
            T::Newline,
            ident("b"),
            T::Newline,
            T::DocComment("docs here".into()),
            T::Newline,
            ident("c")
        ]
    );
    assert_eq!(kinds("///\n"), vec![T::DocComment(String::new()), T::Newline]);
}

#[test]
fn punctuation() {
    let src = "( ) [ ] { } , ; : . .. ..= = == != < <= > >= + - * / % & | ^ ~ << >> += -= *= /= -> => ? @ #";
    let all = kinds(src);
    let texts: Vec<&str> = all.iter().map(|k| k.punct_text().expect("punctuation")).collect();
    assert_eq!(texts.join(" "), src);
}

#[test]
fn generics_close_with_shr() {
    // The parser splits `>>` when it closes two generic argument lists.
    assert_eq!(kinds("Owned<T>>").last(), Some(&T::Shr));
}

#[test]
fn byte_order_mark_is_skipped() {
    assert_eq!(kinds("\u{feff}fn"), vec![T::Keyword(K::Fn)]);
}

#[test]
fn spans() {
    let file = SourceFile::new("t.ae", "let v = 3.3 V\n");
    let (tokens, _) = lex(&file);
    let texts: Vec<&str> = tokens.iter().map(|t| file.slice(t.span)).collect();
    assert_eq!(texts, ["let", "v", "=", "3.3 V", "\n", ""]);
}

// ---- errors ----------------------------------------------------------------

fn single_error(src: &str) -> String {
    let errs = errors(src);
    assert_eq!(
        errs.len(),
        1,
        "expected one error for {src:?}, got:\n{}",
        errs.join("\n")
    );
    errs.into_iter().next().unwrap()
}

#[test]
fn error_codes_and_messages() {
    let cases: &[(&str, &str)] = &[
        ("$", "error[E0101]: unexpected character `$`"),
        ("a && b", "error[E0101]: `&&` is not an operator"),
        ("a || b", "error[E0101]: `||` is not an operator"),
        ("!a", "error[E0101]: unexpected character `!`"),
        ("/* c */", "error[E0101]: block comments are not supported"),
        (
            "tempé",
            "error[E0101]: identifier `tempé` contains non-ASCII characters",
        ),
        ("21.5 °C", "error[E0101]: unexpected character `°`"),
        (
            "18446744073709551616",
            "error[E0102]: integer literal is too large",
        ),
        ("1__000", "error[E0102]: invalid number"),
        ("1_", "error[E0102]: invalid number"),
        ("0x", "error[E0102]: `0x` needs at least one digit"),
        ("0b102", "error[E0102]: invalid binary literal"),
        ("0xFG", "error[E0102]: invalid hex literal"),
        (r#""\q""#, "error[E0102]: unknown escape `\\q`"),
        (r#""\u{110000}""#, "error[E0102]: invalid unicode escape"),
        (r#""\u41""#, "error[E0102]: invalid unicode escape"),
        ("''", "error[E0102]: empty character literal"),
        (
            "'ab'",
            "error[E0102]: character literal holds more than one character",
        ),
        ("\"abc", "error[E0103]: unterminated string"),
        ("\"abc\\\nx", "error[E0103]: unterminated string"),
        ("'a", "error[E0103]: unterminated character literal"),
        (
            r#"hex"DEAD""#,
            "error[E0190]: tagged literals are not supported yet",
        ),
    ];
    for (src, headline) in cases {
        let err = single_error(src);
        assert_eq!(err.lines().next(), Some(*headline), "for {src:?}:\n{err}");
    }
}

#[test]
fn error_rendering() {
    assert_eq!(
        single_error("let s = \"abc\nlet t = 1"),
        "error[E0103]: unterminated string\n --> t.ae:1:9\n  |\n1 | let s = \"abc\n  |         ^ this string has no closing `\"`\n  |\nhelp: strings end on the line they start\n"
    );
    assert_eq!(
        single_error("if a && b {}"),
        "error[E0101]: `&&` is not an operator\n --> t.ae:1:6\n  |\n1 | if a && b {}\n  |      ^^\n  |\nhelp: Aether's boolean operators are words: use `and`\n"
    );
}

#[test]
fn lexing_recovers_after_errors() {
    let file = SourceFile::new("t.ae", "let a = $ 1\nlet b = \"open\nlet c = 0xZZ\nlet d = 4");
    let (tokens, errors) = lex(&file);
    assert_eq!(errors.len(), 3);
    let idents: Vec<&str> = tokens
        .iter()
        .filter_map(|t| match &t.kind {
            T::Ident(s) => Some(s.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(idents, ["a", "b", "c", "d"], "every line's binding survives");
    assert!(tokens.iter().any(|t| t.kind == T::Number(N::Int(4))));
}

// ---- whole programs -----------------------------------------------------------

#[test]
fn the_demo_program_lexes_cleanly() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/obc/src");
    let mut count = 0;
    for entry in std::fs::read_dir(&dir).expect("examples/obc/src") {
        let path = entry.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        let tokens = kinds(&text);
        assert!(tokens.len() > 20, "{} lexed to almost nothing", path.display());
        count += 1;
    }
    assert_eq!(count, 5);
}

#[test]
fn never_panics() {
    // Deterministic pseudo-random input, biased toward tricky characters.
    let alphabet: Vec<char> = "ab_0123456789xXeE.+-*/=<>!&|\"'\\{}()[]#@ \t\n\r°é😀u;:,msVKdegCkm"
        .chars()
        .collect();
    let mut state: u64 = 0x2545_F491_4F6C_DD1D;
    for _ in 0..20_000 {
        let mut src = String::new();
        let len = (state % 24) as usize;
        for _ in 0..len {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            src.push(alphabet[(state % alphabet.len() as u64) as usize]);
        }
        let file = SourceFile::new("f.ae", src.clone());
        let (tokens, errors) = lex(&file);
        assert_eq!(tokens.last().map(|t| &t.kind), Some(&T::Eof), "{src:?}");
        for t in &tokens {
            let _ = file.slice(t.span); // spans are on char boundaries
        }
        for e in &errors {
            let _ = e.render(Some(&src));
        }
    }
}

#[test]
fn rejected_literals_leave_an_error_token() {
    for src in [
        "0xFG",
        "1__0",
        "99999999999999999999999",
        "''",
        "'ab'",
        "'\\q'",
        "hex\"00\"",
        "'x",
    ] {
        let file = SourceFile::new("t.ae", src);
        let (tokens, errors) = lex(&file);
        assert_eq!(errors.len(), 1, "{src}");
        assert!(tokens.iter().any(|t| t.kind == T::Error), "{src}: {tokens:?}");
    }
    // A block comment is skipped whole; one spanning lines still ends the line.
    let file = SourceFile::new("t.ae", "a /* x\ny */ b");
    let (tokens, _) = lex(&file);
    let kinds: Vec<_> = tokens.into_iter().map(|t| t.kind).collect();
    assert_eq!(kinds, [ident("a"), T::Newline, ident("b"), T::Eof]);
}
