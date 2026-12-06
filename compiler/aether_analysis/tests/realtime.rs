mod common;
use common::{errors, ok};

/// A system with a `block` channel, a `drop_oldest` one, and an ADC; the
/// task body starts at line 11, and functions after it.
fn system(body: &str, after: &str) -> String {
    format!(
        "import boards.SimSat\nimport boards.SimSat.{{Adc}}\n@profile(realtime)\nsystem X {{\n board = SimSat.take()\n channel waits: Channel<UInt8, capacity = 4, overflow = block>\n channel drops: Channel<UInt8, capacity = 4, overflow = drop_oldest>\n task t every 100 ms deadline 20 ms\n owns adc = board.adc1\n {{\n{body}\n }}\n}}\n{after}"
    )
}

fn short(src: &str) -> Vec<String> {
    errors(src)
        .iter()
        .map(|e| e.split(" (").next().unwrap().to_string())
        .collect()
}

#[test]
fn blocking_sends() {
    assert_eq!(
        errors(&system("waits.tx.send(1)", "")),
        [
            "E0402: real-time task `t` calls a function that may block @ 11:1 (`send` on channel `waits` uses `block`) note: `waits` is declared with `overflow = block`, so `send` waits while it is full note: blocking inside a real-time task can make it miss its deadline (20 ms) help: use `waits.tx.try_send(...)`, which returns immediately,\nor declare the channel with `overflow = reject` or `overflow = drop_oldest`"
        ]
    );
    ok(&system("let _ = waits.tx.try_send(1)\ndrops.tx.send(1)", ""));
    // Bounded blocking is fine: it goes into the schedule analysis.
    ok(&system("for i in 0..4 { let _ = adc.read(0) }", ""));
}

#[test]
fn blocking_through_calls() {
    assert_eq!(
        errors(&system("f()", "fn f() uses block { }")),
        [
            "E0402: real-time task `t` calls a function that may block @ 11:1 (`f` may block without a bound) note: `f` declares `uses block` with no bound (main.ae:14) note: blocking inside a real-time task can make it miss its deadline (20 ms)"
        ]
    );
    assert_eq!(
        errors(&system("g()", "fn f() uses block { }\nfn g() { f() }"))[0]
            .split(" note: ")
            .nth(1)
            .unwrap(),
        "`f` declares `uses block` with no bound (main.ae:14), reached through `g` → `f`"
    );
    // Blocking inside a loop without a known bound.
    assert_eq!(
        short(&system(
            "",
            "fn f(adc: &var Adc, n: UInt8) { for i in 0..n { let _ = adc.read(0) } }"
        ))
        .len(),
        0
    );
    assert_eq!(
        errors(&system(
            "var n: UInt8 = 3\nfor i in 0..n { let _ = adc.read(0) }",
            ""
        )),
        [
            "E0402: real-time task `t` calls a function that may block @ 12:1 (the `for` loop, which has no known bound, uses `block`) note: the loop has no known bound, so the time it blocks has no bound either note: blocking inside a real-time task can make it miss its deadline (20 ms) help: loop over a constant range, an array or a collection, or write `while cond bound N { ... }`"
        ]
    );
}

#[test]
fn loops_without_bounds() {
    assert_eq!(
        errors(&system("loop { break }", "")),
        [
            "E0504: unbounded loop in real-time task `t` @ 11:1 (this loop has no bound) note: real-time task bodies must finish before their deadline (20 ms) help: a periodic task already repeats; move the body out of the loop,\nor write `while cond bound N { ... }`"
        ]
    );
    assert_eq!(
        short(&system("var i = 0\nwhile i < 3 { i += 1 }", "")),
        ["E0504: unbounded loop in real-time task `t` @ 12:1"]
    );
    ok(&system("var i = 0\nwhile i < 3 bound 3 { i += 1 }", ""));
    // Through a call: pointed at the call, with the path to the loop.
    assert_eq!(
        errors(&system("g()", "fn f() { loop { break } }\nfn g() { f() }")),
        [
            "E0504: unbounded loop in real-time task `t` @ 11:1 (`g` has a loop with no bound) note: the loop is the `loop` at main.ae:14, reached through `g` → `f` note: real-time task bodies must finish before their deadline (20 ms) help: give the loop a bound: `while cond bound N { ... }`"
        ]
    );
    // Blocking in an unbounded loop is reported once, as the loop.
    assert_eq!(
        short(&system("loop { let _ = adc.read(0) }", "")),
        ["E0504: unbounded loop in real-time task `t` @ 11:1"]
    );
    // A real blocking call after one is still reported.
    assert_eq!(
        short(&system("loop { let _ = adc.read(0) }\nwaits.tx.send(1)", "")),
        [
            "E0504: unbounded loop in real-time task `t` @ 11:1",
            "E0402: real-time task `t` calls a function that may block @ 12:1"
        ]
    );
    // Functions no task calls aren't real-time.
    ok(&system("", "fn f() { loop { break } }"));
}

#[test]
fn sporadic_tasks() {
    assert_eq!(
        errors("import boards.SimSat\n@profile(realtime)\nsystem X {\n board = SimSat.take()\n channel c: Channel<UInt8, capacity = 4, overflow = drop_oldest>\n task t on c.rx min_interval 10 ms {\n let x = c.rx.take()\n loop { break }\n }\n}")
            [0]
            .split(" help: ")
            .nth(1)
            .unwrap(),
        "a sporadic task runs again for each message; move the body out of the loop,\nor write `while cond bound N { ... }`"
    );
}

#[test]
fn task_blocking_bounds() {
    use aether_resolve::{MemoryFs, check};
    use aether_syntax::SourceFile;
    let src = system("let _ = adc.read(0)\nfor i in 0..3 { let _ = adc.read(1) }", "");
    let (program, res, _) = check(SourceFile::new("main.ae", &src), &MemoryFs::default());
    let res = res.unwrap();
    let (types, errors) = aether_types::analyse(&program, &res);
    assert!(errors.is_empty());
    let bounds = aether_analysis::task_blocking(&program, &res, &types);
    assert_eq!(bounds.values().copied().collect::<Vec<_>>(), [Some(200_000)]);
}
