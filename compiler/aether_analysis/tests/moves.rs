mod common;
use common::{errors, first, ok};

/// `S` isn't `Copy`; `C` is. `take` takes an `S` by value.
const DECLS: &str = "struct S { pub v: Vec<UInt8, 4>\n pub n: UInt8 }\n@derive(Copy)\nstruct C { pub n: UInt8 }\nfn take(s: S) { }\nfn look(s: &S) { }\n";

fn with(body: &str) -> String {
    format!("{DECLS}fn f(s: S, c: C) {{\n{body}\n}}")
}

#[test]
fn use_after_move() {
    assert_eq!(
        errors(&with("take(s)\ntake(s)")),
        [
            "E0301: use of moved value `s` @ 9:6 (value used after move) [value moved here @ 8:6] help: `S` is not `Copy`; add `@derive(Copy)` to its declaration"
        ]
    );
    ok(&with("look(&s)\nlook(&s)\ntake(s)"));
    ok(&with("let a = c\nlet b = c\nlet n = s.n\nlet m = s.n"));
    assert_eq!(
        first(&with("let t = s\nlook(&s)")),
        "E0301: use of moved value `s` @ 9:7"
    );
    assert_eq!(
        first(&with("let v = s.v\ntake(s)")),
        "E0301: use of partly moved value `s` @ 9:6"
    );
    ok(&with("let v = s.v\nlet n = s.n"));
    assert_eq!(
        first(&with("let t = (s, 1)\nlet u = s.n")),
        "E0301: use of moved value `s` @ 9:9"
    );
    // `let _ =` doesn't move, and a fresh assignment makes it usable.
    ok(&with("let _ = s\ntake(s)"));
    ok(&format!(
        "{DECLS}fn f(s: S, t: S) {{\n var x = s\n take(x)\n x = t\n take(x)\n}}"
    ));
    // A `&var` binding passed on is reborrowed.
    ok("fn g(v: &var UInt8) { }\nfn f(v: &var UInt8) {\n g(v)\n g(v)\n}");
}

#[test]
fn moves_into_channels_and_methods() {
    let sys = "import boards.SimSat\nstruct S { pub v: Vec<UInt8, 4> }\n@profile(realtime)\nsystem X {\n board = SimSat.take()\n channel a: Channel<S, capacity = 2, overflow = drop_oldest>\n task t every 1 s {\n let s = S { v: Vec.new() }\n a.tx.send(s)\n let n = s.v.len()\n }\n}";
    assert_eq!(
        errors(sys),
        ["E0301: use of partly moved value `s.v` @ 10:10 (value used after move) [value moved into channel `a` here @ 9:12] help: `S` is not `Copy`; add `@derive(Copy)` to its declaration"]
            .map(|s| s.replace("partly moved value `s.v`", "moved value `s`"))
    );
    assert_eq!(
        first(
            "import boards.SimSat.{Pin, OutputPin}\nfn f(p: Pin) -> OutputPin {\n let a = p.into_output()\n p.into_output()\n}"
        ),
        "E0301: use of moved value `p` @ 4:2"
    );
}

#[test]
fn branches() {
    assert_eq!(
        first(&with("if c.n > 0 { take(s) }\nlook(&s)")),
        "E0301: use of moved value `s` @ 9:7"
    );
    ok(&with("if c.n > 0 { take(s)\n return }\nlook(&s)"));
    ok(&with("if c.n > 0 { take(s) } else { look(&s) }"));
    assert_eq!(
        first(&with("match c.n { 0 => take(s)\n _ => {} }\nlook(&s)")),
        "E0301: use of moved value `s` @ 10:7"
    );
}

#[test]
fn loops() {
    assert_eq!(
        errors(&with("for i in 0..3 { take(s) }")),
        [
            "E0301: use of moved value `s` @ 8:22 (value moved here, in the previous iteration of the loop) help: `S` is not `Copy`; add `@derive(Copy)` to its declaration"
        ]
    );
    ok(&with("loop { take(s)\n break }"));
    ok(&format!(
        "{DECLS}fn f() {{\n for i in 0..3 {{\n let s = S {{ v: Vec.new(), n: 0 }}\n take(s)\n }}\n}}"
    ));
    assert_eq!(
        first(&with(
            "var i = 0\nwhile i < 3 bound 3 { i += 1\n if i == 2 { take(s)\n continue }\n look(&s) }"
        )),
        "E0301: use of moved value `s` @ 10:19"
    );
}

#[test]
fn moving_out_of_borrows() {
    assert_eq!(
        errors(&format!("{DECLS}fn f(s: &S) {{\n let v = s.v\n}}")),
        [
            "E0306: cannot move `s.v` out of a borrow (`&S`) @ 8:10 (moves a `Vec<UInt8, 4>`, which is not `Copy`) help: borrow it with `&` instead"
        ]
    );
    ok(&format!(
        "{DECLS}fn f(s: &S) -> UInt8 {{\n let v = &s.v\n s.n\n}}"
    ));
    assert_eq!(
        first(&format!("{DECLS}fn f(a: [S; 2]) {{\n take(a[0])\n}}")),
        "E0306: cannot move `a[0]` out of an array element @ 8:7"
    );
    assert_eq!(
        first(&format!("{DECLS}fn f(s: &S) {{\n take(*s)\n}}")),
        "E0306: cannot move `*s` out of a borrow @ 8:7"
    );
}

#[test]
fn task_state_stays() {
    assert_eq!(
        errors(
            "struct S { pub v: Vec<UInt8, 4> }\nextend S { pub fn new() -> S { S { v: Vec.new() } } }\nfn take(s: S) { }\n@profile(realtime)\nsystem X {\n task t every 1 s\n state s: S = S.new()\n {\n take(s)\n }\n}"
        ),
        [
            "E0306: cannot move `s` out of the task @ 9:7 (moves a `S`) note: `state` values stay with the task between activations help: borrow it with `&` or `&var` instead"
        ]
    );
}
