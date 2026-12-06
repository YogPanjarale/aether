//! The expected `.stderr` files in `tests/ui/m1/` were written by hand from
//! SPEC.md, before the checks that produce them exist. This test rebuilds
//! each diagnostic with the renderer and compares, so the hand-written files
//! are known to be renderable exactly as written. When a check lands, the
//! compiler has to produce the same `Diagnostic` this test builds.
//!
//! Columns are found by searching the source line, never typed in.

use aether_diag::Diagnostic;
use std::path::PathBuf;

const DIR: &str = "tests/ui/m1";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

struct Case {
    name: &'static str,
    source: String,
}

impl Case {
    fn load(name: &'static str) -> Self {
        let path = root().join(DIR).join(format!("{name}.ae"));
        let source = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        Case { name, source }
    }

    fn file(&self) -> String {
        format!("{DIR}/{}.ae", self.name)
    }

    /// Column (from 1) and width of the `nth` occurrence of `needle` on `line`.
    fn find(&self, line: u32, needle: &str, nth: usize) -> (u32, u32) {
        let text = self.source.lines().nth(line as usize - 1).expect("line exists");
        let byte = text
            .match_indices(needle)
            .nth(nth)
            .unwrap_or_else(|| panic!("`{needle}` not found on line {line}: {text}"))
            .0;
        let column = text[..byte].chars().count() as u32 + 1;
        (column, needle.chars().count() as u32)
    }

    fn check(&self, diag: Diagnostic) {
        let expected_path = root().join(DIR).join(format!("{}.stderr", self.name));
        let expected = std::fs::read_to_string(&expected_path)
            .expect("read .stderr")
            .replace("\r\n", "\n");
        let actual = diag.render(Some(&self.source));
        assert_eq!(
            actual, expected,
            "\n--- rendered ---\n{actual}--- {} ---\n{expected}",
            self.name
        );
    }
}

#[test]
fn e0702_peripheral_owned_twice() {
    let c = Case::load("e0702-peripheral-owned-twice");
    let (c1, w) = c.find(12, "board.pins.pa5", 0);
    let (c2, _) = c.find(21, "board.pins.pa5", 0);
    c.check(
        Diagnostic::error("peripheral `board.pins.pa5` is already owned")
            .with_code("E0702")
            .in_file(c.file())
            .secondary(12, c1, w, "first taken by task `heartbeat`")
            .primary(21, c2, w, "taken again by task `blink_fast`")
            .help("give the pin to one task, and send that task commands through a channel"),
    );
}

#[test]
fn e0504_unbounded_loop() {
    let c = Case::load("e0504-unbounded-loop");
    let (col, w) = c.find(14, "loop", 0);
    c.check(
        Diagnostic::error("unbounded loop in real-time task `sample`")
            .with_code("E0504")
            .in_file(c.file())
            .primary(14, col, w, "this loop has no bound")
            .note("real-time task bodies must finish before their deadline (20 ms)")
            .help("a periodic task already repeats; move the body out of the loop,\nor write `while cond bound N { ... }`"),
    );
}

#[test]
fn e0402_blocking_call() {
    let c = Case::load("e0402-blocking-call");
    let (col, w) = c.find(14, "commands.tx.send(1)", 0);
    c.check(
        Diagnostic::error("real-time task `sample` calls a function that may block")
            .with_code("E0402")
            .in_file(c.file())
            .primary(14, col, w, "`send` on channel `commands` uses `block`")
            .note("`commands` is declared with `overflow = block`, so `send` waits while it is full")
            .note("blocking inside a real-time task can make it miss its deadline (20 ms)")
            .help(
                "use `commands.tx.try_send(...)`, which returns immediately,\n\
                 or declare the channel with `overflow = reject` or `overflow = drop_oldest`",
            ),
    );
}

#[test]
fn e0203_celsius_plus_volt() {
    let c = Case::load("e0203-celsius-plus-volt");
    let (t, _) = c.find(5, "t", 0);
    let (op, _) = c.find(5, "+", 0);
    let (v, _) = c.find(5, "v", 0);
    c.check(
        Diagnostic::error("cannot add `Celsius` and `Volt`")
            .with_code("E0203")
            .in_file(c.file())
            .primary(5, op, 1, "")
            .secondary(5, t, 1, "`Celsius`")
            .secondary(5, v, 1, "`Volt`")
            .note(
                "`Celsius` is a temperature and `Volt` is a voltage; adding needs the same kind of quantity",
            ),
    );
}

#[test]
fn e0203_celsius_plus_celsius() {
    let c = Case::load("e0203-celsius-plus-celsius");
    let (a, _) = c.find(5, "a", 0);
    let (op, _) = c.find(5, "+", 0);
    let (b, _) = c.find(5, "b", 0);
    c.check(
        Diagnostic::error("cannot add two absolute temperatures")
            .with_code("E0203")
            .in_file(c.file())
            .primary(5, op, 1, "")
            .secondary(5, a, 1, "`Celsius`")
            .secondary(5, b, 1, "`Celsius`")
            .note("a `Celsius` value is a point on a scale, so only differences between temperatures can be added")
            .help("average through the difference instead: `a + (b - a) / 2.0`"),
    );
}

#[test]
fn e0603_deadline_miss() {
    let c = Case::load("e0603-deadline-miss");
    let (col, w) = c.find(15, "deadline 5 ms", 0);
    let wcet_at = format!("{}:14", c.file());
    c.check(
        Diagnostic::error("task `slow` can miss its deadline")
            .with_code("E0603")
            .in_file(c.file())
            .primary(15, col, w, "deadline 5 ms")
            .note(format!(
                "worst-case response time is 8 ms:\n  \
                 own execution      4 ms  (@wcet, {wcet_at})\n  \
                 interference fast  4 ms  (higher priority, 2 releases)"
            ))
            .help("relax the deadline to at least 8 ms, or reduce the execution time of `slow` or of higher-priority tasks"),
    );
}

#[test]
fn e0301_use_after_move() {
    let c = Case::load("e0301-use-after-move");
    let (c1, _) = c.find(20, "r", 0);
    let (c2, _) = c.find(21, "r", 0);
    c.check(
        Diagnostic::error("use of moved value `r`")
            .with_code("E0301")
            .in_file(c.file())
            .secondary(20, c1, 1, "value moved into channel `a` here")
            .primary(21, c2, 1, "value used after move")
            .help("`Reading` is not `Copy`; add `@derive(Copy)` to its declaration"),
    );
}

#[test]
fn e0602_wrong_message_type() {
    let c = Case::load("e0602-wrong-message-type");
    let (col, w) = c.find(13, "3.3 V", 0);
    c.check(
        Diagnostic::error("message type does not match channel `temps`")
            .with_code("E0602")
            .in_file(c.file())
            .primary(13, col, w, "expected `Celsius`, found `Volt`")
            .note(format!(
                "`temps` is declared as `Channel<Celsius, capacity = 8, overflow = drop_oldest>` at {}:10",
                c.file()
            )),
    );
}
