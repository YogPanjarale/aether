use aether_resolve::{MemoryFs, RealFs, check, dump::dump};
use aether_syntax::SourceFile;

/// Loads and resolves in-memory files; the first is the entry. Returns the
/// name dump and each diagnostic's headline and location.
fn run(files: &[(&str, &str)]) -> (String, Vec<String>) {
    let mut fs = MemoryFs::default();
    for (path, text) in &files[1..] {
        fs.0.insert(path.to_string(), text.to_string());
    }
    let (path, text) = files[0];
    let (program, res, diags) = check(SourceFile::new(path, text), &fs);
    let listing = res.map(|r| dump(&program, &r)).unwrap_or_default();
    let errors = diags
        .iter()
        .map(|d| {
            let mut s = format!("{}: {}", d.code.unwrap_or("-"), d.message);
            if let (Some(f), Some(l)) = (&d.file, d.main_label()) {
                s.push_str(&format!(" @ {f}:{}:{} ({})", l.line, l.column, l.text));
            }
            for h in &d.help {
                s.push_str(&format!(" help: {h}"));
            }
            s
        })
        .collect();
    (listing, errors)
}

fn one(src: &str) -> (String, Vec<String>) {
    run(&[("main.ae", src)])
}

fn errors(src: &str) -> Vec<String> {
    one(src).1
}

fn assert_clean(src: &str) -> String {
    let (listing, errs) = one(src);
    assert!(errs.is_empty(), "unexpected errors: {errs:#?}");
    listing
}

#[test]
fn the_demo_resolves() {
    let entry = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/obc/src/main.ae");
    let text = std::fs::read_to_string(entry).unwrap();
    let (program, res, diags) = check(SourceFile::new(entry.replace('\\', "/"), text), &RealFs);
    assert!(diags.is_empty(), "{diags:#?}");
    assert_eq!(program.files.len(), 5);
    assert!(res.is_some());
}

#[test]
fn items_can_be_used_before_they_are_declared() {
    let listing =
        assert_clean("fn a() -> UInt8 { b() + LIMIT }\nfn b() -> UInt8 { 1 }\nconst LIMIT: UInt8 = 2");
    assert!(listing.contains("1:19 b -> function main.b"), "{listing}");
    assert!(listing.contains("1:25 LIMIT -> constant main.LIMIT"), "{listing}");
}

#[test]
fn unknown_names_suggest_a_similar_one() {
    assert_eq!(
        errors("fn f() -> UInt8 {\n    let total = 1\n    totl\n}"),
        [
            "E0111: cannot find `totl` in this scope @ main.ae:3:5 (not found) help: a similar name exists: `total`"
        ]
    );
    assert_eq!(
        errors("fn f(x: Uint8) { }"),
        [
            "E0111: cannot find type `Uint8` in this scope @ main.ae:1:9 (not found) help: a similar name exists: `UInt8`"
        ]
    );
    // Nothing close: no help.
    assert_eq!(
        errors("fn f() { zzzzzz }"),
        ["E0111: cannot find `zzzzzz` in this scope @ main.ae:1:10 (not found)"]
    );
}

#[test]
fn shadowing_and_block_scopes() {
    let listing =
        assert_clean("fn f() -> UInt8 {\n    let x = 1\n    let x = x + 1\n    { let y = x }\n    x\n}");
    // The second `x` is declared at 3:9, and its initializer uses the first.
    assert!(listing.contains("3:13 x -> let x (2:9)"), "{listing}");
    assert!(listing.contains("5:5 x -> let x (3:9)"), "{listing}");
    // `y` is gone after its block.
    assert_eq!(
        errors("fn f() -> UInt8 {\n    { let y = 1 }\n    y\n}"),
        ["E0111: cannot find `y` in this scope @ main.ae:3:5 (not found)"]
    );
}

#[test]
fn if_let_match_for_and_let_else_scopes() {
    assert_clean(
        "fn f(o: UInt8?) -> UInt8 {\n    if let Some(v) = o { v } else { 0 }\n}\n\
         fn g(o: UInt8?) -> UInt8 {\n    match o {\n        Some(v) if v > 1 => v\n        _ => 0\n    }\n}\n\
         fn h(a: [UInt8; 4]) -> UInt8 {\n    var t: UInt8 = 0\n    for x in a { t += x }\n    t\n}",
    );
    // An `if let` binding isn't visible in `else` or after the `if`.
    assert_eq!(
        errors("fn f(o: UInt8?) -> UInt8 {\n    if let Some(v) = o { v } else { v }\n}"),
        ["E0111: cannot find `v` in this scope @ main.ae:2:37 (not found)"]
    );
    // The `else` of `let ... else` can't see the pattern's names.
    assert_eq!(
        errors("fn f(o: UInt8?) -> UInt8 {\n    let Some(v) = o else { return v }\n    v\n}"),
        ["E0111: cannot find `v` in this scope @ main.ae:2:35 (not found)"]
    );
}

