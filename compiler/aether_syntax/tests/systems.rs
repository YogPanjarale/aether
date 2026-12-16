use aether_syntax::{SourceFile, lex, parse_file, print};

fn p(src: &str) -> String {
    let file = SourceFile::new("t.ae", src);
    let (tokens, lex_errors) = lex(&file);
    assert!(lex_errors.is_empty(), "lexer errors for {src:?}");
    let (ast, errors) = parse_file(&file, &tokens);
    let rendered: Vec<String> = errors.iter().map(|e| e.render(Some(src))).collect();
    assert!(
        errors.is_empty(),
        "unexpected errors for {src:?}:\n{}",
        rendered.join("\n")
    );
    print::file(&ast)
}

fn headlines(src: &str) -> Vec<String> {
    let file = SourceFile::new("t.ae", src);
    let (tokens, _) = lex(&file);
    let (_, errors) = parse_file(&file, &tokens);
    errors
        .iter()
        .map(|e| e.render(Some(src)).lines().next().unwrap_or("").to_string())
        .collect()
}

/// `system S { … }` with one member, printed without the wrapper.
fn member(src: &str) -> String {
    let printed = p(&format!("system S {{\n{src}\n}}"));
    printed
        .strip_prefix("(system S ")
        .and_then(|s| s.strip_suffix(')'))
        .unwrap_or(&printed)
        .to_string()
}

/// `>>` closing two argument lists at the end of a line ends the item: it
/// isn't a shift carrying the line on (SPEC E.21's `PerCore<Channel<...>>`).
#[test]
fn a_closing_double_angle_ends_the_line() {
    let printed = p(
        "system S {\n    executor cores: ThreadPerCore<cores = all>\n    channel hops: PerCore<Channel<UInt32, capacity = 4, overflow = reject>>\n\n    @executor(cores)\n    async task t {\n    }\n}",
    );
    assert!(
        printed.contains("(executor cores ThreadPerCore<cores = all>) (channel hops PerCore<Channel<UInt32, capacity = 4, overflow = reject>>)"),
        "{printed}"
    );
    assert!(printed.contains("task t async"), "{printed}");
}

#[test]
fn board_channels_and_pools() {
    assert_eq!(member("board = SimSat.take()"), "(board = (method SimSat take))");
    assert_eq!(
        member("channel readings: Channel<Reading, capacity = 16, overflow = drop_oldest>"),
        "(channel readings Channel<Reading, capacity = 16, overflow = drop_oldest>)"
    );
    assert_eq!(
        member("pool frames: Pool<Frame, 32>"),
        "(pool frames Pool<Frame, 32>)"
    );
    assert_eq!(p("system Empty {}"), "(system Empty)");
}

#[test]
fn task_headers() {
    let cases = [
        ("task t every 100 ms { }", "(task t every 100ms {})"),
        (
            "task t every 100 ms deadline 20 ms priority 3 { }",
            "(task t every 100ms deadline 20ms priority 3 {})",
        ),
        (
            "task h on to_health.rx min_interval 100 ms deadline 50 ms { }",
            "(task h on to_health.rx min_interval 100ms deadline 50ms {})",
        ),
        // Clauses after the release may come in any order.
        (
            "task t every 1 s priority 2 deadline 200 ms { }",
            "(task t every 1s deadline 200ms priority 2 {})",
        ),
        (
            "task t every 1 s\n    owns adc = board.adc1\n    owns led = board.pins.pa5.into_output()\n{ }",
            "(task t every 1s (owns adc (. board adc1)) (owns led (method (. (. board pins) pa5) into_output)) {})",
        ),
        (
            "task t every 1 s\n    state window: Ring<Reading, 10> = Ring.new()\n    state n: UInt32 = 0\n{ }",
            "(task t every 1s (state window Ring<Reading, 10> (method Ring new)) (state n UInt32 0) {})",
        ),
        (
            "task t every 1 s on fault restart { }",
            "(task t every 1s on fault restart {})",
        ),
        (
            "task t every 1 s on fault ignore { x }",
            "(task t every 1s on fault ignore {x})",
        ),
        (
            "@wcet(1 ms)\ntask t every 1 s { }",
            "(@wcet(1ms) task t every 1s {})",
        ),
        // The header can wrap anywhere before the `{`.
        (
            "task t\n    every 10 ms\n    deadline 2 ms\n{\n    work()\n}",
            "(task t every 10ms deadline 2ms {(call work)})",
        ),
    ];
    for (src, want) in cases {
        assert_eq!(member(src), want, "{src}");
    }
}

