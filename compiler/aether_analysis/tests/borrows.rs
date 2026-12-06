mod common;
use common::{errors, first, ok};

/// `S` has `bump(&var self)` and `get(&self)`. The body starts at line 11,
/// after `var s`.
const DECLS: &str = "struct S { pub n: UInt8 }\nextend S {\n pub fn bump(&var self) { self.n += 1 }\n pub fn get(&self) -> UInt8 { self.n }\n}\nfn g(a: &var S, b: &S) { }\nfn look(s: &S) { }\nfn take(s: S) { }\n";

fn with(body: &str) -> String {
    format!("{DECLS}fn f() {{\n var s = S {{ n: 1 }}\n{body}\n}}")
}

#[test]
fn borrows_bound_with_let() {
    assert_eq!(
        errors(&with("let r = &s\ns.bump()")),
        [
            "E0302: cannot borrow `s` exclusively while it is borrowed @ 12:1 (exclusive borrow needed here) [shared borrow starts here, lasts until the end of the block @ 11:9] note: in M1, a borrow bound with `let` lasts until the end of its block, not until its last use help: put the borrow and its uses in an inner block `{ ... }`, or borrow again after this point"
        ]
    );
    // Shared borrows, reads and `&self` calls go together.
    ok(&with("let r = &s\nlet q = &s\nlook(&s)\nlet n = s.n + s.get()"));
    // The borrow ends with its block.
    ok(&with("{\n let r = &var s\n r.bump()\n}\ns.bump()"));
    assert_eq!(
        first(&with("let w = &var s\nlet n = s.n")),
        "E0302: cannot use `s.n` while it is borrowed exclusively @ 12:9"
    );
    assert_eq!(
        first(&with("let r = &s\ns = S { n: 2 }")),
        "E0302: cannot assign to `s` while it is borrowed @ 12:1"
    );
    assert_eq!(
        first(&with("let r = &s\ns.n += 1")),
        "E0302: cannot assign to `s.n` while it is borrowed @ 12:1"
    );
    assert_eq!(
        first(&with("let r = &s\ntake(s)")),
        "E0302: cannot move `s` while it is borrowed @ 12:6"
    );
    // Different fields don't overlap.
    ok(
        "struct P { pub a: UInt8\n pub b: UInt8 }\nfn f() {\n var p = P { a: 1, b: 2 }\n let x = &var p.a\n p.b = 3\n}",
    );
}

#[test]
fn borrows_for_a_call() {
    ok(&with("look(&s)\ns.bump()\nlook(&s)"));
    assert_eq!(
        errors(&with("g(&var s, &s)")),
        [
            "E0302: cannot borrow `s` while it is borrowed exclusively @ 11:12 (shared borrow needed here) [exclusive borrow starts here, lasts for the call @ 11:3] note: a borrow passed as an argument lasts for the whole call help: copy the value first, or split this into two calls"
        ]
    );
    // The receiver is borrowed after its arguments are worked out.
    ok("fn f() {\n var v: Vec<UInt8, 4> = Vec.new()\n let _ = v.push(v.len() as UInt8)\n}");
    // A `&var` binding passed on is reborrowed for the call.
    ok("fn h(v: &var UInt8) { }\nfn f(v: &var UInt8) {\n h(v)\n h(v)\n}");
}

#[test]
fn borrows_for_loops_and_matches() {
    assert_eq!(
        errors(
            "fn f() {\n var xs: Vec<UInt8, 4> = Vec.new()\n for x in &xs {\n if *x > 3 { let _ = xs.push(1) }\n }\n}"
        ),
        [
            "E0302: cannot borrow `xs` exclusively while it is borrowed @ 4:22 (exclusive borrow needed here) [shared borrow starts here, lasts for the whole loop @ 3:11] help: collect what to change during the loop, then change `xs` after it"
        ]
    );
    ok(
        "fn f() {\n var xs: Vec<UInt8, 4> = Vec.new()\n for x in &xs {\n let n = xs.len()\n }\n let _ = xs.push(1)\n}",
    );
    assert_eq!(
        first(
            "fn f() {\n var o: Option<UInt8> = None\n match &o {\n Some(x) => { o = None }\n None => {}\n }\n}"
        ),
        "E0302: cannot assign to `o` while it is borrowed @ 4:15"
    );
    assert_eq!(
        first("fn f() {\n var o: Option<UInt8> = None\n if let Some(x) = &var o {\n let y = o\n }\n}"),
        "E0302: cannot use `o` while it is borrowed exclusively @ 4:10"
    );
}

#[test]
fn borrows_through_self() {
    assert_eq!(
        first(
            "struct B { pub xs: Vec<UInt8, 4>\n pub n: UInt8 }\nextend B {\n pub fn len(&self) -> UInt8 { self.n }\n pub fn f(&var self) {\n let xs = &var self.xs\n self.n = 1\n let m = self.len()\n }\n}"
        ),
        "E0302: cannot use `self` while it is borrowed exclusively @ 8:10"
    );
}

#[test]
fn borrows_kept_where_m1_does_not_allow() {
    let e = |src: &str| {
        let all = errors(src);
        all.iter()
            .map(|s| s.split(" (").next().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        e(
            "struct S { pub n: UInt8 }\ntype R = &S\nstruct H { pub r: R }\nenum E { A(&S) }\nfn first(s: &S) -> &S { s }\nfn pair(a: &S, b: &S) {\n let t = (a, b)\n}"
        ),
        [
            "E0190: a struct can't hold a borrow in M1 @ 3:19",
            "E0190: an enum can't hold a borrow in M1 @ 4:12",
            "E0190: `first` can't return a borrow in M1 @ 5:20",
            "E0190: a tuple can't hold a borrow in M1 @ 7:6",
        ]
    );
    ok("struct S { pub n: UInt8 }\nfn f(s: &S, xs: &[UInt8]) {\n let r = &s.n\n}");
}