#[test]
fn constants_and_prelude_variants_in_patterns() {
    let listing = assert_clean(
        "const LIMIT: UInt8 = 9\nfn f(o: UInt8?) -> UInt8 {\n    match o {\n        None => 0\n        Some(LIMIT) => 1\n        Some(y) => y\n    }\n}",
    );
    assert!(listing.contains("4:9 None -> prelude variant None"), "{listing}");
    assert!(listing.contains("5:14 LIMIT -> constant main.LIMIT"), "{listing}");
    assert!(listing.contains("6:14 y -> declares let y"), "{listing}");
}

#[test]
fn or_patterns_bind_the_same_name_once() {
    assert_clean(
        "enum E { A(UInt8)\n B(UInt8) }\nfn f(e: E) -> UInt8 {\n    match e {\n        .A(v) | .B(v) => v\n    }\n}",
    );
    assert_eq!(
        errors("fn f(p: (UInt8, UInt8)) {\n    let (a, a) = p\n}"),
        ["E0113: the binding `a` is defined more than once @ main.ae:2:13 (defined again here)"]
    );
}

#[test]
fn duplicate_definitions() {
    let cases: &[(&str, &str)] = &[
        (
            "fn f() { }\nfn f() { }",
            "E0113: the name `f` is defined more than once @ main.ae:2:4 (defined again here)",
        ),
        (
            "fn f(a: UInt8, a: UInt8) { }",
            "E0113: the parameter `a` is defined more than once @ main.ae:1:16 (defined again here)",
        ),
        (
            "struct S {\n    a: UInt8\n    a: UInt8\n}",
            "E0113: the field `a` is defined more than once @ main.ae:3:5 (defined again here)",
        ),
        (
            "enum E { A; A }",
            "E0113: the variant `A` is defined more than once @ main.ae:1:13 (defined again here)",
        ),
        (
            "struct T { }\nextend T {\n    fn a() { }\n    fn a() { }\n}",
            "E0113: the method `a` is defined more than once @ main.ae:4:8 (defined again here)",
        ),
    ];
    for (src, want) in cases {
        assert_eq!(errors(src), [*want], "{src}");
    }
}

#[test]
fn duplicates_report_the_first_definition_too() {
    let file = SourceFile::new("main.ae", "const A = 1\nconst A = 2");
    let (_, _, diags) = check(file, &MemoryFs::default());
    assert_eq!(diags.len(), 1);
    let rendered = diags[0].render(Some("const A = 1\nconst A = 2"));
    assert!(rendered.contains("first defined here"), "{rendered}");
}

const SENSORS: &str =
    "pub fn read() -> UInt8 { helper() }\nfn helper() -> UInt8 { 1 }\npub struct Reading { }";

#[test]
fn imports_bind_modules_and_items() {
    let (listing, errs) = run(&[
        (
            "src/main.ae",
            "import sensors\nimport sensors.{Reading}\nfn f() -> UInt8 { sensors.read() }",
        ),
        ("src/sensors.ae", SENSORS),
    ]);
    assert!(errs.is_empty(), "{errs:#?}");
    assert!(listing.contains("--- src/sensors.ae"), "{listing}");
    assert!(
        listing.contains("3:27 read -> function sensors.read"),
        "{listing}"
    );
    assert!(
        listing.contains("2:17 Reading -> struct sensors.Reading"),
        "{listing}"
    );
}

#[test]
fn import_errors() {
    let files = |main: &'static str| [("main.ae", main), ("sensors.ae", SENSORS)];
    assert_eq!(
        run(&files("import nope")).1,
        ["E0112: cannot find module `nope` @ main.ae:1:8 (no file `nope.ae`)"]
    );
    assert_eq!(
        run(&files("import sensors.{Reding}")).1,
        [
            "E0112: cannot find `Reding` in module `sensors` @ main.ae:1:17 (not found) help: a similar name exists: `Reading`"
        ]
    );
    assert_eq!(
        run(&files("import sensors.{helper}")).1,
        [
            "E0114: function `helper` is private @ main.ae:1:17 (private to module `sensors`) help: mark it `pub` in `sensors` to use it from other modules"
        ]
    );
    assert_eq!(
        run(&files("import sensors\nfn f() -> UInt8 { sensors.helper() }")).1,
        [
            "E0114: function `helper` is private @ main.ae:2:27 (private to module `sensors`) help: mark it `pub` in `sensors` to use it from other modules"
        ]
    );
    assert_eq!(
        run(&files("import sensors\nfn f() -> UInt8 { sensors.raed() }")).1,
        [
            "E0111: cannot find `raed` in module `sensors` @ main.ae:2:27 (not found) help: a similar name exists: `read`"
        ]
    );
    assert_eq!(
        run(&files("import sensors\nconst sensors = 1")).1,
        ["E0113: the name `sensors` is defined more than once @ main.ae:2:7 (defined again here)"]
    );
}

