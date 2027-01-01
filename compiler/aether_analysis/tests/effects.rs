mod common;
use common::{errors, first, ok};

/// A fault type and an ADC; functions start at line 4.
const DECLS: &str = "import boards.SimSat.{Adc}\n@fault\nenum F { A; B(UInt8) }\n";

#[test]
fn public_functions_declare_their_effects() {
    assert_eq!(
        errors(&format!(
            "{DECLS}pub fn f(adc: &var Adc) -> UInt16 {{\n adc.read(0).or_raise(F.A)\n}}"
        )),
        [
            "E0401: public function `f` performs effects not declared in its signature @ 4:8 (inferred: `uses hw, block(50 us), raise(F)`) help: add the effects to the signature: `pub fn f(adc: &var Adc) -> UInt16 uses hw, block(50 us), raise(F)`"
        ]
    );
    ok(&format!(
        "{DECLS}pub fn f(adc: &var Adc) -> UInt16 uses hw, block(50 us), raise(F) {{\n adc.read(0).or_raise(F.A)\n}}"
    ));
    // Declaring more than the body does is fine; so is an unbounded `block`.
    ok(&format!(
        "{DECLS}pub fn f(adc: &var Adc) uses hw, block, raise(F) {{\n let _ = adc.read(0)\n}}"
    ));
    // Private functions are inferred, unless they declare something.
    ok(&format!(
        "{DECLS}fn f(adc: &var Adc) -> UInt16 {{\n adc.read(0).or_raise(F.A)\n}}"
    ));
    assert_eq!(
        first(&format!(
            "{DECLS}fn f(adc: &var Adc) uses hw {{\n let _ = adc.read(0)\n}}"
        )),
        "E0401: function `f` performs effects not declared in its signature @ 4:4"
    );
}

#[test]
fn effects_come_through_calls() {
    // `g` is inferred; `f` must declare what `g` does.
    assert_eq!(
        first(&format!(
            "{DECLS}fn g(adc: &var Adc) {{ let _ = adc.read(0) }}\npub fn f(adc: &var Adc) {{\n g(adc)\n}}"
        )),
        "E0401: public function `f` performs effects not declared in its signature @ 5:8"
    );
    // A declared `block(t)` is what callers see.
    ok(&format!(
        "{DECLS}fn g(adc: &var Adc) uses hw, block(1 ms) {{ let _ = adc.read(0) }}\npub fn f(adc: &var Adc) uses hw, block(1 ms) {{\n g(adc)\n}}"
    ));
    // Methods and module functions count too.
    ok(&format!(
        "{DECLS}struct S {{ pub n: UInt8 }}\nextend S {{\n pub fn m(&self, adc: &var Adc) uses hw, block(50 us) {{ let _ = adc.read(0) }}\n}}\npub fn f(s: &S, adc: &var Adc) uses hw, block(50 us) {{\n s.m(adc)\n}}"
    ));
}

#[test]
fn blocking_adds_up() {
    let declared = |bound: &str, body: &str| {
        errors(&format!(
            "{DECLS}pub fn f(adc: &var Adc) uses hw, block({bound}) {{\n{body}\n}}"
        ))
    };
    assert!(declared("100 us", "let _ = adc.read(0)\nlet _ = adc.read(1)").is_empty());
    assert_eq!(
        declared("50 us", "let _ = adc.read(0)\nlet _ = adc.read(1)"),
        [
            "E0401: public function `f` performs effects not declared in its signature @ 4:8 (inferred: `uses hw, block(100 us)`) note: the body can block for up to 100 us, but the signature declares `block(50 us)` help: change the clause to `uses hw, block(100 us)`"
        ]
    );
    // Branches take the longer; loops with known bounds multiply.
    assert!(
        declared(
            "100 us",
            "if true { let _ = adc.read(0)\n let _ = adc.read(0) } else { let _ = adc.read(0) }"
        )
        .is_empty()
    );
    assert!(declared("500 us", "for i in 0..10 { let _ = adc.read(0) }").is_empty());
    assert!(declared("550 us", "for i in 0..=10 { let _ = adc.read(0) }").is_empty());
    assert!(!declared("500 us", "for i in 0..=10 { let _ = adc.read(0) }").is_empty());
    assert!(
        declared(
            "200 us",
            "let xs = [1, 2, 3, 4]\nfor x in xs { let _ = adc.read(0) }"
        )
        .is_empty()
    );
    assert!(
        declared(
            "150 us",
            "var i = 0\nwhile i < 3 bound 3 { let _ = adc.read(0)\n i += 1 }"
        )
        .is_empty()
    );
    // Without a known bound, the blocking has no bound either.
    assert_eq!(
        first(&format!(
            "{DECLS}pub fn f(adc: &var Adc, n: UInt8) uses hw, block(1 s) {{\n for i in 0..n {{ let _ = adc.read(0) }}\n}}"
        )),
        "E0401: public function `f` performs effects not declared in its signature @ 4:8"
    );
}

#[test]
fn uses_clauses_are_checked() {
    assert_eq!(
        errors("fn f() uses hw(1), nope, alloc(x), io, raise(UInt8) { }")
            .iter()
            .map(|e| e.split(" (").next().unwrap().to_string())
            .collect::<Vec<_>>(),
        [
            "E0202: `hw` takes no arguments @ 1:13",
            "E0111: there is no effect `nope` @ 1:20",
            "E0111: there is no heap or pool `x` @ 1:32",
            "E0190: the `io` effect is not supported yet @ 1:36",
            "E0201: `UInt8` is not a fault type @ 1:46",
        ]
    );
}

/// A system with one task whose header ends with `header` and whose body
/// is `body`; the task is at line 7.
fn task(header: &str, body: &str) -> String {
    format!(
        "{DECLS}import boards.SimSat\n@profile(realtime)\nsystem X {{\n board = SimSat.take()\n task t every 100 ms deadline 20 ms\n owns adc = board.adc1{header}\n {{\n{body}\n }}\n}}"
    )
}

#[test]
fn faults_need_a_handler() {
    assert_eq!(
        errors(&task("", "let n = adc.read(0).or_raise(F.A)")),
        [
            "E0901: fault `F.A` raised by `t` has no handler @ 8:7 (may raise F.A (main.ae:11)) note: `t` has no `on fault` clause, and `supervise` is not available yet help: add `on fault restart` or `on fault ignore` to the task header"
        ]
    );
    ok(&task("\n on fault restart", "let n = adc.read(0).or_raise(F.A)"));
    // Faults raised by functions it calls count, each listed with its place.
    let e = errors(&format!(
        "{}\nfn g(n: UInt8) {{\n if n > 3 {{ raise F.B(n) }}\n}}",
        task("", "let n = adc.read(0).or_raise(F.A)\ng(1)")
    ));
    assert_eq!(e.len(), 1);
    assert!(
        e[0].starts_with("E0901: faults raised by `t` have no handler @ 8:7 (may raise 2 faults) note: `F.A` is raised at main.ae:11 note: `F.B` is raised at main.ae:16"),
        "{e:?}"
    );
}
