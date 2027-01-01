mod common;
use common::{errors, ok};

use aether_resolve::{MemoryFs, check};
use aether_syntax::SourceFile;

fn timings(measured: &[(String, String, u64, i64)], own: bool) -> Vec<aether_analysis::Timing> {
    measured
        .iter()
        .map(|(system, task, activations, longest)| aether_analysis::Timing {
            system: system.clone(),
            task: task.clone(),
            activations: *activations,
            longest: *longest,
            own: own.then_some(*longest),
        })
        .collect()
}

fn report(src: &str) -> String {
    measured_report(src, None)
}

/// The report with the simulator's measurements:
/// `(system, task, activations, longest in ns)`, with no blocking in them.
fn measured_report(src: &str, measured: Option<&[(String, String, u64, i64)]>) -> String {
    let (program, res, diags) = check(SourceFile::new("main.ae", src), &MemoryFs::default());
    assert!(diags.is_empty(), "{diags:#?}");
    let res = res.unwrap();
    let (types, errors) = aether_types::analyse(&program, &res);
    assert!(errors.is_empty(), "{errors:#?}");
    aether_analysis::schedule_report(
        &program,
        &res,
        &types,
        measured
            .map(|m| timings(m, true))
            .as_ref()
            .map(|m| (m.as_slice(), aether_analysis::Measured::Simulator)),
    )
}

/// The report with times measured on the board.
fn board_report(src: &str, measured: &[(String, String, u64, i64)]) -> String {
    let (program, res, diags) = check(SourceFile::new("main.ae", src), &MemoryFs::default());
    assert!(diags.is_empty(), "{diags:#?}");
    let res = res.unwrap();
    let (types, errors) = aether_types::analyse(&program, &res);
    assert!(errors.is_empty(), "{errors:#?}");
    aether_analysis::schedule_report(
        &program,
        &res,
        &types,
        Some((&timings(measured, false), aether_analysis::Measured::Board)),
    )
}

#[test]
fn times_measured_on_the_board_say_so() {
    let r = board_report(
        &sys("task beat every 10 ms deadline 2 ms priority 2 {}"),
        &[("X".into(), "beat".into(), 1200, 41_000)],
    );
    assert!(
        r.contains("no @wcet; ~41 us measured on the board, the longest of 1200 activations"),
        "{r}"
    );
    assert!(
        r.contains("(~: measured on the board, not a bound; add @wcet for a proof)"),
        "{r}"
    );
}

/// A system whose tasks are `tasks`, starting at line 3.
fn sys(tasks: &str) -> String {
    format!("@profile(realtime)\nsystem X {{\n{tasks}\n}}")
}

#[test]
fn deadlines() {
    // fast: 2 ms every 5 ms; slow (4 ms) is preempted twice: 8 ms.
    let tight = "@wcet(2 ms)\ntask fast every 5 ms priority 3 {}\n@wcet(4 ms)\ntask slow every 20 ms deadline 5 ms priority 2 {}";
    assert_eq!(
        errors(&sys(tight)),
        [
            "E0603: task `slow` can miss its deadline @ 6:23 (deadline 5 ms) note: worst-case response time is 8 ms:\n  own execution      4 ms  (@wcet, main.ae:5)\n  interference fast  4 ms  (higher priority, 2 releases) help: relax the deadline to at least 8 ms, or reduce the execution time of `slow` or of higher-priority tasks"
        ]
    );
    ok(&sys(&tight.replace("deadline 5 ms", "deadline 8 ms")));
    // Without a written deadline, the label is on the period.
    assert_eq!(
        errors(&sys("@wcet(6 ms)\ntask a every 5 ms {}"))[0]
            .split(" note")
            .next()
            .unwrap(),
        "E0603: task `a` can miss its deadline @ 4:8 (deadline 5 ms (the period))"
    );
    // A load that never settles within the period.
    assert!(
        errors(&sys(
            "@wcet(3 ms)\ntask a every 5 ms priority 2 {}\n@wcet(3 ms)\ntask b every 5 ms priority 1 {}"
        ))[0]
            .contains("worst-case response time is more than 5 ms:")
    );
}

#[test]
fn equal_priorities_and_blocking_count() {
    let e = errors(&sys(
        "@wcet(2 ms)\ntask a every 10 ms priority 1 {}\n@wcet(2 ms)\ntask b every 10 ms deadline 3 ms priority 1 {}",
    ));
    assert!(
        e[0].contains("interference a  2 ms  (same priority, 1 release)"),
        "{e:?}"
    );
    // `own blocking` comes from the task's `uses` (SPEC 8.1).
    let e = errors(&format!(
        "import boards.SimSat\n{}",
        sys(
            "board = SimSat.take()\n@wcet(1 ms)\ntask a every 1 ms\nowns adc = board.adc1\n{ let _ = adc.read(0) }"
        )
    ));
    assert!(
        e[0].contains("own blocking   50 us  (uses block(50 us))"),
        "{e:?}"
    );
}