#[test]
fn a_failed_import_causes_no_more_errors() {
    assert_eq!(
        errors("import nope.{Thing}\nfn f(t: Thing) -> UInt8 { nope_fn() }").len(),
        2,
        "the missing module, and `nope_fn`; not `Thing`"
    );
}

#[test]
fn import_cycles_are_fine() {
    let (_, errs) = run(&[
        ("a.ae", "import b\npub fn fa() -> UInt8 { b.fb() }"),
        (
            "b.ae",
            "import a\npub fn fb() -> UInt8 { 1 }\nfn g() -> UInt8 { a.fa() }",
        ),
    ]);
    assert!(errs.is_empty(), "{errs:#?}");
}

#[test]
fn errors_in_imported_files_name_that_file() {
    let (_, errs) = run(&[
        ("src/main.ae", "import util"),
        ("src/util.ae", "fn f() { missing }"),
    ]);
    assert_eq!(
        errs,
        ["E0111: cannot find `missing` in this scope @ src/util.ae:1:10 (not found)"]
    );
    let (_, errs) = run(&[("src/main.ae", "import util"), ("src/util.ae", "fn f( { }")]);
    assert_eq!(errs.len(), 1);
    assert!(errs[0].contains("@ src/util.ae:1:7"), "{errs:?}");
}

#[test]
fn standard_modules() {
    let listing = assert_clean(
        "import boards.SimSat\nimport boards.SimSat.{Adc}\nfn f(a: &var Adc, b: SimSat.Uart) { }",
    );
    assert!(
        listing.contains("3:29 Uart -> built-in type boards.SimSat.Uart"),
        "{listing}"
    );
    assert_eq!(
        errors("import boards.Pico"),
        ["E0112: there is no standard module `boards.Pico` @ main.ae:1:8 (not a standard module)"]
    );
    let (_, errs) = run(&[("main.ae", "import boards.SimSat"), ("boards/SimSat.ae", "")]);
    assert_eq!(
        errs,
        [
            "E0112: `boards.SimSat` is the name of a standard module @ main.ae:1:8 (imports the standard module)"
        ]
    );
}

#[test]
fn names_that_are_not_types() {
    assert_eq!(
        errors("fn read() { }\nfn f(x: read) { }"),
        ["E0111: `read` is not a type @ main.ae:2:9 (this is a function)"]
    );
    assert_eq!(
        errors("import boards.SimSat\nfn f(x: SimSat) { }"),
        ["E0111: `SimSat` is not a type @ main.ae:2:9 (this is a module)"]
    );
}

#[test]
fn self_and_extend() {
    assert_clean(
        "struct T { n: UInt8 }\nextend T {\n    fn get(&self) -> UInt8 { self.n }\n    fn new() -> Self { T { n: 0 } }\n}",
    );
    assert_eq!(
        errors("fn f() -> UInt8 { self.n }"),
        ["E0111: `self` is only available in methods @ main.ae:1:19 (not inside a method)"]
    );
    assert_eq!(
        errors("struct T { }\nextend T {\n    fn f() -> UInt8 { self.n }\n}"),
        ["E0111: `self` is only available in methods @ main.ae:3:23 (not inside a method)"]
    );
    assert_eq!(
        errors("fn f() -> Self { }"),
        [
            "E0111: `Self` is only available inside `extend`, `impl` and traits @ main.ae:1:11 (not inside `extend`, `impl` or a trait)"
        ]
    );
    assert_eq!(
        errors("extend Missing { }"),
        ["E0111: cannot find type `Missing` in this module @ main.ae:1:8 (not found)"]
    );
    let (_, errs) = run(&[
        ("main.ae", "import types.{T}\nextend T { }"),
        ("types.ae", "pub struct T { }"),
    ]);
    assert_eq!(
        errs,
        [
            "E0190: `extend` on a type from another module is not supported yet @ main.ae:2:8 (declared outside this module)"
        ]
    );
}

const SYSTEM: &str = "import boards.SimSat
system S {
    board = SimSat.take()
    channel data: Channel<UInt8, capacity = 4, overflow = reject>
    pool slots: Pool<UInt8, 4>
    task a every 10 ms
        owns adc = board.adc1
        state n: UInt8 = 0
    {
        n += 1
        let _ = data.tx.try_send(n)
        let _ = slots.take(1)
    }
    task b on data.rx min_interval 10 ms { let x = data.rx.take() }
}";

