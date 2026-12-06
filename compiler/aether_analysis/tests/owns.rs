mod common;
use common::{errors, ok};

/// A system whose two tasks take the given paths (line 5 and line 8).
fn tasks(a: &str, b: &str) -> String {
    format!(
        "import boards.SimSat\n@profile(realtime)\nsystem X {{\n board = SimSat.take()\n task t every 1 s owns p = {a} {{ }}\n task u every 1 s\n deadline 1 s\n owns q = {b} {{ }}\n}}"
    )
}

#[test]
fn each_peripheral_has_one_owner() {
    assert_eq!(
        errors(&tasks("board.adc1", "board.adc1")),
        [
            "E0702: peripheral `board.adc1` is already owned @ 8:11 (taken again by task `u`) [first taken by task `t` @ 5:28] help: give the ADC to one task, and send that task commands through a channel"
        ]
    );
    ok(&tasks("board.adc1", "board.uart1"));
    ok(&tasks(
        "board.pins.pa5.into_output()",
        "board.pins.pa6.into_output()",
    ));
    assert_eq!(
        errors(&tasks(
            "board.pins.pa5.into_output()",
            "board.pins.pa5.into_output()"
        )),
        [
            "E0702: peripheral `board.pins.pa5` is already owned @ 8:11 (taken again by task `u`) [first taken by task `t` @ 5:28] help: give the pin to one task, and send that task commands through a channel"
        ]
    );
}

#[test]
fn a_path_and_its_parent() {
    assert_eq!(
        errors(&tasks("board.pins.pa5.into_output()", "board.pins")),
        [
            "E0702: peripheral `board.pins` is already partly owned @ 8:11 (taken whole by task `u`) [`board.pins.pa5` taken by task `t` @ 5:28] help: give the pins to one task, and send that task commands through a channel"
        ]
    );
    assert_eq!(
        errors(&tasks("board.pins", "board.pins.pa5.into_output()")),
        [
            "E0702: peripheral `board.pins.pa5` is already owned, as part of `board.pins` @ 8:11 (taken again by task `u`) [`board.pins` taken by task `t` @ 5:28] help: give the pin to one task, and send that task commands through a channel"
        ]
    );
}

#[test]
fn one_task_taking_twice() {
    assert_eq!(
        errors("import boards.SimSat\n@profile(realtime)\nsystem X {\n board = SimSat.take()\n task t every 1 s\n owns a = board.uart1\n owns b = board.uart1\n { }\n}")
            .iter()
            .map(|e| e.split(" (").next().unwrap().to_string())
            .collect::<Vec<_>>(),
        ["E0702: peripheral `board.uart1` is already owned @ 7:11"]
    );
}