#[test]
fn the_report() {
    assert_eq!(
        report(&sys(
            "@wcet(1 ms)\ntask fast every 5 ms priority 3 {}\n@wcet(4 ms)\ntask slow every 20 ms priority 2 {}"
        )),
        "Schedule report · system X · profile realtime\n\n  task  prio  period  deadline  wcet  blocking  response  slack\n  fast  3     5 ms    5 ms      1 ms  0         1 ms      4 ms\n  slow  2     20 ms   20 ms     4 ms  0         5 ms      15 ms\n\n  utilisation 40.0 % · all deadlines met\n\n  assumptions (2):\n    fast  @wcet(1 ms)  main.ae:3\n    slow  @wcet(4 ms)  main.ae:5\n"
    );
    // Without priorities: deadline-monotonic. Without `@wcet`: not analysed,
    // and neither is any task below it.
    let r = report(&sys(
        "@wcet(1 ms)\ntask a every 10 ms {}\ntask b every 10 ms deadline 5 ms {}\n channel c: Channel<UInt8, capacity = 1, overflow = drop_oldest>\n@wcet(1 ms)\ntask s on c.rx min_interval 20 ms priority 9 { let x = c.rx.take() }",
    ));
    assert!(
        r.contains("  s     9     ≥ 20 ms  20 ms     1 ms  0         1 ms      19 ms\n"),
        "{r}"
    );
    assert!(
        r.contains("  b     auto  10 ms    5 ms      ?     0         ?         ?\n"),
        "{r}"
    );
    assert!(
        r.contains("  a     auto  10 ms    10 ms     1 ms  0         ?         ?\n"),
        "{r}"
    );
    assert!(r.contains("utilisation 5.0 % · 2 tasks not analysed"), "{r}");
    assert!(r.contains("    b  no @wcet     main.ae:5\n"), "{r}");
}

#[test]
fn estimates_fill_in_missing_wcets_but_never_make_errors() {
    let src = sys(
        "@wcet(2 ms)\ntask fast every 5 ms priority 3 {}\ntask slow every 20 ms deadline 5 ms priority 2 {}\ntask quiet on ch.rx min_interval 50 ms priority 1 {}",
    );
    let src = src.replace(
        "system X {\n",
        "system X {\nchannel ch: Channel<UInt8, capacity = 1, overflow = reject>\n",
    );
    // `check` knows nothing of estimates.
    ok(&src);
    let m = |task: &str, n: u64, ns: i64| ("main.X".to_string(), task.to_string(), n, ns);
    // `slow` measured at 4 ms: with `fast` it passes its 5 ms deadline.
    // `quiet` was never released, so it has no estimate.
    let measured = [m("fast", 9, 1_000), m("slow", 3, 4_000_000), m("quiet", 0, 0)];
    let out = measured_report(&src, Some(&measured));
    let rows: Vec<&str> = out
        .lines()
        .filter(|l| l.starts_with("  slow") || l.contains("utilisation"))
        .collect();
    assert_eq!(
        rows,
        [
            "  slow   2     20 ms    5 ms      ~4 ms  0         ~8 ms     ~-3 ms",
            "  utilisation 60.0 % · 1 deadline missed by estimate · 1 task not analysed · 1 execution time estimated",
        ],
        "{out}"
    );
    assert!(
        out.contains("no @wcet; ~4 ms measured, the longest of 3 activations in 10 s"),
        "{out}"
    );
    assert!(out.contains("not a bound"), "{out}");
}

/// The warnings for a program without errors, as text.
fn warnings(src: &str) -> Vec<String> {
    let (program, res, diags) = check(SourceFile::new("main.ae", src), &MemoryFs::default());
    assert!(diags.is_empty(), "{diags:#?}");
    let res = res.unwrap();
    let (types, errors) = aether_types::analyse(&program, &res);
    assert!(errors.is_empty(), "{errors:#?}");
    assert_eq!(aether_analysis::check(&program, &res, &types), []);
    aether_analysis::warnings(&program, &res, &types)
        .iter()
        .map(|d| d.render(Some(src)))
        .collect()
}

#[test]
fn a_system_with_some_wcets_warns_about_the_rest() {
    // None, or all of them: nothing to say.
    assert!(warnings(&sys("task a every 10 ms {}\ntask b every 20 ms {}")).is_empty());
    assert!(warnings(&sys("@wcet(1 ms)\ntask a every 10 ms {}")).is_empty());
    // `c` can't be analysed either, since `b` can delay it; `a` can be.
    let w = warnings(&sys(
        "@wcet(1 ms)\ntask a every 10 ms priority 3 {}\ntask b every 20 ms priority 2 {}\n@wcet(1 ms)\ntask c every 30 ms priority 1 {}\ntask d every 40 ms priority 1 {}",
    ));
    assert_eq!(w.len(), 1);
    assert!(
        w[0].starts_with(
            "warning[W0606]: the deadlines of system `X` are only partly checked: `b` and `d` have no `@wcet`\n"
        ),
        "{}",
        w[0]
    );
    assert!(
        w[0].contains("note: `c` isn't analysed either: a task without `@wcet` can delay it"),
        "{}",
        w[0]
    );
}

#[test]
fn a_wcet_the_measurements_pass_is_reported() {
    let src =
        sys("@wcet(1 ms)\ntask a every 10 ms priority 3 {}\n@wcet(2 ms)\ntask b every 20 ms priority 2 {}");
    let at = |a: i64| {
        [
            ("main.X".to_string(), "a".to_string(), 1000, a),
            ("main.X".to_string(), "b".to_string(), 500, 2_000_000),
        ]
    };
    // As long as declared is fine.
    let fine = measured_report(&src, Some(&at(1_000_000)));
    assert_eq!(fine, report(&src));
    let r = measured_report(&src, Some(&at(1_500_000)));
    assert!(
        r.contains(" · 1 @wcet exceeded, so the responses don't hold\n") && !r.contains("all deadlines met"),
        "{r}"
    );
    assert!(
        r.contains("@wcet(1 ms) exceeded: 1.5 ms measured, the longest of 1000 activations in 10 s"),
        "{r}"
    );
    let r = board_report(&src, &at(1_500_000));
    assert!(
        r.contains("@wcet(1 ms) exceeded: 1.5 ms measured on the board, the longest of 1000 activations "),
        "{r}"
    );
}
