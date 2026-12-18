//! `aether query` (SPEC 12.5): hovers, definitions and outlines for an editor, on
//! saved files, unsaved text and files with errors.

use std::io::Write;
use std::process::{Command, Stdio};

const PROGRAM: &str = "\
/// A reading from the thermistor.
@derive(Copy)
struct Reading { raw: Int32 }

extend Reading {
    /// Twice the raw value.
    fn twice(&self) -> Int32 { self.raw * 2 }
}

/// Doubles a value.
fn double(x: Int32) -> Int32 {
    let r = Reading { raw: x }
    r.twice()
}
";

/// Runs a query on `text` given on stdin, at the offset of the first
/// `at` plus `plus`.
fn query(kind: &str, text: &str, at: &str, plus: usize) -> String {
    query_at(kind, text, text.find(at).expect("in the text") + plus)
}

/// Runs a query on `text` given on stdin, at byte `offset`.
fn query_at(kind: &str, text: &str, offset: usize) -> String {
    // Each call its own directory: tests run in parallel.
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("aether-query-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("main.ae");
    // On disk is an older version: the query must use the text it's given.
    std::fs::write(&file, "fn old() { }\n").unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_aether"))
        .args([
            "query",
            kind,
            file.to_str().unwrap(),
            &offset.to_string(),
            "--stdin",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

#[test]
fn hover_shows_signatures_docs_and_types() {
    let h = query("hover", PROGRAM, "r.twice()", 3);
    assert!(h.contains("fn twice(&self) -> Int32"), "{h}");
    assert!(h.contains("_in `Reading`_"), "{h}");
    assert!(h.contains("Twice the raw value."), "{h}");

    let h = query("hover", PROGRAM, "Reading { raw: x }", 0);
    assert!(h.contains("struct Reading { raw: Int32 }"), "{h}");
    assert!(h.contains("A reading from the thermistor."), "{h}");

    let h = query("hover", PROGRAM, "r.twice()", 0);
    assert!(h.contains("let r: Reading"), "{h}");
    assert!(
        h.contains(r#""range": {"start": [13, 5], "end": [13, 6]}"#),
        "{h}"
    );

    let h = query("hover", PROGRAM, "x }", 0);
    assert!(h.contains("parameter x: Int32"), "{h}");

    // Whitespace has nothing to say.
    assert_eq!(query("hover", PROGRAM, "\n\n/// Doubles", 1), "null");
}

#[test]
fn definition_finds_items_methods_and_locals() {
    let d = query("definition", PROGRAM, "r.twice()", 3);
    assert!(d.contains(r#""range": {"start": [7, 8], "end": [7, 13]}"#), "{d}");
    let d = query("definition", PROGRAM, "r.twice()", 0);
    assert!(
        d.contains(r#""range": {"start": [12, 9], "end": [12, 10]}"#),
        "{d}"
    );
    let d = query("definition", PROGRAM, "Reading { raw: x }", 0);
    assert!(d.contains(r#""range": {"start": [3, 8], "end": [3, 15]}"#), "{d}");
    assert!(d.contains("main.ae"), "{d}");
}

#[test]
fn queries_answer_in_files_with_errors() {
    // A type error and an unknown name don't stop the answer.
    let broken = PROGRAM.replace("r.twice()", "r.twice() + totl + true");
    let h = query("hover", &broken, "r.twice()", 3);
    assert!(h.contains("fn twice(&self) -> Int32"), "{h}");
    // Nor does a syntax error elsewhere.
    let broken = format!("{PROGRAM}\nfn half(x: Int32 -> Int32 {{ x / 2 }}\n");
    let d = query("definition", &broken, "Reading { raw: x }", 0);
    assert!(d.contains(r#""start": [3, 8]"#), "{d}");
}

const MEMBERS: &str = "\
struct Pair {
    /// The left one.
    a: Int32
    b: Int32
}
struct Flat { x: Int32 }

fn total(p: &Pair, xs: &var Vec<Int32, 4>) -> Int32 {
    let f = Flat { x: p.a }
    let _ = xs.push(f.x)
    p.a + p.b
}

@profile(realtime)
system S {
    task t every 1 s priority 2 {
        log.info(\"hi\")
    }
}
";

#[test]
fn hover_covers_fields_builtin_methods_keywords_and_builtins() {
    let h = query("hover", MEMBERS, "p.a +", 2);
    assert!(h.contains("a: Int32"), "{h}");
    assert!(h.contains("_field of `Pair`_"), "{h}");
    assert!(h.contains("The left one."), "{h}");
    // A field on its struct's line has no docs of its own.
    let h = query("hover", MEMBERS, "f.x)", 2);
    assert!(h.contains("x: Int32") && !h.contains("---"), "{h}");
    let h = query("hover", MEMBERS, "Flat { x: p.a }", 7);
    assert!(h.contains("_field of `Flat`_"), "{h}");

    let h = query("hover", MEMBERS, "xs.push", 3);
    assert!(
        h.contains("fn push(&var self, x: Int32) -> Result<(), Full<Int32>>"),
        "{h}"
    );
    assert!(h.contains("_on `Vec<Int32, 4>`_"), "{h}");

    let h = query("hover", MEMBERS, "every 1 s", 1);
    assert!(h.contains("A periodic task's period"), "{h}");
    let h = query("hover", MEMBERS, "priority 2", 1);
    assert!(h.contains("a higher number runs first"), "{h}");
    let h = query("hover", MEMBERS, "Vec<Int32", 1);
    assert!(h.contains("built-in Vec") && h.contains("fixed capacity"), "{h}");
    let h = query("hover", MEMBERS, "log.info", 1);
    assert!(h.contains("Log lines"), "{h}");
}

#[test]
fn definition_finds_fields() {
    let d = query("definition", MEMBERS, "p.b\n", 2);
    assert!(d.contains(r#""range": {"start": [4, 5], "end": [4, 6]}"#), "{d}");
}

/// Completion after inserting `typed` just after the first `at`: the
/// labels, in order, and the whole answer.
fn complete(text: &str, at: &str, typed: &str) -> (Vec<String>, String) {
    let i = text.find(at).expect("in the text") + at.len();
    let edited = format!("{}{typed}{}", &text[..i], &text[i..]);
    let out = query("complete", &edited, &edited[i..], typed.len());
    let labels = out
        .split("\"label\": \"")
        .skip(1)
        .map(|s| s[..s.find('"').unwrap()].to_string())
        .collect();
    (labels, out)
}

#[test]
fn completion_after_a_dot_lists_members() {
    // A struct's fields and methods, from a half-typed line.
    let (l, out) = complete(PROGRAM, "r.twice()", "\n    r.");
    assert_eq!(l, ["raw", "twice"], "{out}");
    assert!(out.contains(r#""detail": "fn twice(&self) -> Int32""#), "{out}");
    // Built-in methods, with their signatures.
    let (l, out) = complete(MEMBERS, "p.a + p.b", "\n    xs.pu");
    assert!(
        l.contains(&"push".to_string()) && l.contains(&"len".to_string()),
        "{out}"
    );
    assert!(
        out.contains("fn push(&var self, x: Int32) -> Result<(), Full<Int32>>"),
        "{out}"
    );
    // Through a reference, and a field's docs.
    let (l, out) = complete(MEMBERS, "p.a + p.b", "\n    p.");
    assert_eq!(l, ["a", "b"], "{out}");
    assert!(out.contains(r#""docs": "The left one.""#), "{out}");
}

#[test]
fn completion_after_a_type_lists_variants_and_functions() {
    let text = "\
enum Mode { Idle, Run(Int32) }
extend Mode {
    fn start() -> Mode { Mode.Idle }
    fn busy(&self) -> Bool { false }
}
fn f() -> Mode {
    Mode.Idle
}
";
    let (l, out) = complete(text, "fn f() -> Mode {", "\n    let m = Mode.");
    assert_eq!(l, ["Idle", "Run", "start"], "{out}");
    assert!(out.contains(r#""detail": "Mode(Int32)""#), "{out}");
}

#[test]
fn completion_elsewhere_lists_what_is_in_scope() {
    let (l, out) = complete(PROGRAM, "let r = Reading { raw: x }", "\n    let y = ");
    // Locals, nearest first, then the module's items, then built-ins and
    // keywords.
    assert_eq!(l[..2], ["r", "x"], "{out}");
    let at = |name: &str| {
        l.iter()
            .position(|x| x == name)
            .unwrap_or_else(|| panic!("{name}: {out}"))
    };
    assert!(
        at("x") < at("double") && at("double") < at("Int32") && at("Int32") < at("while"),
        "{out}"
    );
    assert!(out.contains(r#""detail": "let r: Reading""#), "{out}");
    assert!(out.contains(r#""docs": "Doubles a value.""#), "{out}");
    // A local from another function, or a later line, isn't offered.
    let (l, _) = complete(PROGRAM, "fn twice(&self) -> Int32 {", " ");
    assert!(
        !l.contains(&"r".to_string()) && !l.contains(&"x".to_string()),
        "{l:?}"
    );
    // Nothing in a comment.
    let (l, _) = complete(PROGRAM, "let r = Reading { raw: x }", " // a no");
    assert!(l.is_empty(), "{l:?}");
}

#[test]
fn completion_hides_other_modules_private_members() {
    // `net.tcp`'s `Listener` has private fields (`fd`, `key`).
    let text = "\
import net.tcp

@profile(native)
system S {
    async task serve {
        let listener = match tcp.listen(7007) {
            Ok(l) => l,
            Err(_) => return,
        }
        log.info(\"{}\", listener.port())
    }
}
";
    let (l, out) = complete(text, "log.info(\"{}\", listener.port())", "\n        listener.");
    assert_eq!(l, ["port", "accept", "close"], "{out}");
}

#[test]
fn completion_after_a_service_or_built_in_type() {
    let (l, out) = complete(PROGRAM, "let r = Reading { raw: x }", "\n    log.");
    assert_eq!(l, ["debug", "info", "warn", "error"], "{out}");
    let (l, _) = complete(PROGRAM, "let r = Reading { raw: x }", "\n    clock.");
    assert_eq!(l, ["now"]);
    let (l, _) = complete(PROGRAM, "let r = Reading { raw: x }", "\n    let v = UInt8.");
    assert_eq!(l, ["try_from", "clamp"]);
    let (l, _) = complete(PROGRAM, "let r = Reading { raw: x }", "\n    let v = Vec.");
    assert_eq!(l, ["new"]);
}

/// Completion at `‸` in `program`: the labels.
fn complete_at(program: &str) -> Vec<String> {
    let i = program.find('‸').expect("a cursor");
    let text = program.replace('‸', "");
    let out = query_at("complete", &text, i);
    out.split("\"label\": \"")
        .skip(1)
        .map(|s| s[..s.find('"').unwrap()].to_string())
        .collect()
}

const SHAPES: &str = "\
trait Shape {
    fn area(&self) -> Int32
    fn twice(&self) -> Int32 { self.area() * 2 }
}
struct Square { side: Int32 }
impl Shape for Square {
    fn area(&self) -> Int32 { self.side * self.side }
}
@derive(Copy, Default)
struct Point { x: Int32; y: Int32 }
BODY
";

#[test]
fn completion_covers_traits_generics_literals_and_defaults() {
    let at = |body: &str| complete_at(&SHAPES.replace("BODY", body));
    // A trait's default methods, on a type that implements it.
    assert_eq!(at("fn g(q: Square) {\n    q.‸\n}"), ["side", "area", "twice"]);
    // A type parameter's bounds.
    assert_eq!(
        at("fn g<T: Shape>(t: &T) -> Int32 {\n    t.‸\n    0\n}"),
        ["area", "twice"]
    );
    // A struct literal's fields not written yet, typed or not.
    assert_eq!(at("fn g() {\n    let p = Point { ‸ }\n}"), ["x", "y"]);
    assert_eq!(at("fn g() {\n    let p = Point { x: 1, ‸ }\n}"), ["y"]);
    assert_eq!(at("fn g() {\n    let p = Point { x: 1, y‸ }\n}"), ["y"]);
    // `default` from `@derive(Default)`.
    assert!(at("fn g() {\n    let p = Point.‸\n}").contains(&"default".to_string()));
}

#[test]
fn completion_covers_channels_boards_and_iterators() {
    let task = "\
import boards.SimSat
@derive(Copy)
struct Reading { raw: UInt16 }
@profile(realtime)
system Obc {
    board = SimSat.take()
    channel readings: Channel<Reading, capacity = 4, overflow = drop_oldest>
    task sample every 100 ms deadline 20 ms priority 3
        owns adc = board.adc1
    {
        BODY
    }
}
";
    assert_eq!(complete_at(&task.replace("BODY", "readings.‸")), ["tx", "rx"]);
    let board = task
        .replace("owns adc = board.adc1", "owns adc = board.‸")
        .replace("BODY", "");
    assert_eq!(complete_at(&board), ["adc1", "uart1", "uart2", "pins"]);
    assert!(complete_at(&task.replace("BODY", "adc.‸")).contains(&"read".to_string()));

    let native = "\
@profile(native)
system S {
    heap main: Heap<limit = 64 KiB, exhausted = raise>
    async task t {
        var names: List<Int32, in main> = List.new()
        let n = names.iter().‸
    }
}
";
    let l = complete_at(native);
    assert!(
        l.contains(&"map".to_string()) && l.contains(&"collect_bounded".to_string()),
        "{l:?}"
    );
}

/// Runs `aether query symbols` on `text` given on stdin.
fn symbols(text: &str) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_aether"))
        .args(["query", "symbols", "main.ae", "--stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

#[test]
fn symbols_outline_the_file() {
    let s = symbols(PROGRAM);
    assert!(
        s.starts_with(r#"[{"name": "Reading", "kind": "struct", "detail": "", "range": {"start": [2, 1], "end": [3, 30]}, "selection": {"start": [3, 8], "end": [3, 15]}, "children": [{"name": "raw", "kind": "field", "detail": "Int32""#),
        "{s}"
    );
    assert!(
        s.contains(r#"{"name": "extend Reading", "kind": "extend""#)
            && s.contains(r#"{"name": "twice", "kind": "method", "detail": "(&self) -> Int32""#),
        "{s}"
    );
    assert!(
        s.contains(r#"{"name": "double", "kind": "function", "detail": "(x: Int32) -> Int32""#),
        "{s}"
    );

    // A system's members and tasks, with their releases.
    let s = symbols(
        "@profile(native)\nsystem S {\n    channel c: Channel<Int32, capacity = 4, overflow = reject>\n    heap main: Heap<limit = 1 MiB, exhausted = raise>\n    async task run { }\n}\n",
    );
    for want in [
        r#"{"name": "S", "kind": "system""#,
        r#"{"name": "c", "kind": "channel", "detail": "Channel<Int32, capacity = 4, overflow = reject>""#,
        r#"{"name": "main", "kind": "heap""#,
        r#"{"name": "run", "kind": "task", "detail": "async""#,
    ] {
        assert!(s.contains(want), "no {want} in {s}");
    }

    // A file the type checker rejects, and one cut off part-way.
    let s = symbols("fn f() -> Int32 {\n    nothing + true\n}\nfn g(\n");
    assert!(
        s.contains(r#""name": "f""#) && s.contains(r#""name": "g""#),
        "{s}"
    );
}