#[test]
fn systems_and_tasks() {
    let listing = assert_clean(SYSTEM);
    for want in [
        "7:20 board -> board",
        "10:9 n -> state n (8:15)",
        "11:17 data -> channel data (4:13)",
        "12:17 slots -> pool slots (5:10)",
        "14:15 data -> channel data (4:13)",
    ] {
        assert!(listing.contains(want), "missing `{want}` in\n{listing}");
    }
}

#[test]
fn system_errors() {
    let with = |from: &str, to: &str| errors(&SYSTEM.replacen(from, to, 1));
    assert_eq!(
        with("n += 1", "let p = board.uart1"),
        [
            "E0190: using `board` in a task body is not supported yet @ main.ae:10:17 (not available in M1) help: take the peripheral with `owns` in the task header"
        ]
    );
    assert_eq!(
        with("on data.rx", "on dat.rx"),
        [
            "E0111: there is no channel `dat` in this system @ main.ae:14:15 (not a channel of this system) help: a similar name exists: `data`"
        ]
    );
    assert_eq!(
        with("on data.rx", "on slots.rx"),
        [
            "E0111: `slots` is a pool, not a channel @ main.ae:14:15 (a task can only be released by a channel)"
        ]
    );
    assert_eq!(
        with("task b", "task a"),
        ["E0113: the task `a` is defined more than once @ main.ae:14:10 (defined again here)"]
    );
    assert_eq!(
        with("owns adc", "owns n"),
        ["E0113: the name `n` is defined more than once @ main.ae:8:15 (defined again here)"]
    );
    assert_eq!(
        with("pool slots", "pool data"),
        [
            "E0113: the name `data` is defined more than once @ main.ae:5:10 (defined again here)",
            // The pool isn't called `slots` any more; the prelude's
            // `Slot` is the nearest name.
            "E0111: cannot find `slots` in this scope @ main.ae:12:17 (not found) help: a similar name exists: `Slot`",
        ]
    );
    // One task can't see another's `owns`.
    assert_eq!(
        with("let x = data.rx.take()", "adc.read(1)"),
        ["E0111: cannot find `adc` in this scope @ main.ae:14:44 (not found)"]
    );
    // `board` comes first, once, and is there when `owns` needs it.
    assert_eq!(
        errors(&SYSTEM.replacen("    board = SimSat.take()\n", "", 1).replacen(
            "    pool slots",
            "    board = SimSat.take()\n    pool slots",
            1
        )),
        [
            "E0704: `board` must be the first item of a system @ main.ae:4:5 (not the first item) help: move this line to the top of the system"
        ]
    );
    assert_eq!(
        with("    channel data", "    board = SimSat.take()\n    channel data"),
        ["E0704: a system has one `board` @ main.ae:4:5 (given again here)"]
    );
    assert_eq!(
        with("    board = SimSat.take()\n", ""),
        [
            "E0704: this system has no `board` @ main.ae:6:20 (no `board` to take peripherals from) help: add `board = SimSat.take()` as the first item of the system"
        ]
    );
    assert_eq!(
        errors("fn f() { let b = board }"),
        ["E0111: `board` is only available inside a `system` @ main.ae:1:18 (not in a system)"]
    );
}

#[test]
fn names_in_log_format_strings() {
    let listing = assert_clean("fn f(count: UInt8) {\n    log.info(\"n={count} {{literal}} {count:?}\")\n}");
    assert!(
        listing.contains("2:18 count -> parameter count (1:6)"),
        "{listing}"
    );
    assert!(
        listing.contains("2:38 count -> parameter count (1:6)"),
        "{listing}"
    );
    assert_eq!(
        errors("fn f(count: UInt8) {\n    log.warn(\"n={cuont}\")\n}"),
        [
            "E0111: cannot find `cuont` in this scope @ main.ae:2:18 (not found) help: a similar name exists: `count`"
        ]
    );
}

#[test]
fn effects_and_types_inside_items() {
    let listing = assert_clean(
        "@fault\nenum F { X }\nconst N: Size = 4\nfn f() uses raise(F) { }\n\
         packet P { a: UInt8 }\nstruct S { buf: [UInt8; N] }\ntype R = UInt8 range 0..N",
    );
    assert!(listing.contains("4:19 F -> enum main.F"), "{listing}");
    assert!(listing.contains("6:25 N -> constant main.N"), "{listing}");
    assert!(listing.contains("7:25 N -> constant main.N"), "{listing}");
}
