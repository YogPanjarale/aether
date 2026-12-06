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
    aether_analysis::memory_report(&program, &res, &types, None, &[])
}

/// A system with one channel of `T` (capacity 1), and `decls` before it.
fn channel_of(decls: &str, t: &str) -> String {
    let r = report(&format!(
        "{decls}\n@profile(realtime)\nsystem X {{\n channel c: Channel<{t}, capacity = 1, overflow = drop_oldest>\n}}"
    ));
    // The channel's size, minus its 16-byte header.
    let line = r.lines().find(|l| l.contains("channel ")).unwrap();
    let size: u64 = line.split_whitespace().nth(2).unwrap().parse().unwrap();
    (size - 16).to_string()
}

#[test]
fn sizes_follow_spec_4() {
    assert_eq!(channel_of("", "UInt8"), "1");
    assert_eq!(channel_of("", "Size"), "8");
    assert_eq!(channel_of("", "Volt"), "4");
    assert_eq!(channel_of("", "Duration"), "8");
    assert_eq!(channel_of("", "(UInt8, UInt32)"), "8");
    assert_eq!(channel_of("", "[UInt16; 5]"), "10");
    assert_eq!(channel_of("", "UInt32?"), "8");
    assert_eq!(channel_of("", "Vec<UInt8, 4>"), "16");
    assert_eq!(
        channel_of("struct P { pub a: UInt8\n pub b: UInt64\n pub c: UInt8 }", "P"),
        "24"
    );
    // An enum is its tag, then its largest payload.
    assert_eq!(channel_of("enum E { A; B(UInt32); C(UInt8) }", "E"), "8");
    assert_eq!(channel_of("@repr(UInt16)\nenum E { A; B }", "E"), "2");
}

#[test]
fn the_report_leaves_out_empty_sections() {
    assert_eq!(
        report("@profile(realtime)\nsystem X { }"),
        "Memory report · system X · profile realtime\n\n  stack: computed by `aether build` from the compiled code\n"
    );
    let r = report("@profile(realtime)\nsystem X {\n pool p: Pool<UInt64, 100>\n}");
    assert!(r.contains("  pools  slots  slot size  bitmap  total\n  p      100    8 B        16 B    816 B\n  total                            816 B\n"), "{r}");
}

#[test]
fn budgets() {
    let sys = |budget: &str| {
        format!(
            "@profile(realtime)\n@budget({budget})\nsystem X {{\n channel c: Channel<UInt64, capacity = 8, overflow = drop_oldest>\n pool p: Pool<UInt64, 8>\n}}"
        )
    };
    // 8 × 8 + 16 = 80 B static; 8 × 8 + 8 = 72 B of pool.
    ok(&sys("static = 80 B, pool = 72 B"));
    assert_eq!(
        errors(&sys("static = 79 B")),
        [
            "E0505: static memory of system `X` exceeds its budget @ 4:10 (`c` is the largest part: 80 B) [budget: 79 B static @ 2:1] note: static memory is 80 B, over the budget of 79 B:\n  channel  c  80 B help: reduce a channel's capacity or a task's state, or raise `static` in `@budget`"
        ]
    );
    assert_eq!(
        errors(&sys("pool = 71 B"))[0].split(" (").next().unwrap(),
        "E0502: pool memory of system `X` exceeds its budget @ 5:7"
    );
}

const TWO_TASKS: &str = "@profile(realtime)
@budget(stack = 1 KiB)
system S {
 task a every 10 ms { }
 task b every 10 ms { }
}";

fn with_stacks(stacks: &[(&str, &str, u64)]) -> (String, Vec<String>) {
    let (program, res, _) = check(SourceFile::new("main.ae", TWO_TASKS), &MemoryFs::default());
    let res = res.unwrap();
    let (types, _) = aether_types::analyse(&program, &res);
    let stacks: Vec<(String, String, u64)> = stacks
        .iter()
        .map(|(s, t, b)| (s.to_string(), t.to_string(), *b))
        .collect();
    let report = aether_analysis::memory_report(&program, &res, &types, Some(&stacks), &[]);
    let errors = aether_analysis::stack_check(&program, &res, &types, &stacks, &[])
        .iter()
        .map(|d| {
            let l = d.main_label().unwrap();
            format!("{} {}:{} {}", d.code.unwrap(), l.line, l.column, l.text)
        })
        .collect();
    (report, errors)
}

#[test]
fn the_stack_table_lists_each_task() {
    let (report, errors) = with_stacks(&[("S", "a", 200), ("S", "b", 300)]);
    assert!(
        report.contains("  stack  size\n  a      200 B\n  b      300 B\n  total  500 B of 1.0 KiB\n"),
        "{report}"
    );
    assert_eq!(errors, Vec::<String>::new());
    // Without stacks, the report says where they come from.
    let (program, res, _) = check(SourceFile::new("main.ae", TWO_TASKS), &MemoryFs::default());
    let res = res.unwrap();
    let (types, _) = aether_types::analyse(&program, &res);
    let report = aether_analysis::memory_report(&program, &res, &types, None, &[]);
    assert!(report.contains("stack: computed by `aether build`"), "{report}");
}

#[test]
fn e0501_names_the_largest_task() {
    let (_, errors) = with_stacks(&[("S", "a", 900), ("S", "b", 300)]);
    assert_eq!(errors, ["E0501 4:7 `a` is the largest part: 900 B"]);
    // A system with another name isn't affected.
    let (_, errors) = with_stacks(&[("T", "a", 9000)]);
    assert_eq!(errors, Vec::<String>::new());
}