#[test]
fn a_header_expression_does_not_swallow_the_body() {
    // `board.adc1 { x }` would be a struct literal anywhere else.
    assert_eq!(
        member("task t every 1 s owns adc = board.adc1 { x }"),
        "(task t every 1s (owns adc (. board adc1)) {x})"
    );
}

#[test]
fn the_demo_main_parses() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/obc/src/main.ae");
    let src = std::fs::read_to_string(path).expect("demo file");
    let printed = p(&src);
    for task in [
        "task sample",
        "task health_check",
        "task build_telemetry",
        "task downlink",
    ] {
        assert!(printed.contains(task), "{task} missing:\n{printed}");
    }
}

#[test]
fn error_messages() {
    let cases: &[(&str, &[&str])] = &[
        (
            "system S { task t { } }",
            &[
                "error[E0101]: expected a release, `every <period>` or `on <channel>.rx min_interval <time>`, found `{`",
            ],
        ),
        (
            "system S { task t on ch.rx { } }",
            &["error[E0101]: expected `min_interval`, found `{`"],
        ),
        (
            "system S { task t every 1 s deadline 1 ms deadline 2 ms { } }",
            &["error[E0101]: `deadline` is given twice"],
        ),
        (
            "system S { task t every 1 s on fault retry { } }",
            &["error[E0101]: expected a fault policy: `restart` or `ignore`, found identifier `retry`"],
        ),
        (
            "system S { task t every 1 s on error restart { } }",
            &["error[E0101]: expected `fault`, found identifier `error`"],
        ),
        (
            "system S { task t every 1 s priority background { } }",
            &["error[E0190]: `priority background` is not supported yet"],
        ),
        (
            "system S { shared status: Status }",
            &["error[E0190]: shared state is not supported yet"],
        ),
        (
            "system S { supervise { } }",
            &["error[E0190]: supervision is not supported yet"],
        ),
        (
            "system S { mode Safe { } }",
            &["error[E0190]: modes are not supported yet"],
        ),
        (
            "system S { @wcet(1 ms) channel c: Channel<UInt8, capacity = 1> }",
            &["error[E0101]: attributes in a system can only go on tasks"],
        ),
        (
            "system S { x = 1 }",
            &[
                "error[E0101]: expected a system item: `board`, `channel`, `pool`, `heap` or `task`, found identifier `x`",
            ],
        ),
        (
            "system S { board SimSat.take() }",
            &["error[E0101]: expected `=`, found identifier `SimSat`"],
        ),
    ];
    for (src, want) in cases {
        assert_eq!(headlines(src), *want, "{src}");
    }
}

#[test]
fn a_broken_task_does_not_lose_the_others() {
    let src = "system S {\n    task a every { }\n    task b every 1 s { }\n}\nfn after() { }";
    assert_eq!(headlines(src).len(), 1, "{:?}", headlines(src));
    let file = SourceFile::new("t.ae", src);
    let (tokens, _) = lex(&file);
    let (ast, _) = parse_file(&file, &tokens);
    let printed = print::file(&ast);
    assert!(
        printed.contains("(task b every 1s {})") && printed.ends_with("(fn after {})"),
        "{printed}"
    );
}

#[test]
fn fuzz_no_panics() {
    let pieces = [
        "system",
        "task",
        "board",
        "channel",
        "pool",
        "every",
        "on",
        "min_interval",
        "deadline",
        "priority",
        "owns",
        "state",
        "fault",
        "restart",
        "ignore",
        "async",
        "@",
        "wcet",
        "=",
        ":",
        ".",
        "{",
        "}",
        "(",
        ")",
        "<",
        ">",
        ",",
        "\n",
        "a",
        "B",
        "1",
        "10 ms",
        "rx",
    ];
    let mut seed: u64 = 0x0DDB_1A5E_5BAD_5EED;
    for _ in 0..20_000 {
        let mut src = String::new();
        for _ in 0..(seed % 32) {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            src.push_str(pieces[(seed % pieces.len() as u64) as usize]);
            src.push(' ');
        }
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let file = SourceFile::new("t.ae", src.clone());
        let (tokens, _) = lex(&file);
        let (_, errors) = parse_file(&file, &tokens);
        for e in &errors {
            let _ = e.render(Some(&src));
        }
    }
}
