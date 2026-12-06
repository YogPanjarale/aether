mod common;
use common::{errors, ok};

use aether_resolve::{MemoryFs, check};
use aether_syntax::SourceFile;

fn report(src: &str) -> String {
    let (program, res, diags) = check(SourceFile::new("main.ae", src), &MemoryFs::default());
    assert!(diags.is_empty(), "{diags:#?}");
    let res = res.unwrap();
    let (types, errors) = aether_types::analyse(&program, &res);
    assert!(errors.is_empty(), "{errors:#?}");
    aether_analysis::schedule_report(&program, &res, &types)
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
