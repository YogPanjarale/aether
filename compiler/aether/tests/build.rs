//! `aether build`: object files, and programs linked with the runtime.

use std::process::Command;

fn aether(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_aether"))
        .args(args)
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
        .output()
        .unwrap()
}

#[test]
fn build_writes_an_object_file() {
    let dir = std::env::temp_dir().join(format!("aether-build-{}", std::process::id()));
    let out = dir.to_str().unwrap();
    let r = aether(&[
        "build",
        "--no-link",
        "--out-dir",
        out,
        "compiler/aether_llvm/tests/programs/basics.ae",
    ]);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    assert!(dir.join("basics.o").is_file());
    let r = aether(&[
        "build",
        "--release",
        "--no-link",
        "--out-dir",
        out,
        "compiler/aether_llvm/tests/programs/more.ae",
    ]);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    assert!(dir.join("more.o").is_file());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_program_without_a_system_has_nothing_to_link() {
    let dir = std::env::temp_dir().join(format!("aether-build-none-{}", std::process::id()));
    let r = aether(&[
        "build",
        "--out-dir",
        dir.to_str().unwrap(),
        "compiler/aether_llvm/tests/programs/collections.ae",
    ]);
    assert_eq!(r.status.code(), Some(1));
    let err = String::from_utf8_lossy(&r.stderr);
    assert!(err.contains("nothing to run"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The demo builds, links and runs for 5 simulated seconds. Its battery
/// and temperature stay in range on the simulated board, and the
/// downlink never fails, so all it prints is the telemetry the ground side
/// receives.
#[test]
fn the_demo_builds_and_runs() {
    let dir = std::env::temp_dir().join(format!("aether-build-demo-{}", std::process::id()));
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_aether"));
    cmd.args([
        "build",
        "--out-dir",
        dir.to_str().unwrap(),
        "examples/obc/src/main.ae",
    ])
    .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    if let Some(rt) = aether_tests::build_runtime() {
        cmd.env("AETHER_RT_LIB", rt);
    }
    let r = cmd.output().unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let run = Command::new(dir.join("main"))
        .args(["--for", "5s"])
        .output()
        .unwrap();
    assert_eq!(run.status.code(), Some(0));
    // One housekeeping packet a second reaches the ground, and nothing
    // else is printed.
    let out = String::from_utf8_lossy(&run.stdout);
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 5, "{out}");
    for (seq, line) in lines.iter().enumerate() {
        assert!(
            line.contains(&format!(
                "] ground uart1: Housekeeping seq={seq} op_mode=Nominal temp="
            )),
            "{out}"
        );
        assert!(line.ends_with(" faults=0"), "{out}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn build_needs_a_file() {
    let r = aether(&["build"]);
    assert_eq!(r.status.code(), Some(2));
    let r = aether(&["build", "--fast", "x.ae"]);
    assert_eq!(r.status.code(), Some(2));
}

/// `aether sim --jit` runs programs in LLVM's JIT with the same results as
/// the linked simulator: the demo with its eclipse script, a program a
/// fault stops (exit code 1), and a program over its stack budget, which
/// is still `E0501` and never runs.
#[test]
fn aether_sim_jit_matches_the_linked_simulator() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let sim = |args: &[&str]| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_aether"));
        cmd.arg("sim").args(args).current_dir(root);
        if let Some(rt) = aether_tests::build_runtime() {
            cmd.env("AETHER_RT_LIB", rt);
        }
        cmd.output().unwrap()
    };
    for (args, code) in [
        (
            &[
                "--script",
                "examples/obc/test/eclipse.sim",
                "examples/obc/src/main.ae",
            ][..],
            0,
        ),
        (&["--for", "1s", "tests/ui/run/fault_stops.ae"][..], 1),
    ] {
        let linked = sim(args);
        let jit = sim(&[&["--jit"], args].concat());
        let out = String::from_utf8_lossy(&jit.stdout);
        assert_eq!(
            jit.status.code(),
            Some(code),
            "{out}{}",
            String::from_utf8_lossy(&jit.stderr)
        );
        assert_eq!(linked.status.code(), Some(code));
        assert_eq!(out, String::from_utf8_lossy(&linked.stdout), "{args:?}");
        assert!(jit.stderr.is_empty(), "{}", String::from_utf8_lossy(&jit.stderr));
    }
    let over = sim(&["--jit", "tests/ui/memory/stack-over-budget.ae"]);
    let err = String::from_utf8_lossy(&over.stderr);
    assert_eq!(over.status.code(), Some(1), "{err}");
    assert!(
        err.contains("error[E0501]: stack memory of system `Deep` exceeds its budget"),
        "{err}"
    );
    assert!(over.stdout.is_empty());
}

/// `aether sim` builds the demo and runs it with its eclipse script: every
/// expectation is met, and the run ends with the summary line.
#[test]
fn aether_sim_runs_the_demo_with_its_script() {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_aether"));
    cmd.args([
        "sim",
        "--script",
        "examples/obc/test/eclipse.sim",
        "examples/obc/src/main.ae",
    ])
    .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    if let Some(rt) = aether_tests::build_runtime() {
        cmd.env("AETHER_RT_LIB", rt);
    }
    let r = cmd.output().unwrap();
    let out = String::from_utf8_lossy(&r.stdout);
    assert_eq!(
        r.status.code(),
        Some(0),
        "{out}{}",
        String::from_utf8_lossy(&r.stderr)
    );
    let lines: Vec<&str> = out.lines().collect();
    let summary = lines
        .iter()
        .position(|l| l.contains("finished ·"))
        .expect("a summary line");
    assert_eq!(
        lines[summary],
        "[10 s] finished · 0 deadline misses · 44 faults · 9 packets received · 0 writes refused as busy"
    );
    assert_eq!(lines.len() - summary - 1, 5, "{out}");
    assert!(lines[summary + 1..].iter().all(|l| l.contains(": met")), "{out}");
    assert!(
        out.contains("] warn downlink: downlink failed: Disconnected"),
        "{out}"
    );
}

/// The ground commands the demo into safe mode and back (`test/command.sim`):
/// each `SetMode` goes up `uart2`, the `uplink` task decodes it, and the
/// next housekeeping packet reports the new mode.
#[test]
fn the_ground_commands_the_demo_satellite() {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_aether"));
    cmd.args([
        "sim",
        "--for",
        "7s",
        "--script",
        "examples/obc/test/command.sim",
        "examples/obc/src/main.ae",
    ])
    .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    if let Some(rt) = aether_tests::build_runtime() {
        cmd.env("AETHER_RT_LIB", rt);
    }
    let r = cmd.output().unwrap();
    let out = String::from_utf8_lossy(&r.stdout);
    assert_eq!(
        r.status.code(),
        Some(0),
        "{out}{}",
        String::from_utf8_lossy(&r.stderr)
    );
    // Each line's text after its time, in order.
    let lines: Vec<&str> = out
        .lines()
        .filter_map(|l| l.split_once("] ").map(|(_, t)| t))
        .collect();
    let at = |what: &str, from: usize| {
        from + lines[from..]
            .iter()
            .position(|l| l.starts_with(what))
            .unwrap_or_else(|| panic!("no `{what}` after line {from}:\n{out}"))
    };
    let sent = at("ground uart2: sent SetMode seq=0 op_mode=Safe", 0);
    let taken = at("info uplink: command: mode Safe", sent);
    // The first packet in safe mode comes at once (3 s); then the satellite
    // saves power and sends nothing more until 8 s, so the next packet is
    // after the command back to nominal (6 s).
    let safe = at("ground uart1: Housekeeping seq=3 op_mode=Safe ", taken);
    let sent = at("ground uart2: sent SetMode seq=1 op_mode=Nominal", safe);
    assert!(
        !lines[safe + 1..sent]
            .iter()
            .any(|l| l.starts_with("ground uart1:")),
        "a packet in safe mode's quiet time:\n{out}"
    );
    let taken = at("info uplink: command: mode Nominal", sent);
    at("ground uart1: Housekeeping seq=4 op_mode=Nominal ", taken);
    assert!(
        out.contains("[6.001 s] ground uart1: Housekeeping seq=4 "),
        "{out}"
    );
    assert!(out.contains("expect line 7: met at 2.6 s"), "{out}");
}

/// A bad option for `sim` is a usage error.
#[test]
fn a_wcet_that_is_too_short_is_reported() {
    // Reported, and no fault: the run finishes and exits with 0. The ADC
    // read's 50 us are blocking, so they count in the longest activation
    // and not in the last number, which `@wcet` is compared with.
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_aether"));
    cmd.args([
        "sim",
        "--for",
        "60ms",
        "--timing",
        "tests/ui/run/wcet-exceeded.ae",
    ])
    .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    if let Some(rt) = aether_tests::build_runtime() {
        cmd.env("AETHER_RT_LIB", rt);
    }
    let r = cmd.output().unwrap();
    let out = String::from_utf8_lossy(&r.stdout);
    assert_eq!(r.status.code(), Some(0), "{out}");
    assert_eq!(out.matches("] warning slow: ran for ").count(), 1, "{out}");
    assert!(
        out.contains("[60 ms] finished · 0 deadline misses · 0 faults · 0 packets received · 0 writes refused as busy · 2 tasks over their @wcet\n"),
        "{out}"
    );
    assert!(
        out.contains("timing wcet-exceeded.Over reader 3 50050 50\n"),
        "{out}"
    );
}

#[test]
fn aether_sim_rejects_unknown_options() {
    let r = Command::new(env!("CARGO_BIN_EXE_aether"))
        .args(["sim", "--fast", "main.ae"])
        .output()
        .unwrap();
    assert_eq!(r.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&r.stderr).contains("unknown option `--fast` for `sim`"));
}

/// Project mode: `aether new` makes a project, and `check`, `build` and
/// `sim` work on it without a file.
#[test]
fn projects_work_without_a_file() {
    let base = std::env::temp_dir().join(format!("aether-project-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let aether = |dir: &std::path::Path, args: &[&str]| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_aether"));
        cmd.args(args).current_dir(dir);
        if let Some(rt) = aether_tests::build_runtime() {
            cmd.env("AETHER_RT_LIB", rt);
        }
        cmd.output().unwrap()
    };
    let r = aether(&base, &["new", "hello_sat"]);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let project = base.join("hello_sat");
    assert!(project.join("aether.toml").is_file());

    let r = aether(&project, &["check"]);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    // From a directory inside the project too.
    let r = aether(&project.join("src"), &["check"]);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));

    let r = aether(&project, &["build"]);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(
        String::from_utf8_lossy(&r.stderr),
        "Built target/host/debug/hello_sat\n"
    );
    assert!(project.join("target/host/debug/hello_sat").is_file());

    let r = aether(&project, &["sim", "--for", "2s"]);
    assert_eq!(
        String::from_utf8_lossy(&r.stdout),
        "[70 ns] info heartbeat: heartbeat 1\n[1 s] info heartbeat: heartbeat 2\n[2 s] finished · 0 deadline misses · 0 faults · 0 packets received · 0 writes refused as busy\n"
    );

    // A second project of the same name is refused, and outside a project
    // a file is needed.
    assert_eq!(aether(&base, &["new", "hello_sat"]).status.code(), Some(1));
    let r = aether(&base, &["check"]);
    assert_eq!(r.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&r.stderr).contains("there's no `aether.toml` here"));
    std::fs::remove_dir_all(&base).unwrap();
}

/// `aether sim --trace` prints scheduling events among the output, and
/// `--trace-file` writes a timeline in the Chrome trace format.
#[test]
fn aether_sim_traces() {
    let json = std::env::temp_dir().join(format!("aether-trace-{}.json", std::process::id()));
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_aether"));
    cmd.args(["sim", "--for", "2ms", "--trace", "--trace-file"])
        .arg(&json)
        .arg("tests/ui/run/preemption.ae")
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    if let Some(rt) = aether_tests::build_runtime() {
        cmd.env("AETHER_RT_LIB", rt);
    }
    let r = cmd.output().unwrap();
    assert_eq!(r.status.code(), Some(0), "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(
        String::from_utf8_lossy(&r.stdout),
        "[0] trace beat: start
[10 ns] info beat: beat
[20 ns] trace beat: end, response 20 ns
[20 ns] trace crunch: start, 20 ns after its release
[40 ns] info crunch: crunch starts
[1 ms] trace crunch: preempted
[1 ms] trace beat: start, 10 ns after its release
[1 ms] info beat: beat
[1 ms] trace beat: end, response 30 ns
[1 ms] trace crunch: resumed
[2 ms] trace crunch: still running when the run ends
[2 ms] finished · 0 deadline misses · 0 faults · 0 packets received · 0 writes refused as busy
"
    );
    let text = std::fs::read_to_string(&json).unwrap();
    std::fs::remove_file(&json).unwrap();
    assert!(text.starts_with("{\"traceEvents\":[\n"), "{text}");
    assert!(text.ends_with("\n]}\n"), "{text}");
    // A name row and a sort row for each task and the ground, and a bar for
    // each stretch run: beat twice, crunch twice.
    assert_eq!(text.matches("\"thread_name\"").count(), 3, "{text}");
    assert_eq!(text.matches("\"ph\":\"X\"").count(), 4, "{text}");
    assert!(
        text.contains("{\"ph\":\"X\",\"name\":\"crunch\",\"pid\":1,\"tid\":0,\"ts\":0.020,\"dur\":999.990}"),
        "{text}"
    );
}

/// The demo script (`examples/obc/demo.sh`, which DEMO.md follows) runs
/// straight through and prints what `examples/obc/demo.expected` records.
/// `BLESS=1` rewrites the record.
#[test]
fn the_demo_script_runs_as_recorded() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let mut cmd = Command::new("bash");
    cmd.args(["examples/obc/demo.sh", "--no-pause"])
        .env("AETHER", env!("CARGO_BIN_EXE_aether"))
        .current_dir(root);
    if let Some(rt) = aether_tests::build_runtime() {
        cmd.env("AETHER_RT_LIB", rt);
    }
    let r = cmd.output().unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let out = String::from_utf8_lossy(&r.stdout);
    let expected = std::path::Path::new(root).join("examples/obc/demo.expected");
    if std::env::var_os("BLESS").is_some() {
        std::fs::write(&expected, out.as_bytes()).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&expected).unwrap_or_default();
    assert!(
        out == want,
        "the demo's output changed; check it, then run with BLESS=1:\n{out}"
    );
}

/// The M2 demo, without its live step: the shared packet, three mistakes,
/// the size report and the budget. Sizes are of the release runtime, as a
/// presenter builds it.
#[test]
fn the_web_demo_script_runs_as_recorded() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let Some(rt) = aether_tests::build_browser_runtime_release() else {
        panic!("the browser runtime didn't build: is the wasm32-unknown-unknown target installed?");
    };
    let r = Command::new("bash")
        .args(["examples/web/demo.sh", "--no-pause", "--no-live"])
        .env("AETHER", env!("CARGO_BIN_EXE_aether"))
        .env("AETHER_RT_WASM_LIB", rt)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let out = String::from_utf8_lossy(&r.stdout);
    let expected = std::path::Path::new(root).join("examples/web/demo.expected");
    if std::env::var_os("BLESS").is_some() {
        std::fs::write(&expected, out.as_bytes()).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&expected).unwrap_or_default();
    assert!(
        out == want,
        "the demo's output changed; check it, then run with BLESS=1:\n{out}"
    );
}

/// The M3 demo script (`examples/native/demo.sh`) without its live step
/// prints what `examples/native/demo.expected` records. BLESS=1 records it.
#[test]
fn the_native_demo_script_runs_as_recorded() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let r = Command::new("bash")
        .args(["examples/native/demo.sh", "--no-pause", "--no-live"])
        .env("AETHER", env!("CARGO_BIN_EXE_aether"))
        .current_dir(root)
        .output()
        .unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let out = String::from_utf8_lossy(&r.stdout);
    let expected = std::path::Path::new(root).join("examples/native/demo.expected");
    if std::env::var_os("BLESS").is_some() {
        std::fs::write(&expected, out.as_bytes()).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&expected).unwrap_or_default();
    assert!(
        out == want,
        "the demo's output changed; check it, then run with BLESS=1:\n{out}"
    );
}

/// A Shrike-Lite program builds into an ELF file and a `.uf2` file for the
/// RP2040; `aether sim` and `aether flash` say what they're for.
#[test]
fn shrike_lite_programs_build_for_the_rp2040() {
    let Some(rt) = aether_tests::build_rp2040_runtime() else {
        panic!("the RP2040 runtime didn't build: is the thumbv6m-none-eabi target installed?");
    };
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let dir = std::env::temp_dir().join(format!("aether-shrike-{}", std::process::id()));
    let r = Command::new(env!("CARGO_BIN_EXE_aether"))
        .args(["build", "--out-dir"])
        .arg(&dir)
        .arg("examples/shrike/blink/src/main.ae")
        .env("AETHER_RT_RP2040_LIB", &rt)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let elf = std::fs::read(dir.join("main.elf")).unwrap();
    // A 32-bit ARM executable that starts at `aether_reset`.
    assert_eq!(&elf[..6], b"\x7fELF\x01\x01");
    assert_eq!(u16::from_le_bytes([elf[18], elf[19]]), 40, "EM_ARM");
    let uf2 = std::fs::read(dir.join("main.uf2")).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(uf2.len() % 512, 0);
    let word = |block: usize, i: usize| {
        let at = block * 512 + i * 4;
        u32::from_le_bytes(uf2[at..at + 4].try_into().unwrap())
    };
    // The boot loader's page first, then the vector table's, whose first
    // word is the initial stack pointer: the top of RAM.
    assert_eq!(word(0, 3), 0x1000_0000);
    assert_eq!(word(0, 7), aether_llvm::uf2::RP2040_FAMILY);
    assert_eq!(word(1, 3), 0x1000_0100);
    assert_eq!(word(1, 8), 0x2004_0000);
    let blocks = uf2.len() / 512;
    assert_eq!(word(blocks - 1, 6) as usize, blocks);

    let sim = Command::new(env!("CARGO_BIN_EXE_aether"))
        .args(["sim", "examples/shrike/blink/src/main.ae"])
        .current_dir(root)
        .output()
        .unwrap();
    assert_eq!(sim.status.code(), Some(2));
    assert_eq!(
        String::from_utf8_lossy(&sim.stderr),
        "error: `aether sim` runs SimSat programs; this one is for the ShrikeLite board\n\
         note: build it with `aether build` and copy the `.uf2` file to the board\n"
    );
    // `flash` checks the board before waiting for one.
    std::fs::create_dir_all(&dir).unwrap();
    let flash = Command::new(env!("CARGO_BIN_EXE_aether"))
        .arg("flash")
        .arg(format!("{root}/tests/ui/run/preemption.ae"))
        .current_dir(&dir)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(
        flash.status.code(),
        Some(2),
        "{}",
        String::from_utf8_lossy(&flash.stderr)
    );
    assert!(
        String::from_utf8_lossy(&flash.stderr)
            .contains("`aether flash` is for real boards; this program is for SimSat"),
        "{}",
        String::from_utf8_lossy(&flash.stderr)
    );
}

/// `aether monitor --from`: the ground side reads what a board sent over
/// USB serial, prints its log lines and decodes its packets, and keeps the
/// times the board measured for `aether report schedule`.
#[test]
fn monitor_decodes_what_the_board_sent() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let dir = std::env::temp_dir().join(format!("aether-monitor-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // A ChipTemperature packet (APID 0x050): reading 1, 27.12 °C, raw 876.
    let mut packet = vec![
        0x08, 0x50, 0xC0, 0x01, 0x00, 0x09, 0, 0, 0, 1, 0x0A, 0x98, 0x03, 0x6C,
    ];
    let mut crc: u16 = 0xFFFF;
    for b in &packet {
        crc ^= u16::from(*b) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x1021
            } else {
                crc << 1
            };
        }
    }
    packet.extend(crc.to_be_bytes());
    let hex: String = packet.iter().map(|b| format!("{b:02x}")).collect();
    let capture = dir.join("capture.txt");
    // As the board sends them: CRLF from Windows, and a packet cut short
    // when the capture ended.
    std::fs::write(
        &capture,
        format!(
            "[1 s] info measure: reading 1: 27.12 °C, raw 876\r\n#1000012000 {hex}\r\n\
             timing Thermometer heartbeat 20 9000\r\ntiming Thermometer measure 10 61000\r\n\
             timing Thermometer measure 11 64000\r\n#1000013000 0850c0\r\n"
        ),
    )
    .unwrap();
    let program = format!("{root}/examples/shrike/thermometer/src/main.ae");
    let aether = |args: &[&str]| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_aether"));
        cmd.args(args).current_dir(&dir);
        if let Some(rt) = aether_tests::build_runtime() {
            cmd.env("AETHER_RT_LIB", rt);
        }
        cmd.output().unwrap()
    };
    let r = aether(&["monitor", "--from", capture.to_str().unwrap(), &program]);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(
        String::from_utf8_lossy(&r.stdout),
        "[1 s] info measure: reading 1: 27.12 °C, raw 876\n\
         [1 s] ground usb: ChipTemperature seq=1 reading=1 temp=27.12 °C raw=876\n"
    );
    // The latest times of each task, for the schedule report.
    assert_eq!(
        std::fs::read_to_string(dir.join("build/main.timing.txt")).unwrap(),
        "timing Thermometer heartbeat 20 9000\ntiming Thermometer measure 11 64000\n"
    );
    let r = aether(&["report", "schedule", &program]);
    std::fs::remove_dir_all(&dir).unwrap();
    let report = String::from_utf8_lossy(&r.stdout);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    assert!(
        report.contains("no @wcet; ~64 us measured on the board, the longest of 11 activations"),
        "{report}"
    );
}

/// Generic functions (SPEC F.1) build for the board, and run in a web page:
/// their instances are ordinary functions to the backend, async ones
/// included.
#[test]
fn generic_functions_build_for_the_board_and_the_browser() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let dir = std::env::temp_dir().join(format!("aether-generics-{}", std::process::id()));
    let build = |file: &str, var: &str, rt: &std::path::Path| {
        let r = Command::new(env!("CARGO_BIN_EXE_aether"))
            .args(["build", "--out-dir"])
            .arg(&dir)
            .arg(file)
            .env(var, rt)
            .current_dir(root)
            .output()
            .unwrap();
        assert!(
            r.status.success(),
            "{file}: {}",
            String::from_utf8_lossy(&r.stderr)
        );
    };
    let Some(rp2040) = aether_tests::build_rp2040_runtime() else {
        panic!("the RP2040 runtime didn't build: is the thumbv6m-none-eabi target installed?");
    };
    build("tests/ui/boards/generics.ae", "AETHER_RT_RP2040_LIB", &rp2040);
    assert!(dir.join("generics.uf2").is_file());

    let Some(wasm) = aether_tests::build_browser_runtime() else {
        panic!("the browser runtime didn't build: is the wasm32-unknown-unknown target installed?");
    };
    build("tests/ui/browser/generics.ae", "AETHER_RT_WASM_LIB", &wasm);
    let script = dir.join("run.mjs");
    std::fs::write(
        &script,
        "import { readFileSync } from \"node:fs\";\n\
         import { start } from \"./generics.js\";\n\
         const lines = [];\n\
         const p = await start({ wasm: readFileSync(new URL(\"./generics.wasm\", import.meta.url)), output: (l) => lines.push(l) });\n\
         setTimeout(() => { p.stop(); console.log(lines.join(\"\\n\")); }, 200);\n",
    )
    .unwrap();
    let node = Command::new("node").arg(&script).output();
    std::fs::remove_dir_all(&dir).unwrap();
    let Ok(node) = node else {
        panic!("`node` is needed to run WebAssembly in the tests");
    };
    let out = String::from_utf8_lossy(&node.stdout);
    assert!(node.status.success(), "{}", String::from_utf8_lossy(&node.stderr));
    assert!(out.contains("info main: answer 42 true"), "{out}");
    assert!(out.contains("info main: closure 44 44"), "{out}");
    assert!(out.contains("info main: odd 9"), "{out}");
    assert!(out.contains("info main: dyn 7"), "{out}");
    assert!(out.contains("info main: boxed 13"), "{out}");
}

/// Every program in `examples/shrike/` builds for the board.
#[test]
fn the_shrike_lite_examples_build() {
    let Some(rt) = aether_tests::build_rp2040_runtime() else {
        panic!("the RP2040 runtime didn't build: is the thumbv6m-none-eabi target installed?");
    };
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    for example in ["blink", "thermometer", "preemption", "obc"] {
        let dir = std::env::temp_dir().join(format!("aether-shrike-{example}-{}", std::process::id()));
        let r = Command::new(env!("CARGO_BIN_EXE_aether"))
            .args(["build", "--out-dir"])
            .arg(&dir)
            .arg(format!("examples/shrike/{example}/src/main.ae"))
            .env("AETHER_RT_RP2040_LIB", &rt)
            .current_dir(root)
            .output()
            .unwrap();
        let built = dir.join("main.uf2").is_file();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            r.status.success() && built,
            "{example}: {}",
            String::from_utf8_lossy(&r.stderr)
        );
    }
}

/// A program for a web page builds into a `.wasm` module and its loader,
/// and runs in Node: tasks on the event loop, log lines through the
/// loader's `output`.
#[test]
fn web_programs_build_for_wasm32_and_run_in_node() {
    let Some(rt) = aether_tests::build_browser_runtime() else {
        panic!("the browser runtime didn't build: is the wasm32-unknown-unknown target installed?");
    };
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let dir = std::env::temp_dir().join(format!("aether-web-{}", std::process::id()));
    let aether = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_aether"))
            .args(args)
            .env("AETHER_RT_WASM_LIB", &rt)
            .current_dir(root)
            .output()
            .unwrap()
    };
    let r = aether(&[
        "build",
        "--out-dir",
        dir.to_str().unwrap(),
        "examples/web/clock/src/main.ae",
    ]);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let wasm = std::fs::read(dir.join("main.wasm")).unwrap();
    assert_eq!(&wasm[..8], b"\0asm\x01\0\0\0", "a WebAssembly module, version 1");
    assert!(dir.join("main.js").is_file());

    // Five and a half seconds of the page: five counts and one report.
    let script = dir.join("run.mjs");
    std::fs::write(
        &script,
        "import { readFileSync } from \"node:fs\";\n\
         import { start } from \"./main.js\";\n\
         const lines = [];\n\
         const p = await start({ wasm: readFileSync(new URL(\"./main.wasm\", import.meta.url)), output: (l) => lines.push(l) });\n\
         setTimeout(() => { p.stop(); console.log(lines.join(\"\\n\")); }, 5500);\n",
    )
    .unwrap();
    let node = Command::new("node").arg(&script).output();
    let Ok(node) = node else {
        std::fs::remove_dir_all(&dir).unwrap();
        panic!("`node` is needed to run WebAssembly in the tests");
    };
    let out = String::from_utf8_lossy(&node.stdout).into_owned();
    // The times vary; the messages don't.
    let messages: Vec<&str> = out
        .lines()
        .filter_map(|l| l.split_once("] ").map(|(_, m)| m))
        .collect();
    assert!(node.status.success(), "{}", String::from_utf8_lossy(&node.stderr));
    assert_eq!(
        &messages[..5],
        [
            "info count: 1 s",
            "info count: 2 s",
            "info count: 3 s",
            "info count: 4 s",
            "info count: 5 s"
        ],
        "{out}"
    );
    assert!(messages[5].starts_with("info report: 5 ticks so far"), "{out}");

    // Not for the simulator, and not for a board.
    let sim = aether(&["sim", "examples/web/clock/src/main.ae"]);
    assert_eq!(sim.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&sim.stderr).contains("this one is for a web page"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn async_tasks_wait_on_the_page_without_blocking_it() {
    let Some(rt) = aether_tests::build_browser_runtime() else {
        panic!("the browser runtime didn't build: is the wasm32-unknown-unknown target installed?");
    };
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let dir = std::env::temp_dir().join(format!("aether-async-{}", std::process::id()));
    let r = Command::new(env!("CARGO_BIN_EXE_aether"))
        .args([
            "build",
            "--out-dir",
            dir.to_str().unwrap(),
            "examples/web/beacon/src/main.ae",
        ])
        .env("AETHER_RT_WASM_LIB", &rt)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));

    // Three pings a second apart, three blinks 700 ms apart, then the
    // awaited `settle`: about 2.5 s in all.
    let script = dir.join("run.mjs");
    std::fs::write(
        &script,
        "import { readFileSync } from \"node:fs\";\n\
         import { start } from \"./main.js\";\n\
         const lines = [];\n\
         const p = await start({ wasm: readFileSync(new URL(\"./main.wasm\", import.meta.url)), output: (l) => lines.push(l) });\n\
         setTimeout(() => { p.stop(); console.log(lines.join(\"\\n\")); }, 3200);\n",
    )
    .unwrap();
    let Ok(node) = Command::new("node").arg(&script).output() else {
        std::fs::remove_dir_all(&dir).unwrap();
        panic!("`node` is needed to run WebAssembly in the tests");
    };
    std::fs::remove_dir_all(&dir).unwrap();
    let out = String::from_utf8_lossy(&node.stdout).into_owned();
    assert!(node.status.success(), "{}", String::from_utf8_lossy(&node.stderr));
    let messages: Vec<&str> = out
        .lines()
        .filter_map(|l| l.split_once("] ").map(|(_, m)| m))
        .collect();
    // The two tasks interleave by time; each one's own lines are in order.
    let of = |task: &str| -> Vec<&str> {
        messages
            .iter()
            .filter_map(|m| m.strip_prefix(&format!("info {task}: ")))
            .collect()
    };
    assert_eq!(of("blinker"), ["blink 0", "blink 1", "blink 2"], "{out}");
    let listener = of("listener");
    assert_eq!(
        &listener[..3],
        ["ping 1, total 1", "ping 2, total 3", "ping 3, total 6"],
        "{out}"
    );
    assert_eq!(listener.len(), 4, "{out}");
    assert!(listener[3].starts_with("done; settled for 5"), "{out}");
}

/// Builds `file` (relative to the repository) for the browser into a fresh
/// directory, writes `script` there as `run.mjs`, runs it in Node, and
/// returns its output, then the `.d.ts` file. In `script`, `./main.` stands
/// for the built files, which are named after `file`.
fn run_in_node(tag: &str, file: &str, script: &str) -> String {
    let Some(rt) = aether_tests::build_browser_runtime() else {
        panic!("the browser runtime didn't build: is the wasm32-unknown-unknown target installed?");
    };
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let dir = std::env::temp_dir().join(format!("aether-{tag}-{}", std::process::id()));
    let r = Command::new(env!("CARGO_BIN_EXE_aether"))
        .args(["build", "--out-dir", dir.to_str().unwrap(), file])
        .env("AETHER_RT_WASM_LIB", &rt)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let stem = std::path::Path::new(file).file_stem().unwrap().to_str().unwrap();
    std::fs::copy(
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fakedom.mjs"),
        dir.join("fakedom.mjs"),
    )
    .unwrap();
    std::fs::copy(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/web/link/server.mjs"),
        dir.join("server.mjs"),
    )
    .unwrap();
    let script_path = dir.join("run.mjs");
    std::fs::write(&script_path, script.replace("./main.", &format!("./{stem}."))).unwrap();
    let Ok(node) = Command::new("node").arg(&script_path).output() else {
        std::fs::remove_dir_all(&dir).unwrap();
        panic!("`node` is needed to run WebAssembly in the tests");
    };
    let types = std::fs::read_to_string(dir.join(format!("{stem}.d.ts"))).unwrap_or_default();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(node.status.success(), "{}", String::from_utf8_lossy(&node.stderr));
    format!("{}\n--- d.ts\n{types}", String::from_utf8_lossy(&node.stdout))
}

#[test]
fn javascript_and_aether_call_each_other() {
    // The task calls `draw` and `warn` in `gauge.js`; the script calls the
    // exports, including one that raises.
    let out = run_in_node(
        "gauge",
        "examples/web/gauge/src/main.ae",
        "import { readFileSync } from \"node:fs\";\n\
         import * as m from \"./main.js\";\n\
         const p = await m.start({ wasm: readFileSync(new URL(\"./main.wasm\", import.meta.url)) });\n\
         console.log(`f ${m.fahrenheit(20)} mean ${m.mean([19, 21, 22, 20], 4)} ${m.mean(new Int32Array([7]), 1)}`);\n\
         try { m.mean([], 0); } catch (e) { console.log(`threw ${e.name} ${e.message}`); }\n\
         setTimeout(() => p.stop(), 2600);\n",
    );
    let lines: Vec<&str> = out.lines().collect();
    assert!(lines.contains(&"f 68 mean 20 7"), "{out}");
    assert!(lines.contains(&"threw AetherFault ArithmeticFault"), "{out}");
    let drawn: Vec<&str> = lines
        .iter()
        .copied()
        .filter(|l| l.starts_with("room: "))
        .collect();
    assert_eq!(
        &drawn[..5],
        [
            "room: 20.5 °C",
            "room: 21.0 °C",
            "room: 21.5 °C",
            "room: 22.0 °C",
            "room: 21.5 °C"
        ],
        "{out}"
    );
    assert!(lines.contains(&"warning: the room is warm"), "{out}");
    assert!(
        out.contains(
            "export function mean(readings: Int32Array | ArrayLike<number>, count: number): number;"
        ),
        "{out}"
    );
}

#[test]
fn a_web_module_without_systems_is_called_from_javascript() {
    // Strings both ways, `bigint`, `Bool`, a call back into an export from
    // JavaScript, log lines from `js`, and a fault by name.
    let out = run_in_node(
        "jsmodule",
        "tests/ui/js/called.ae",
        "import { readFileSync } from \"node:fs\";\n\
         import * as m from \"./main.js\";\n\
         const log = [];\n\
         await m.start({ wasm: readFileSync(new URL(\"./main.wasm\", import.meta.url)), output: (l) => log.push(l.replace(/^\\[[^\\]]*\\] /, \"\")),\n\
           js: { twice: (x) => m.add(x, x), seen: (s, n) => log.push(`seen ${s} ${n}`) } });\n\
         console.log(`${m.greet(\"Ada\", true)} ${m.greet(\"Ada\", false)} ${m.add(2n ** 62n, 2n ** 62n)} ${m.uses_js(4n)}`);\n\
         for (const f of [() => m.add(2n ** 64n - 1n, 1n), () => m.check(0)]) {\n\
           try { f(); } catch (e) { console.log(`threw ${e.message}`); }\n\
         }\n\
         console.log(log.join(\"\\n\"));\n",
    );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(
        &lines[..7],
        [
            "hello goodbye 9223372036854775808 16",
            "threw ArithmeticFault",
            "threw Check.Zero",
            "info js: greeting Ada",
            "seen Ada 3",
            "info js: greeting Ada",
            "seen Ada 3",
        ],
        "{out}"
    );
    assert!(
        out.contains("export function add(a: bigint, b: bigint): bigint;"),
        "{out}"
    );
}

#[test]
fn async_tasks_drive_the_page_through_web_dom() {
    // The panel example against `fakedom.mjs`: clicks that come together are
    // all counted, input converts, list items are made, marked and cleared.
    let out = run_in_node(
        "panel",
        "examples/web/panel/src/main.ae",
        "import { readFileSync } from \"node:fs\";\n\
         import { document, element } from \"./fakedom.mjs\";\n\
         globalThis.document = document;\n\
         const ping = element(\"button\", \"ping\"), pings = element(\"span\", \"pings\");\n\
         const celsius = element(\"input\", \"celsius\"), f = element(\"span\", \"fahrenheit\");\n\
         const record = element(\"button\", \"record\"), clear = element(\"button\", \"clear\"), history = element(\"ul\", \"history\");\n\
         const m = await import(\"./main.js\");\n\
         const p = await m.start({ wasm: readFileSync(new URL(\"./main.wasm\", import.meta.url)) });\n\
         const tick = () => new Promise((r) => setTimeout(r, 10));\n\
         await tick();\n\
         ping.dispatch(\"click\"); ping.dispatch(\"click\"); ping.dispatch(\"click\"); await tick();\n\
         celsius.value = \"30\"; celsius.dispatch(\"input\"); record.dispatch(\"click\"); await tick();\n\
         celsius.value = \"21.5\"; celsius.dispatch(\"input\"); record.dispatch(\"click\"); await tick();\n\
         console.log(`${pings.textContent} ${f.textContent} ${history.html()}`);\n\
         clear.dispatch(\"click\"); celsius.value = \"x\"; celsius.dispatch(\"input\"); await tick();\n\
         console.log(`${f.textContent} ${history.html()}`);\n\
         p.stop();\n",
    );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(
        &lines[..2],
        [
            "3 70.7 <ul id=\"history\"><li class=\"warm\">30.0</li><li>21.5</li></ul>",
            "? <ul id=\"history\"></ul>",
        ],
        "{out}"
    );
}

#[test]
fn a_task_that_faults_at_once_leaves_the_page_running() {
    // No elements: the counter raises at once and restarts, one step at a
    // time, and timers on the page still run.
    let out = run_in_node(
        "restart",
        "tests/ui/js/dom.ae",
        "import { readFileSync } from \"node:fs\";\n\
         import { document } from \"./fakedom.mjs\";\n\
         globalThis.document = document;\n\
         const m = await import(\"./main.js\");\n\
         let faults = 0;\n\
         const p = await m.start({ wasm: readFileSync(new URL(\"./main.wasm\", import.meta.url)), output: (l) => { if (l.includes(\"UiFault.MissingElement, restarting\")) faults++; } });\n\
         setTimeout(() => { p.stop(); console.log(faults > 1 ? \"page ran\" : `faults: ${faults}`); }, 50);\n",
    );
    assert!(out.starts_with("page ran\n"), "{out}");
}

#[test]
fn a_websocket_client_sends_and_receives() {
    // `tests/ui/js/ws.ae` against `examples/web/link/server.mjs` on a fixed
    // port (the program's URL is a literal): text and binary both ways, a
    // message too big for the buffer, and the close.
    let out = run_in_node(
        "ws",
        "tests/ui/js/ws.ae",
        "import { readFileSync } from \"node:fs\";\n\
         import { serve } from \"./server.mjs\";\n\
         const got = [];\n\
         const server = await serve((peer) => {\n\
           peer.onmessage = (d) => {\n\
             got.push(typeof d === \"string\" ? `text ${d}` : `binary ${[...d]}`);\n\
             if (got.length === 2) {\n\
               peer.send(\"hi there\");\n\
               peer.send(new Uint8Array([9, 8, 7, 6]));\n\
               peer.send(new Uint8Array(40));\n\
               setTimeout(() => peer.close(), 20);\n\
             }\n\
           };\n\
         }, 47913);\n\
         const m = await import(\"./main.js\");\n\
         const lines = [];\n\
         const p = await m.start({ wasm: readFileSync(new URL(\"./main.wasm\", import.meta.url)), output: (l) => lines.push(l.replace(/^\\[[^\\]]*\\] /, \"\")) });\n\
         setTimeout(() => { p.stop(); server.close(); console.log(got.join(\"\\n\")); console.log(lines.join(\"\\n\")); process.exit(0); }, 400);\n",
    );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(
        &lines[..7],
        [
            "text hello",
            "binary 1,2,3",
            "info client: connected",
            "info client: text 8",
            "info client: binary 4, first 9",
            "info client: too big: 40",
            "info client: closed",
        ],
        "{out}"
    );
}

/// The link and dashboard examples both use port 8090.
static PORT_8090: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The simulator's raw link in the ground-station tests.
static PORT_8091: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn the_link_example_reconnects() {
    let _port = PORT_8090.lock().unwrap_or_else(|e| e.into_inner());
    // The server sends two readings and closes; the page says so, connects
    // again a second later, and counts the third.
    let out = run_in_node(
        "link",
        "examples/web/link/src/main.ae",
        "import { readFileSync } from \"node:fs\";\n\
         import { serve } from \"./server.mjs\";\n\
         import { document, element } from \"./fakedom.mjs\";\n\
         globalThis.document = document;\n\
         const status = element(\"span\", \"status\"), reading = element(\"span\", \"reading\"), count = element(\"span\", \"count\");\n\
         const seen = [];\n\
         const watch = setInterval(() => { if (seen.at(-1) !== status.textContent) seen.push(status.textContent); }, 2);\n\
         let connections = 0;\n\
         const server = await serve((peer) => {\n\
           connections++;\n\
           if (connections === 1) {\n\
             peer.send(new Uint8Array([0, 215]));\n\
             peer.send(new Uint8Array([0, 217]));\n\
             setTimeout(() => peer.close(), 50);\n\
           } else {\n\
             peer.send(new Uint8Array([1, 4]));\n\
           }\n\
         }, 8090);\n\
         const m = await import(\"./main.js\");\n\
         const p = await m.start({ wasm: readFileSync(new URL(\"./main.wasm\", import.meta.url)) });\n\
         setTimeout(() => {\n\
           p.stop(); server.close(); clearInterval(watch);\n\
           console.log(`${seen.join(\" > \")} | ${reading.textContent} | ${count.textContent}`);\n\
           process.exit(0);\n\
         }, 1600);\n",
    );
    assert!(
        out.starts_with(" > connecting > connected > disconnected > connecting > connected | 26.0 | 3\n"),
        "{out}"
    );
}

#[test]
fn the_dashboard_decodes_the_simulators_packets() {
    // The demo runs on the simulator with the bridge on port 8090; the
    // dashboard connects (trying each second until the simulator is up),
    // decodes each housekeeping packet with `Housekeeping.decode`, and
    // shows what the simulator's ground side printed for one of them: in
    // Node, then in a browser if there is one.
    let _port = PORT_8090.lock().unwrap_or_else(|e| e.into_inner());
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let mut sim = Command::new(env!("CARGO_BIN_EXE_aether"));
    sim.args([
        "sim",
        "--for",
        "18s",
        "--bridge",
        "8090",
        "examples/obc/src/main.ae",
    ])
    .current_dir(root)
    .stdout(std::process::Stdio::piped())
    .stderr(std::process::Stdio::piped());
    if let Some(rt) = aether_tests::build_runtime() {
        sim.env("AETHER_RT_LIB", rt);
    }
    let sim = sim.spawn().unwrap();
    let out = run_in_node(
        "dashboard",
        "examples/web/dashboard/src/main.ae",
        "import { readFileSync } from \"node:fs\";\n\
         import { document, element } from \"./fakedom.mjs\";\n\
         globalThis.document = document;\n\
         const e = {};\n\
         for (const id of [\"status\", \"mode\", \"temp\", \"battery\", \"samples\", \"faults\", \"packets\", \"rejected\", \"command\", \"send\", \"sent\", \"log\"]) e[id] = element(\"span\", id);\n\
         const m = await import(\"./main.js\");\n\
         const p = await m.start({ wasm: readFileSync(new URL(\"./main.wasm\", import.meta.url)) });\n\
         const done = () => {\n\
           p.stop();\n\
           console.log([\"status\", \"mode\", \"temp\", \"battery\", \"samples\", \"faults\", \"packets\", \"rejected\"].map((id) => e[id].textContent).join(\"|\"));\n\
           process.exit(0);\n\
         };\n\
         const t = setInterval(() => { if (Number(e.packets.textContent) >= 2) { clearInterval(t); done(); } }, 20);\n\
         setTimeout(done, 9000);\n",
    );
    // In the browser, it also sends `SetMode` with the Send button: the
    // satellite's next packet says Safe, and its log line confirming the
    // command arrives over the bridge as text and shows in the page's log.
    let browser = run_in_browser(
        "dashboard-browser",
        "dashboard",
        500,
        "(async () => {\n\
           const wait = (t) => new Promise((r) => setTimeout(r, t));\n\
           for (let i = 0; i < 90 && Number(document.querySelector(\"#packets\").textContent) < 2; i++) await wait(100);\n\
           const t = (id) => document.getElementById(id).textContent;\n\
           const shown = [\"status\", \"mode\", \"temp\", \"battery\", \"samples\", \"faults\", \"packets\", \"rejected\"].map(t).join(\"|\");\n\
           document.getElementById(\"send\").click();\n\
           for (let i = 0; i < 30 && t(\"mode\") !== \"Safe\"; i++) await wait(100);\n\
           const log = [...document.querySelectorAll(\"#log li\")].map((l) => l.textContent);\n\
           return shown + \" / \" + t(\"sent\") + \" / \" + t(\"mode\") + \" / \" + log.join(\"; \");\n\
         })()",
    );
    let sim = sim.wait_with_output().unwrap();
    let ground = String::from_utf8_lossy(&sim.stdout).into_owned();
    // `#rejected` starts empty in the fake DOM, and "0" in the page.
    dashboard_shows(out.lines().next().unwrap_or(""), "", &ground);
    if let Some(b) = browser {
        let shown = result_line(&b).trim_matches('"').to_string();
        let [shown, sent, mode, log] = shown.split(" / ").collect::<Vec<_>>()[..] else {
            panic!("{b}\n{ground}");
        };
        dashboard_shows(shown, "0", &ground);
        assert_eq!((sent, mode), ("sent: Safe", "Safe"), "{b}\n{ground}");
        assert!(
            log.ends_with("] info uplink: command: mode Safe"),
            "{b}\n{ground}"
        );
        assert!(
            ground.contains("ground uart2: sent SetMode seq=0 op_mode=Safe")
                && ground.contains("info uplink: command: mode Safe"),
            "{ground}"
        );
    }
}

/// Checks the dashboard's fields, `|`-separated, against the ground side's
/// lines.
fn dashboard_shows(shown: &str, none_rejected: &str, ground: &str) {
    let fields: Vec<&str> = shown.split('|').collect();
    let [status, mode, temp, battery, samples, faults, packets, rejected] = fields[..] else {
        panic!("{shown}\n{ground}");
    };
    assert_eq!(
        (status, mode, faults, rejected),
        ("connected", "Nominal", "0", none_rejected),
        "{shown}\n{ground}"
    );
    assert!(packets.parse::<u32>().unwrap() >= 2, "{shown}\n{ground}");
    let line = format!("op_mode=Nominal temp={temp} °C battery={battery} V samples={samples} faults=0");
    assert!(
        ground
            .lines()
            .any(|l| l.contains("ground uart1: Housekeeping") && l.ends_with(&line)),
        "the page shows `{line}`, which the ground side didn't print:\n{ground}"
    );
}

/// A headless Chromium for the browser tests: `AETHER_HEADLESS`, else
/// Playwright's headless shell, else `chromium` or `google-chrome` on the
/// path. `None` (with a warning) if there isn't one.
fn headless_browser() -> Option<std::path::PathBuf> {
    if let Some(p) = std::env::var_os("AETHER_HEADLESS") {
        return Some(p.into());
    }
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    if let Some(cache) = home.map(|h| h.join(".cache/ms-playwright"))
        && let Ok(entries) = std::fs::read_dir(&cache)
    {
        let mut shells: Vec<std::path::PathBuf> = entries
            .flatten()
            .map(|e| {
                e.path()
                    .join("chrome-headless-shell-linux64/chrome-headless-shell")
            })
            .filter(|p| p.is_file())
            .collect();
        shells.sort();
        if let Some(p) = shells.pop() {
            return Some(p);
        }
    }
    for name in ["chromium", "chromium-browser", "google-chrome"] {
        if Command::new(name)
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
        {
            return Some(name.into());
        }
    }
    eprintln!("warning: no headless Chromium (set AETHER_HEADLESS); skipping the browser part");
    None
}

/// Builds `examples/web/<example>` and opens its page in a headless
/// browser: the page in `web/` with the build in `target/wasm32/debug/`, as
/// in the example. After `ms`, evaluates `expression` in the page. `None`
/// if there's no browser.
fn run_in_browser(tag: &str, example: &str, ms: u32, expression: &str) -> Option<String> {
    let browser = headless_browser()?;
    let Some(rt) = aether_tests::build_browser_runtime() else {
        panic!("the browser runtime didn't build: is the wasm32-unknown-unknown target installed?");
    };
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/web");
    let project = std::path::Path::new(root).join(example);
    let dir = std::env::temp_dir().join(format!("aether-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let out = dir.join("target/wasm32/debug");
    let r = Command::new(env!("CARGO_BIN_EXE_aether"))
        .args(["build", "--out-dir", out.to_str().unwrap()])
        .env("AETHER_RT_WASM_LIB", &rt)
        .current_dir(&project)
        .output()
        .unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    std::fs::create_dir_all(dir.join("web")).unwrap();
    std::fs::copy(project.join("web/index.html"), dir.join("web/index.html")).unwrap();
    let node = Command::new("node")
        .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/browser.mjs"))
        .arg(&browser)
        .arg(&dir)
        .args(["/web/", &ms.to_string(), expression])
        .output()
        .expect("`node` is needed to drive the browser");
    std::fs::remove_dir_all(&dir).unwrap();
    let out = String::from_utf8_lossy(&node.stdout).into_owned();
    assert!(
        node.status.success(),
        "{out}{}",
        String::from_utf8_lossy(&node.stderr)
    );
    Some(out)
}

/// The value `browser.mjs` printed.
fn result_line(out: &str) -> &str {
    out.lines()
        .find_map(|l| l.strip_prefix("result: "))
        .unwrap_or_else(|| panic!("no result from the page:\n{out}"))
}

#[test]
fn the_web_examples_run_in_a_browser() {
    // The clock's log lines, a second apart.
    let Some(out) = run_in_browser(
        "clock-browser",
        "clock",
        2600,
        "document.getElementById(\"log\").textContent",
    ) else {
        return;
    };
    let log = result_line(&out).to_string();
    for n in 1..=3 {
        assert!(log.contains(&format!("] info count: {n} s\\n")), "{out}");
    }
    assert!(!out.contains("exception:"), "{out}");

    // The panel: clicks, typing and the list, through real DOM events.
    let out = run_in_browser(
        "panel-browser",
        "panel",
        800,
        "(async () => {\n\
           const q = (s) => document.querySelector(s), wait = (t) => new Promise((r) => setTimeout(r, t));\n\
           for (let i = 0; i < 3; i++) q(\"#ping\").click();\n\
           const c = q(\"#celsius\");\n\
           const type = async (v) => { c.value = v; c.dispatchEvent(new Event(\"input\", { bubbles: true })); await wait(60); };\n\
           await type(\"30\"); q(\"#record\").click(); await wait(60);\n\
           await type(\"10\"); q(\"#record\").click(); await wait(60);\n\
           const items = [...document.querySelectorAll(\"#history li\")].map((l) => l.textContent + \"/\" + l.className);\n\
           q(\"#clear\").click(); await wait(60);\n\
           return [q(\"#pings\").textContent, q(\"#fahrenheit\").textContent, items.join(\",\"), q(\"#history\").children.length].join(\" \");\n\
         })()",
    )
    .unwrap();
    assert_eq!(result_line(&out), "\"3 50.0 30.0/warm,10.0/ 0\"", "{out}");

    // The gauge: a JavaScript module the program calls, the exports the
    // page calls, and a fault thrown to JavaScript.
    let out = run_in_browser(
        "gauge-browser",
        "gauge",
        2200,
        "(async () => {\n\
           const m = await import(\"../target/wasm32/debug/gauge.js\");\n\
           document.querySelector(\"#convert\").click();\n\
           await new Promise((r) => setTimeout(r, 100));\n\
           let fault = \"none\";\n\
           try { m.mean([], 0); } catch (e) { fault = e.name + \" \" + e.message; }\n\
           return [document.querySelector(\"#reading\").textContent, document.querySelector(\"#result\").textContent, m.fahrenheit(100), fault].join(\" | \");\n\
         })()",
    )
    .unwrap();
    let shown = result_line(&out).to_string();
    assert!(shown.starts_with("\"room: "), "{out}");
    assert!(
        shown.ends_with(" | 20 °C is 68 °F | 212 | AetherFault ArithmeticFault\""),
        "{out}"
    );

    // Corridors: the first frame draws walls; holding W walks forward, so
    // the view changes, and holding the right arrow turns.
    let out = run_in_browser(
        "corridors-browser",
        "corridors",
        600,
        "(async () => {\n\
           const wait = (t) => new Promise((r) => setTimeout(r, t));\n\
           const view = () => document.getElementById(\"screen\").toDataURL();\n\
           const hold = async (code, t) => { dispatchEvent(new KeyboardEvent(\"keydown\", { code })); await wait(t); dispatchEvent(new KeyboardEvent(\"keyup\", { code })); await wait(80); };\n\
           const a = view();\n\
           await hold(\"KeyW\", 600);\n\
           const b = view();\n\
           await hold(\"ArrowRight\", 600);\n\
           const c = view();\n\
           const px = document.getElementById(\"screen\").getContext(\"2d\").getImageData(0, 0, 640, 400).data;\n\
           let walls = 0;\n\
           for (let i = 0; i < px.length; i += 4) if (px[i] > 60) walls++;\n\
           return [document.getElementById(\"status\").textContent, a !== b, b !== c, walls > 10000].join(\" \");\n\
         })()",
    )
    .unwrap();
    assert_eq!(
        result_line(&out),
        "\"Find the green beacon. Arrow keys or WASD to move. true true true\"",
        "{out}"
    );
}

/// A web page project in a temporary directory: the clock example, with
/// `budget` as its `[budget] download`.
fn page_project(tag: &str, budget: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("aether-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("aether.toml"),
        format!("[package]\nname = \"clock\"\n\n[target]\nprofile = \"wasm-browser\"\narch = \"wasm32\"\n\n[budget]\ndownload = \"{budget}\"\n"),
    )
    .unwrap();
    std::fs::copy(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/web/clock/src/main.ae"
        ),
        dir.join("src/main.ae"),
    )
    .unwrap();
    dir
}

fn aether_in(dir: &std::path::Path, args: &[&str]) -> std::process::Output {
    let Some(rt) = aether_tests::build_browser_runtime() else {
        panic!("the browser runtime didn't build: is the wasm32-unknown-unknown target installed?");
    };
    Command::new(env!("CARGO_BIN_EXE_aether"))
        .args(args)
        .env("AETHER_RT_WASM_LIB", rt)
        .current_dir(dir)
        .output()
        .unwrap()
}

#[test]
fn report_size_shows_where_a_pages_bytes_go() {
    let dir = page_project("size", "4 MiB");
    let r = aether_in(&dir, &["report", "size"]);
    let out = String::from_utf8_lossy(&r.stdout).into_owned();
    assert!(r.status.success(), "{out}{}", String::from_utf8_lossy(&r.stderr));
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(
        lines[0], "Size report · system Clock · profile wasm-browser · release",
        "{out}"
    );
    assert!(lines[2].starts_with("  download "), "{out}");
    assert!(lines[3].starts_with("  clock.wasm "), "{out}");
    assert!(lines[4].starts_with("  clock.js "), "{out}");
    assert!(
        lines[5].starts_with("  total ") && lines[5].ends_with(" of 4.0 MiB"),
        "{out}"
    );
    for owner in ["  main ", "  runtime ", "  data ", "  everything else "] {
        assert!(
            lines.iter().any(|l| l.starts_with(owner)),
            "no `{owner}` in\n{out}"
        );
    }
    // The build's own files are left alone, and a board program is refused.
    assert!(!dir.join("target").exists());
    std::fs::remove_dir_all(&dir).unwrap();
    let r = aether(&["report", "size", "examples/obc/src/main.ae"]);
    assert_eq!(r.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&r.stderr).contains("`report size` measures web pages"));
}

#[test]
fn a_release_build_over_its_download_budget_fails() {
    let dir = page_project("budget", "1 KiB");
    // A debug build isn't measured.
    let r = aether_in(&dir, &["build"]);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let r = aether_in(&dir, &["build", "--release"]);
    let err = String::from_utf8_lossy(&r.stderr).into_owned();
    assert_eq!(r.status.code(), Some(1), "{err}");
    assert!(err.starts_with("error[E0507]: download size "), "{err}");
    assert!(err.contains(" exceeds the budget of 1.0 KiB"), "{err}");
    assert!(
        err.contains("largest parts of the module, before gzip: runtime "),
        "{err}"
    );
    assert!(!dir.join("target/wasm32/release/clock.wasm").exists());
    // `report size` prints the report, then the same error.
    let r = aether_in(&dir, &["report", "size"]);
    assert_eq!(r.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&r.stdout).contains(" of 1.0 KiB"));
    assert!(String::from_utf8_lossy(&r.stderr).starts_with("error[E0507]"));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The native example (`examples/native/tally`) counts with a `HashMap`
/// and reports through a `Text`, from its heap.
#[test]
fn the_native_example_runs() {
    let out = aether(&["sim", "examples/native/tally/src/main.ae", "--for", "205ms"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{stdout}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        stdout.contains("info count: after 10: Boot=1 Sample=8 Error=1"),
        "{stdout}"
    );
    assert!(
        stdout.contains("info count: after 20: Boot=1 Sample=17 Error=2"),
        "{stdout}"
    );
    assert!(stdout.contains("0 deadline misses · 0 faults"), "{stdout}");
}

/// Heaps in a web page (`tests/heap.ae`): a list, texts and a map grow on
/// the runtime's own allocator, and give the same results as in the
/// simulator; a full `exhausted = error` heap gives the value back.
#[test]
fn heaps_work_in_a_web_page() {
    let out = run_in_node(
        "heap",
        "compiler/aether/tests/heap.ae",
        "import { readFileSync } from \"node:fs\";\n\
         import { start } from \"./main.js\";\n\
         const lines = [];\n\
         const p = await start({ wasm: readFileSync(new URL(\"./main.wasm\", import.meta.url)), output: (l) => lines.push(l) });\n\
         setTimeout(() => { p.stop(); console.log(lines.join(\"\\n\")); }, 1500);\n",
    );
    let messages: Vec<&str> = out
        .lines()
        .filter_map(|l| l.split_once("] ").map(|(_, m)| m))
        .collect();
    // Twice: the second run reuses the blocks the first gave back.
    assert_eq!(
        &messages[..4],
        [
            "info t: last 998001, 20 words, word 7 -> Some(7)",
            "info t: full at 8, kept 8",
            "info t: last 998001, 20 words, word 7 -> Some(7)",
            "info t: full at 8, kept 8",
        ],
        "{out}"
    );
}

/// Native programs build into Linux executables and run on the real clock
/// (SPEC E.10): the times vary, the messages don't. An activation still
/// running at its deadline raises `TimingFault`, and the task of higher
/// priority runs first.
#[test]
fn native_programs_run_on_linux() {
    let Some(rt) = aether_tests::build_os_runtime() else {
        panic!("the runtime for native programs didn't build");
    };
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let dir = std::env::temp_dir().join(format!("aether-os-{}", std::process::id()));
    let build = |file: &str| {
        let r = Command::new(env!("CARGO_BIN_EXE_aether"))
            .args(["build", "--out-dir", dir.to_str().unwrap(), file])
            .env("AETHER_RT_OS_LIB", &rt)
            .current_dir(root)
            .output()
            .unwrap();
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    };
    let messages = |out: &std::process::Output| -> Vec<String> {
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(|l| l.split_once("] ").map(|(_, m)| m.to_string()))
            .collect()
    };

    build("examples/native/tally/src/main.ae");
    let out = Command::new(dir.join("main"))
        .args(["--for", "250ms"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        messages(&out),
        [
            "info count: after 10: Boot=1 Sample=8 Error=1",
            "info count: after 20: Boot=1 Sample=17 Error=2",
        ]
    );

    build("compiler/aether/tests/late.ae");
    let out = Command::new(dir.join("late"))
        .args(["--for", "70ms"])
        .output()
        .unwrap();
    let got = messages(&out);
    assert_eq!(out.status.code(), Some(0), "{got:?}");
    assert_eq!(got[0], "info quick: tick", "{got:?}");
    assert!(
        got.contains(&"fault slow: TimingFault, ignored".to_string()),
        "{got:?}"
    );
    assert!(!got.iter().any(|m| m.contains("never")), "{got:?}");

    let bad = Command::new(dir.join("late"))
        .args(["--for", "soon"])
        .output()
        .unwrap();
    assert_eq!(bad.status.code(), Some(2));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Async tasks in a native program (SPEC E.11) print the same lines on
/// Linux as on the simulator, whose output `tests/ui/native/async.stdout`
/// records; only the times differ.
#[test]
fn native_async_tasks_run_on_linux_as_on_the_simulator() {
    let Some(rt) = aether_tests::build_os_runtime() else {
        panic!("the runtime for native programs didn't build");
    };
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let dir = std::env::temp_dir().join(format!("aether-os-async-{}", std::process::id()));
    let r = Command::new(env!("CARGO_BIN_EXE_aether"))
        .args([
            "build",
            "--out-dir",
            dir.to_str().unwrap(),
            "tests/ui/native/async.ae",
        ])
        .env("AETHER_RT_OS_LIB", &rt)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let out = Command::new(dir.join("async"))
        .args(["--for", "120ms"])
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(out.status.code(), Some(0));
    let messages = |text: &str| -> Vec<String> {
        text.lines()
            .filter_map(|l| l.split_once("] ").map(|(_, m)| m.to_string()))
            .filter(|m| !m.starts_with("finished"))
            .collect()
    };
    let recorded = std::fs::read_to_string(format!("{root}/tests/ui/native/async.stdout")).unwrap();
    assert_eq!(
        messages(&String::from_utf8_lossy(&out.stdout)),
        messages(&recorded)
    );
}

/// The batcher example (`examples/native/batcher`) gives the same batches
/// on the simulator and on Linux, and Ctrl-C (SIGINT) ends the Linux
/// program between steps, with `stopped by SIGINT` and exit code 130.
#[test]
fn the_batcher_runs_and_stops_on_sigint() {
    let file = "examples/native/batcher/src/main.ae";
    let batches = [
        "info summarise: batch 1: low 101, high 105, mean 103",
        "info summarise: batch 2: low 103, high 108, mean 105",
    ];
    let sim = aether(&["sim", file, "--for", "205ms"]);
    let sim_out = String::from_utf8_lossy(&sim.stdout);
    assert!(sim.status.success(), "{sim_out}");
    for b in batches {
        assert!(sim_out.contains(b), "{sim_out}");
    }

    let Some(rt) = aether_tests::build_os_runtime() else {
        panic!("the runtime for native programs didn't build");
    };
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let dir = std::env::temp_dir().join(format!("aether-batcher-{}", std::process::id()));
    let r = Command::new(env!("CARGO_BIN_EXE_aether"))
        .args(["build", "--out-dir", dir.to_str().unwrap(), file])
        .env("AETHER_RT_OS_LIB", &rt)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    // `sample` has a real 10 ms deadline and no `on fault`. On a loaded
    // machine Linux can wake it too late, and the program rightly stops with
    // a `TimingFault`. That isn't what this tests, so only then, run it
    // again.
    let (mut text, mut status) = interrupt_after_two_batches(&dir.join("main"));
    for _ in 0..4 {
        if !text.contains("fault sample: TimingFault, no handler; stopping") {
            break;
        }
        (text, status) = interrupt_after_two_batches(&dir.join("main"));
    }
    std::fs::remove_dir_all(&dir).unwrap();
    let messages: Vec<&str> = text
        .lines()
        .filter_map(|l| l.split_once("] ").map(|(_, m)| m))
        .collect();
    assert_eq!(status.code(), Some(130), "{text}");
    assert_eq!(&messages[..2], batches, "{text}");
    assert_eq!(messages.last(), Some(&"stopped by SIGINT"), "{text}");
}

/// Runs the batcher, sends it SIGINT once it has printed two batches, and
/// gives what it printed and how it ended.
fn interrupt_after_two_batches(program: &std::path::Path) -> (String, std::process::ExitStatus) {
    let mut child = Command::new(program)
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    // Interrupt it once both batches are out, not after a fixed time: a
    // loaded machine (the whole test suite at once) can be slower.
    use std::io::BufRead;
    let mut reader = std::io::BufReader::new(child.stdout.take().unwrap());
    let mut text = String::new();
    while text.lines().filter(|l| l.contains("batch ")).count() < 2 {
        if reader.read_line(&mut text).unwrap() == 0 {
            break;
        }
    }
    let kill = Command::new("kill")
        .args(["-INT", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(kill.success());
    std::io::Read::read_to_string(&mut reader, &mut text).unwrap();
    (text, child.wait().unwrap())
}

/// `net.tcp` on Linux (SPEC E.12): `tests/ui/native/tcp.ae` listens on a
/// port the system chooses and says which; this connects, sends more than
/// one read's worth, gets it all back, and closes. SIGINT then ends it.
#[test]
fn native_tcp_echoes_on_linux() {
    use std::io::{BufRead, BufReader, Read, Write};
    let Some(rt) = aether_tests::build_os_runtime() else {
        panic!("the runtime for native programs didn't build");
    };
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let dir = std::env::temp_dir().join(format!("aether-tcp-{}", std::process::id()));
    let r = Command::new(env!("CARGO_BIN_EXE_aether"))
        .args([
            "build",
            "--out-dir",
            dir.to_str().unwrap(),
            "tests/ui/native/tcp.ae",
        ])
        .env("AETHER_RT_OS_LIB", &rt)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let mut child = Command::new(dir.join("tcp"))
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let first = lines.next().unwrap().unwrap();
    let port: u16 = first
        .rsplit(' ')
        .next()
        .and_then(|p| p.parse().ok())
        .unwrap_or_else(|| panic!("no port in {first:?}"));

    let mut conn = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    conn.set_read_timeout(Some(std::time::Duration::from_secs(5)))
        .unwrap();
    let sent: Vec<u8> = (0..5000u32).map(|i| (i % 251) as u8).collect();
    conn.write_all(&sent).unwrap();
    let mut got = vec![0u8; sent.len()];
    conn.read_exact(&mut got).unwrap();
    assert_eq!(got, sent);
    drop(conn);

    // The server logs the connection and its end; then SIGINT.
    let mut rest = Vec::new();
    for line in lines.by_ref() {
        let line = line.unwrap();
        let closed = line.ends_with("closed");
        rest.push(line);
        if closed {
            break;
        }
    }
    let kill = Command::new("kill")
        .args(["-INT", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(kill.success());
    rest.extend(lines.map(|l| l.unwrap()));
    let status = child.wait().unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    let messages: Vec<&str> = rest
        .iter()
        .filter_map(|l| l.split_once("] ").map(|(_, m)| m))
        .collect();
    assert_eq!(
        messages,
        [
            "info serve: a connection",
            "info serve: closed",
            "stopped by SIGINT"
        ],
        "{first}\n{rest:?}"
    );
    assert_eq!(status.code(), Some(130));
}

/// Reply slots between cores on Linux (SPEC E.22):
/// `tests/ui/native/replies.ae` is a store sharded across three cores, each
/// a process: every core's client gets the answers for keys every core
/// owns.
#[test]
fn native_replies_join_cores() {
    let Some(rt) = aether_tests::build_os_runtime() else {
        panic!("the runtime for native programs didn't build");
    };
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let dir = std::env::temp_dir().join(format!("aether-replies-{}", std::process::id()));
    let r = Command::new(env!("CARGO_BIN_EXE_aether"))
        .args([
            "build",
            "--out-dir",
            dir.to_str().unwrap(),
            "tests/ui/native/replies.ae",
        ])
        .env("AETHER_RT_OS_LIB", &rt)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let out = Command::new("timeout")
        .args(["10", dir.join("replies").to_str().unwrap()])
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    let mut messages: Vec<&str> = text
        .lines()
        .filter_map(|l| l.split_once("] ").map(|(_, m)| m))
        .collect();
    messages.sort_unstable();
    assert_eq!(
        messages,
        [
            "info client: core 0: total 8555",
            "info client: core 1: total 8555",
            "info client: core 2: total 8555",
        ],
        "{text}"
    );
    assert_eq!(out.status.code(), Some(0), "{text}");
}

/// Channels between cores on Linux (SPEC E.21):
/// `tests/ui/native/core-channels.ae` passes a message round a ring of
/// three cores, each a process: each core gets the one its neighbour sent.
#[test]
fn native_channels_join_cores() {
    let Some(rt) = aether_tests::build_os_runtime() else {
        panic!("the runtime for native programs didn't build");
    };
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let dir = std::env::temp_dir().join(format!("aether-core-channels-{}", std::process::id()));
    let r = Command::new(env!("CARGO_BIN_EXE_aether"))
        .args([
            "build",
            "--out-dir",
            dir.to_str().unwrap(),
            "tests/ui/native/core-channels.ae",
        ])
        .env("AETHER_RT_OS_LIB", &rt)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let out = Command::new("timeout")
        .args(["10", dir.join("core-channels").to_str().unwrap()])
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    let mut messages: Vec<&str> = text
        .lines()
        .filter_map(|l| l.split_once("] ").map(|(_, m)| m))
        .collect();
    messages.sort_unstable();
    assert_eq!(
        messages,
        [
            "info pass: core 0 got 20 from core 2",
            "info pass: core 1 got 0 from core 0",
            "info pass: core 2 got 10 from core 1",
        ],
        "{text}"
    );
    assert_eq!(out.status.code(), Some(0), "{text}");
}

/// A `ThreadPerCore` executor on Linux (SPEC E.20):
/// `tests/ui/native/cores.ae` serves on three cores, each a process with
/// its own socket on the port. Every connection is echoed whichever core
/// takes it, the task only on the first core runs once, and SIGINT stops
/// them all, with one line, leaving no process behind.
#[test]
fn native_executors_run_a_task_per_core() {
    use std::io::{BufRead, BufReader, Read, Write};
    let Some(rt) = aether_tests::build_os_runtime() else {
        panic!("the runtime for native programs didn't build");
    };
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let dir = std::env::temp_dir().join(format!("aether-cores-{}", std::process::id()));
    let r = Command::new(env!("CARGO_BIN_EXE_aether"))
        .args([
            "build",
            "--out-dir",
            dir.to_str().unwrap(),
            "tests/ui/native/cores.ae",
        ])
        .env("AETHER_RT_OS_LIB", &rt)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let mut child = Command::new(dir.join("cores"))
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut logged = Vec::new();
    while logged
        .iter()
        .filter(|l: &&String| l.ends_with("listening"))
        .count()
        < 3
    {
        logged.push(lines.next().unwrap().unwrap());
    }
    // The other two cores are the program's children.
    let children = |pid: u32| -> usize {
        std::fs::read_to_string(format!("/proc/{pid}/task/{pid}/children"))
            .map(|s| s.split_whitespace().count())
            .unwrap_or(0)
    };
    assert_eq!(children(child.id()), 2);
    for i in 0..30u32 {
        let mut c = std::net::TcpStream::connect(("127.0.0.1", 7319)).unwrap();
        c.set_read_timeout(Some(std::time::Duration::from_secs(5)))
            .unwrap();
        let text = format!("message {i}");
        c.write_all(text.as_bytes()).unwrap();
        let mut got = vec![0u8; text.len()];
        c.read_exact(&mut got).unwrap();
        assert_eq!(got, text.as_bytes());
    }
    let kill = Command::new("kill")
        .args(["-INT", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(kill.success());
    logged.extend(lines.map(|l| l.unwrap()));
    let status = child.wait().unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    let mut messages: Vec<&str> = logged
        .iter()
        .filter_map(|l| l.split_once("] ").map(|(_, m)| m))
        .collect();
    messages.sort_unstable();
    assert_eq!(
        messages,
        [
            "info hello: on the first core",
            "info serve: listening",
            "info serve: listening",
            "info serve: listening",
            "stopped by SIGINT"
        ],
        "{logged:?}"
    );
    assert_eq!(status.code(), Some(130));
}

/// `TaskGroup.spawn` on Linux (SPEC E.19): `tests/ui/native/spawn.ae`
/// spawns into a group of two, so the third is refused; the spawned tasks
/// run alongside their owner and end, and one that raises ends with its
/// fault reported under its owner.
#[test]
fn native_task_groups_spawn_and_end() {
    let Some(rt) = aether_tests::build_os_runtime() else {
        panic!("the runtime for native programs didn't build");
    };
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let dir = std::env::temp_dir().join(format!("aether-spawn-{}", std::process::id()));
    let r = Command::new(env!("CARGO_BIN_EXE_aether"))
        .args([
            "build",
            "--out-dir",
            dir.to_str().unwrap(),
            "tests/ui/native/spawn.ae",
        ])
        .env("AETHER_RT_OS_LIB", &rt)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let out = Command::new(dir.join("spawn")).output().unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    let messages: Vec<&str> = text
        .lines()
        .filter_map(|l| l.split_once("] ").map(|(_, m)| m))
        .collect();
    assert_eq!(
        messages,
        [
            "info run: spawned true true false, running 2",
            "info run: nap 1 starts",
            "info run: nap 2 starts",
            "info run: nap 2 ends",
            "info run: running 1",
            "info run: nap 1 ends",
            "fault run: ArithmeticFault, in a spawned task, which ends",
            "info run: spawned true, running 0",
        ],
        "{text}"
    );
    assert_eq!(out.status.code(), Some(0), "{text}");
}

/// `TaskGroup.spawn` on Linux (SPEC E.19): `tests/ui/native/tcp-group.ae`
/// serves each connection in a task of its own, two at once. Two
/// connections are used in turn while both are open, which a server of
/// one connection at a time couldn't do; a third is turned away while
/// they are. SIGINT then ends it.
#[test]
fn native_task_groups_serve_connections_at_once() {
    use std::io::{BufRead, BufReader, Read, Write};
    let Some(rt) = aether_tests::build_os_runtime() else {
        panic!("the runtime for native programs didn't build");
    };
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let dir = std::env::temp_dir().join(format!("aether-tcp-group-{}", std::process::id()));
    let r = Command::new(env!("CARGO_BIN_EXE_aether"))
        .args([
            "build",
            "--out-dir",
            dir.to_str().unwrap(),
            "tests/ui/native/tcp-group.ae",
        ])
        .env("AETHER_RT_OS_LIB", &rt)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let mut child = Command::new(dir.join("tcp-group"))
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let first = lines.next().unwrap().unwrap();
    let port: u16 = first
        .rsplit(' ')
        .next()
        .and_then(|p| p.parse().ok())
        .unwrap_or_else(|| panic!("no port in {first:?}"));
    let connect = || {
        let c = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        c.set_read_timeout(Some(std::time::Duration::from_secs(5)))
            .unwrap();
        c
    };
    let echo = |c: &mut std::net::TcpStream, text: &[u8]| {
        c.write_all(text).unwrap();
        let mut got = vec![0u8; text.len()];
        c.read_exact(&mut got).unwrap();
        assert_eq!(got, text);
    };
    let mut a = connect();
    let mut b = connect();
    echo(&mut a, b"one");
    echo(&mut b, b"two");
    echo(&mut a, b"three");
    echo(&mut b, b"four");
    // Both are running, so a third is closed at once.
    let mut c = connect();
    let mut rest = [0u8; 1];
    assert_eq!(
        c.read(&mut rest).unwrap(),
        0,
        "the third connection wasn't closed"
    );
    drop((a, b, c));

    let mut logged = Vec::new();
    for line in lines.by_ref() {
        let line = line.unwrap();
        let closed = line.ends_with("closed");
        logged.push(line);
        if closed && logged.iter().filter(|l| l.ends_with("closed")).count() == 2 {
            break;
        }
    }
    let kill = Command::new("kill")
        .args(["-INT", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(kill.success());
    logged.extend(lines.map(|l| l.unwrap()));
    let status = child.wait().unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    let messages: Vec<&str> = logged
        .iter()
        .filter_map(|l| l.split_once("] ").map(|(_, m)| m))
        .collect();
    assert_eq!(
        messages,
        [
            "info serve: busy",
            "info serve: closed",
            "info serve: closed",
            "stopped by SIGINT"
        ],
        "{first}\n{logged:?}"
    );
    assert_eq!(status.code(), Some(130));
}

/// The key-value store (`examples/native/kv`) answers the Redis protocol:
/// commands split across writes, pipelined, and each of its errors, as
/// `redis-cli` would send them. SIGINT then ends it.
#[test]
fn the_kv_example_speaks_resp() {
    use std::io::{BufRead, BufReader, Read, Write};
    let Some(rt) = aether_tests::build_os_runtime() else {
        panic!("the runtime for native programs didn't build");
    };
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let dir = std::env::temp_dir().join(format!("aether-kv-{}", std::process::id()));
    let r = Command::new(env!("CARGO_BIN_EXE_aether"))
        .args([
            "build",
            "--out-dir",
            dir.to_str().unwrap(),
            "examples/native/kv/src/main.ae",
        ])
        .env("AETHER_RT_OS_LIB", &rt)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let mut child = Command::new(dir.join("main"))
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let first = lines.next().unwrap().unwrap();
    assert!(first.ends_with("listening on port 6380"), "{first}");

    let mut conn = std::net::TcpStream::connect(("127.0.0.1", 6380)).unwrap();
    conn.set_read_timeout(Some(std::time::Duration::from_secs(5)))
        .unwrap();
    let ask = |conn: &mut std::net::TcpStream, sent: &[u8], want: &str| {
        conn.write_all(sent).unwrap();
        let mut got = vec![0u8; want.len()];
        conn.read_exact(&mut got).unwrap();
        assert_eq!(
            String::from_utf8_lossy(&got),
            want,
            "{}",
            String::from_utf8_lossy(sent)
        );
    };
    ask(&mut conn, b"*1\r\n$4\r\nPING\r\n", "+PONG\r\n");
    ask(
        &mut conn,
        b"*3\r\n$3\r\nset\r\n$8\r\ngreeting\r\n$11\r\nhello world\r\n",
        "+OK\r\n",
    );
    ask(
        &mut conn,
        b"*2\r\n$3\r\nGET\r\n$8\r\ngreeting\r\n",
        "$11\r\nhello world\r\n",
    );
    ask(&mut conn, b"*2\r\n$3\r\nGET\r\n$7\r\nmissing\r\n", "$-1\r\n");
    // Pipelined: three commands in one write.
    ask(
        &mut conn,
        b"*3\r\n$3\r\nSET\r\n$1\r\nk\r\n$1\r\nv\r\n*2\r\n$6\r\nEXISTS\r\n$1\r\nk\r\n*1\r\n$6\r\nDBSIZE\r\n",
        "+OK\r\n:1\r\n:2\r\n",
    );
    // A command split across writes.
    conn.write_all(b"*2\r\n$3\r\nDEL\r\n$8\r\ngree").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(50));
    ask(&mut conn, b"ting\r\n", ":1\r\n");
    ask(&mut conn, b"*2\r\n$3\r\nDEL\r\n$8\r\ngreeting\r\n", ":0\r\n");
    let long = format!("*3\r\n$3\r\nSET\r\n$40\r\n{}\r\n$1\r\nx\r\n", "k".repeat(40));
    ask(
        &mut conn,
        long.as_bytes(),
        "-ERR keys are up to 32 bytes, values up to 128\r\n",
    );
    ask(
        &mut conn,
        b"*1\r\n$3\r\nGET\r\n",
        "-ERR wrong number of arguments\r\n",
    );
    ask(
        &mut conn,
        b"*2\r\n$4\r\nINCR\r\n$1\r\nk\r\n",
        "-ERR unknown command\r\n",
    );
    ask(
        &mut conn,
        b"GET k\r\n",
        "-ERR only RESP arrays of bulk strings\r\n",
    );
    drop(conn);

    let mut rest = Vec::new();
    for line in lines.by_ref() {
        let line = line.unwrap();
        let gone = line.contains("client gone");
        rest.push(line);
        if gone {
            break;
        }
    }
    let kill = Command::new("kill")
        .args(["-INT", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(kill.success());
    rest.extend(lines.map(|l| l.unwrap()));
    let status = child.wait().unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    let messages: Vec<&str> = rest
        .iter()
        .filter_map(|l| l.split_once("] ").map(|(_, m)| m))
        .collect();
    assert_eq!(
        messages,
        [
            "info serve: a client",
            "info serve: client gone; 1 keys stored",
            "stopped by SIGINT"
        ],
        "{rest:?}"
    );
    assert_eq!(status.code(), Some(130));
}

/// `net.ws_server` on Linux (SPEC E.13), with `tests/ui/native/ws-server.ae`:
/// a raw client checks the handshake, a greeting, text echoed as binary, a
/// ping, a message too big for the server's buffer, the closing handshake
/// and a request that isn't a WebSocket one; then, if there's a headless
/// Chromium, a browser connects too.
#[test]
fn native_websocket_server_on_linux() {
    use std::io::{BufRead, BufReader, Read, Write};
    let Some(rt) = aether_tests::build_os_runtime() else {
        panic!("the runtime for native programs didn't build");
    };
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let dir = std::env::temp_dir().join(format!("aether-ws-server-{}", std::process::id()));
    let r = Command::new(env!("CARGO_BIN_EXE_aether"))
        .args([
            "build",
            "--out-dir",
            dir.to_str().unwrap(),
            "tests/ui/native/ws-server.ae",
        ])
        .env("AETHER_RT_OS_LIB", &rt)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let mut child = Command::new(dir.join("ws-server"))
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let first = lines.next().unwrap().unwrap();
    let port: u16 = first
        .rsplit(' ')
        .next()
        .and_then(|p| p.parse().ok())
        .unwrap_or_else(|| panic!("no port in {first:?}"));

    // The handshake, with RFC 6455's example key.
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(std::time::Duration::from_secs(5)))
        .unwrap();
    s.write_all(
        b"GET / HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
          Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n",
    )
    .unwrap();
    let mut answer = Vec::new();
    while !answer.ends_with(b"\r\n\r\n") {
        let mut b = [0u8; 1];
        s.read_exact(&mut b).unwrap();
        answer.push(b[0]);
    }
    let answer = String::from_utf8(answer).unwrap();
    assert!(answer.starts_with("HTTP/1.1 101"), "{answer}");
    assert!(
        answer.contains("Sec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo="),
        "{answer}"
    );

    let frame = |s: &mut std::net::TcpStream| -> (u8, Vec<u8>) {
        let mut h = [0u8; 2];
        s.read_exact(&mut h).unwrap();
        let n = match h[1] & 127 {
            126 => {
                let mut b = [0u8; 2];
                s.read_exact(&mut b).unwrap();
                u16::from_be_bytes(b) as usize
            }
            n => n as usize,
        };
        let mut data = vec![0u8; n];
        s.read_exact(&mut data).unwrap();
        (h[0], data)
    };
    let send = |s: &mut std::net::TcpStream, op: u8, data: &[u8]| {
        let mask = [0x12u8, 0x34, 0x56, 0x78];
        let mut f = vec![0x80 | op];
        if data.len() < 126 {
            f.push(0x80 | data.len() as u8);
        } else {
            f.push(0x80 | 126);
            f.extend_from_slice(&(data.len() as u16).to_be_bytes());
        }
        f.extend_from_slice(&mask);
        f.extend(data.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
        s.write_all(&f).unwrap();
    };
    assert_eq!(frame(&mut s), (0x81, b"hello".to_vec()));
    send(&mut s, 1, b"hi there");
    assert_eq!(frame(&mut s), (0x82, b"hi there".to_vec()));
    send(&mut s, 9, b"png");
    assert_eq!(frame(&mut s), (0x8A, b"png".to_vec()));
    let long: Vec<u8> = (0..300u32).map(|i| i as u8).collect();
    send(&mut s, 2, &long);
    assert_eq!(frame(&mut s), (0x82, long));
    send(&mut s, 2, &[7u8; 3000]);
    send(&mut s, 8, b"");
    assert_eq!(frame(&mut s), (0x88, Vec::new()));
    drop(s);

    // Not a WebSocket request: `426`, and closed.
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(std::time::Duration::from_secs(5)))
        .unwrap();
    s.write_all(b"GET / HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
    let mut answer = String::new();
    s.read_to_string(&mut answer).unwrap();
    assert!(answer.starts_with("HTTP/1.1 426"), "{answer}");

    // A browser, if there is one.
    let mut browser_said = None;
    if let Some(browser) = headless_browser() {
        let page_dir = dir.join("page");
        std::fs::create_dir_all(&page_dir).unwrap();
        std::fs::write(
            page_dir.join("index.html"),
            format!(
                r#"<!doctype html><script>
window.got = [];
const ws = new WebSocket("ws://127.0.0.1:{port}");
ws.binaryType = "arraybuffer";
ws.onmessage = (e) => window.got.push(typeof e.data === "string" ? "text:" + e.data : "binary:" + new TextDecoder().decode(e.data));
ws.onopen = () => {{ ws.send("from the browser"); setTimeout(() => ws.close(), 300); }};
ws.onclose = () => window.got.push("closed");
</script>"#
            ),
        )
        .unwrap();
        let out = Command::new("node")
            .args([
                concat!(env!("CARGO_MANIFEST_DIR"), "/tests/browser.mjs"),
                browser.to_str().unwrap(),
                page_dir.to_str().unwrap(),
                "/index.html",
                "100",
                // Once the page has seen the connection close.
                "new Promise((done) => { const look = () => window.got.includes(\"closed\") ? done(window.got) : setTimeout(look, 50); look(); })",
            ])
            .output()
            .unwrap();
        browser_said = Some(String::from_utf8_lossy(&out.stdout).into_owned());
    }

    let kill = Command::new("kill")
        .args(["-INT", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(kill.success());
    let rest: Vec<String> = lines.map(|l| l.unwrap()).collect();
    let status = child.wait().unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    let messages: Vec<&str> = rest
        .iter()
        .filter_map(|l| l.split_once("] ").map(|(_, m)| m))
        .collect();
    let mut expected = vec![
        "info serve: a client",
        "info serve: text of 8 bytes",
        "warn serve: dropped 3000 bytes",
        "info serve: closed",
        "warn serve: not a WebSocket: NotWebSocket",
    ];
    if let Some(said) = &browser_said {
        assert!(
            said.contains(r#"result: ["text:hello","binary:from the browser","closed"]"#),
            "{said}"
        );
        expected.extend([
            "info serve: a client",
            "info serve: text of 16 bytes",
            "info serve: closed",
        ]);
    }
    expected.push("stopped by SIGINT");
    assert_eq!(messages, expected, "{rest:?}");
    assert_eq!(status.code(), Some(130));
}

/// `io.fs` (SPEC E.14): `tests/files.ae` writes, appends, reads and
/// removes a file, in a temporary directory, with the same results on the
/// simulator and on Linux, and leaves nothing behind.
#[test]
fn files_work_on_the_simulator_and_linux() {
    let Some(rt) = aether_tests::build_os_runtime() else {
        panic!("the runtime for native programs didn't build");
    };
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/files.ae");
    let dir = std::env::temp_dir().join(format!("aether-files-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let messages = |text: &str| -> Vec<String> {
        text.lines()
            .filter_map(|l| l.split_once("] ").map(|(_, m)| m.to_string()))
            .filter(|m| !m.starts_with("finished"))
            .collect()
    };
    let sim = Command::new(env!("CARGO_BIN_EXE_aether"))
        .args(["sim", file, "--for", "1ms"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(sim.status.success(), "{}", String::from_utf8_lossy(&sim.stderr));
    let on_sim = messages(&String::from_utf8_lossy(&sim.stdout));
    assert_eq!(
        on_sim,
        [
            "info t: 10 bytes",
            "info t: read 10: first 112, last 66",
            "info t: from 7: 3",
            "info t: missing: NotFound",
            "info t: removed: Ok(())",
        ]
    );
    let r = Command::new(env!("CARGO_BIN_EXE_aether"))
        .args(["build", "--out-dir", "out", file])
        .env("AETHER_RT_OS_LIB", &rt)
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let linux = Command::new(dir.join("out/files"))
        .current_dir(&dir)
        .output()
        .unwrap();
    assert_eq!(linux.status.code(), Some(0));
    assert_eq!(messages(&String::from_utf8_lossy(&linux.stdout)), on_sim);
    // Only the build's output is left.
    let left: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(left, ["out"]);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The store-and-forward example (`examples/native/store`, SPEC E.15)
/// acknowledges readings only once they're synced, carries on from what an
/// earlier run stored, and does the same on Linux.
#[test]
fn the_store_example_acknowledges_only_durable_readings() {
    let Some(rt) = aether_tests::build_os_runtime() else {
        panic!("the runtime for native programs didn't build");
    };
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/native/store/src/main.ae"
    );
    let dir = std::env::temp_dir().join(format!("aether-store-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let messages = |out: &std::process::Output| -> Vec<String> {
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(|l| l.split_once("] ").map(|(_, m)| m.to_string()))
            .filter(|m| !m.starts_with("finished"))
            .collect()
    };
    let sim = |ms: &str| {
        Command::new(env!("CARGO_BIN_EXE_aether"))
            .args(["sim", file, "--for", ms])
            .current_dir(&dir)
            .output()
            .unwrap()
    };
    // Readings at 0, 100, ... 1000 ms: 11, acknowledged in fives.
    assert_eq!(
        messages(&sim("1050ms")),
        [
            "info store: 0 readings already stored",
            "info store: acknowledged: 5 readings on disk",
            "info store: acknowledged: 10 readings on disk",
        ]
    );
    assert_eq!(std::fs::metadata(dir.join("readings.log")).unwrap().len(), 44);
    assert_eq!(
        messages(&sim("550ms")),
        [
            "info store: 11 readings already stored",
            "info store: acknowledged: 16 readings on disk",
        ]
    );
    // On Linux, from a fresh start.
    std::fs::remove_file(dir.join("readings.log")).unwrap();
    std::fs::remove_file(dir.join("trace.log")).unwrap();
    let r = Command::new(env!("CARGO_BIN_EXE_aether"))
        .args(["build", "--out-dir", "out", file])
        .env("AETHER_RT_OS_LIB", &rt)
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let linux = Command::new(dir.join("out/main"))
        .args(["--for", "650ms"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert_eq!(
        messages(&linux),
        [
            "info store: 0 readings already stored",
            "info store: acknowledged: 5 readings on disk",
        ]
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn thread_scope_runs_on_threads_on_the_simulator_and_linux() {
    let Some(rt) = aether_tests::build_os_runtime() else {
        panic!("the runtime for native programs didn't build");
    };
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/scope.ae");
    let dir = std::env::temp_dir().join(format!("aether-scope-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // The threads' lines come in any order: sorted, they must all be there.
    let messages = |text: &str| -> Vec<String> {
        let mut m: Vec<String> = text
            .lines()
            .filter_map(|l| l.split_once("] ").map(|(_, m)| m.to_string()))
            .filter(|m| !m.starts_with("finished"))
            .collect();
        m.sort();
        m
    };
    let mut want: Vec<String> = (0..4).map(|k| format!("info t: thread {k}")).collect();
    // The sum of 0..2,000,000, and of every fourth number from 0.
    want.push("info t: total 1999999000000, first 499999000000".into());
    want.sort();
    let sim = Command::new(env!("CARGO_BIN_EXE_aether"))
        .args(["sim", file, "--for", "1s"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(sim.status.success(), "{}", String::from_utf8_lossy(&sim.stderr));
    assert_eq!(messages(&String::from_utf8_lossy(&sim.stdout)), want);
    let r = Command::new(env!("CARGO_BIN_EXE_aether"))
        .args(["build", "--out-dir", "out", file])
        .env("AETHER_RT_OS_LIB", &rt)
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    for _ in 0..3 {
        let linux = Command::new(dir.join("out/scope"))
            .current_dir(&dir)
            .output()
            .unwrap();
        assert_eq!(linux.status.code(), Some(0));
        assert_eq!(messages(&String::from_utf8_lossy(&linux.stdout)), want);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn par_runs_on_threads_on_the_simulator_and_linux() {
    let Some(rt) = aether_tests::build_os_runtime() else {
        panic!("the runtime for native programs didn't build");
    };
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/par.ae");
    let dir = std::env::temp_dir().join(format!("aether-par-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // The threads' lines come in any order: sorted, they must all be there,
    // each whole.
    let messages = |text: &str| -> Vec<String> {
        let mut m: Vec<String> = text
            .lines()
            .filter_map(|l| l.split_once("] ").map(|(_, m)| m.to_string()))
            .filter(|m| !m.starts_with("finished"))
            .collect();
        m.sort();
        m
    };
    let mut want: Vec<String> = (0..8).map(|k| format!("info t: thread for slot {k}")).collect();
    // The sum of 0..2,000,000, and of every eighth number from 0.
    want.push("info t: total 1999999000000, first slot 249999000000".into());
    want.sort();
    let sim = Command::new(env!("CARGO_BIN_EXE_aether"))
        .args(["sim", file, "--for", "1s"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(sim.status.success(), "{}", String::from_utf8_lossy(&sim.stderr));
    assert_eq!(messages(&String::from_utf8_lossy(&sim.stdout)), want);
    let r = Command::new(env!("CARGO_BIN_EXE_aether"))
        .args(["build", "--out-dir", "out", file])
        .env("AETHER_RT_OS_LIB", &rt)
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    for _ in 0..3 {
        let linux = Command::new(dir.join("out/par"))
            .current_dir(&dir)
            .output()
            .unwrap();
        assert_eq!(linux.status.code(), Some(0));
        assert_eq!(messages(&String::from_utf8_lossy(&linux.stdout)), want);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// An LLVM tool from the LLVM the compiler is built with.
fn llvm_tool(name: &str) -> std::path::PathBuf {
    let out = Command::new("llvm-config")
        .arg("--bindir")
        .output()
        .expect("llvm-config");
    std::path::PathBuf::from(String::from_utf8_lossy(&out.stdout).trim()).join(name)
}

#[test]
fn debug_builds_map_code_to_aether_source() {
    let Some(rt) = aether_tests::build_os_runtime() else {
        panic!("the runtime for native programs didn't build");
    };
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/debug_info.ae");
    let dir = std::env::temp_dir().join(format!("aether-debug-info-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let build = |args: &[&str]| {
        let r = Command::new(env!("CARGO_BIN_EXE_aether"))
            .arg("build")
            .args(args)
            .arg(file)
            .env("AETHER_RT_OS_LIB", &rt)
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    };
    // Where `debug_info.greet` starts, from the symbol table.
    let address = |exe: &std::path::Path| -> u64 {
        let nm = Command::new(llvm_tool("llvm-nm")).arg(exe).output().unwrap();
        let text = String::from_utf8_lossy(&nm.stdout).into_owned();
        let line = text
            .lines()
            .find(|l| l.ends_with(" debug_info.greet"))
            .unwrap_or_else(|| panic!("no `debug_info.greet` in:\n{text}"));
        u64::from_str_radix(line.split(' ').next().unwrap(), 16).unwrap()
    };
    let symbolize = |exe: &std::path::Path, at: u64| -> String {
        let r = Command::new(llvm_tool("llvm-symbolizer"))
            .arg(format!("--obj={}", exe.display()))
            .arg(format!("{at:#x}"))
            .output()
            .unwrap();
        String::from_utf8_lossy(&r.stdout).into_owned()
    };
    build(&["--out-dir", "debug"]);
    let exe = dir.join("debug/debug_info");
    let at = address(&exe);
    let here = symbolize(&exe, at);
    assert!(here.starts_with("debug_info.greet\n"), "{here}");
    assert!(
        here.contains("debug_info.ae:9:"),
        "the declaration's line: {here}"
    );
    // A few bytes on, past the prologue: the body's first line.
    let lines: Vec<String> = (1..64).map(|k| symbolize(&exe, at + k)).collect();
    assert!(lines.iter().any(|l| l.contains("debug_info.ae:10:")), "{lines:?}");
    // Variables, with their types as the source writes them.
    let info = Command::new(llvm_tool("llvm-dwarfdump"))
        .arg("--debug-info")
        .arg(&exe)
        .output()
        .unwrap();
    let info = String::from_utf8_lossy(&info.stdout).into_owned();
    let variable = |name: &str| -> String {
        let at = info
            .find(&format!("DW_AT_name\t(\"{name}\")"))
            .unwrap_or_else(|| panic!("no variable `{name}`"));
        info[at..]
            .lines()
            .take(4)
            .find(|l| l.contains("DW_AT_type"))
            .unwrap_or("")
            .to_string()
    };
    for (name, ty) in [
        ("twice", "Int64"),
        ("r", "Reading"),
        ("xs", "&[Int64]"),
        ("o", "Option<Int64>"),
        ("count", "UInt16"),
        ("a", "Int64"),
    ] {
        let line = variable(name);
        assert!(line.contains(&format!("\"{ty}\"")), "`{name}`: {line}");
    }
    for member in ["temp", "count", "tag", "payload", "ptr", "len"] {
        assert!(
            info.contains(&format!("DW_AT_name\t(\"{member}\")")),
            "no member `{member}`"
        );
    }
    // The program still runs as before.
    let run = Command::new(&exe).output().unwrap();
    assert!(String::from_utf8_lossy(&run.stdout).contains("info main: done 41 45"));
    // Release builds carry none for Aether code.
    build(&["--release", "--out-dir", "release"]);
    let exe = dir.join("release/debug_info");
    let here = symbolize(&exe, address(&exe));
    assert!(!here.contains("debug_info.ae"), "{here}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// gdb on a debug build (SPEC E.17): breaks in a function, steps, prints
/// numbers, a struct, a slice and an `Option`, and shows the async task
/// that called it. Skipped where gdb isn't installed.
#[test]
fn gdb_shows_aether_source_and_values() {
    if Command::new("gdb").arg("--version").output().is_err() {
        eprintln!("gdb isn't installed: skipped");
        return;
    }
    let Some(rt) = aether_tests::build_os_runtime() else {
        panic!("the runtime for native programs didn't build");
    };
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/debug_info.ae");
    let dir = std::env::temp_dir().join(format!("aether-gdb-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let r = Command::new(env!("CARGO_BIN_EXE_aether"))
        .args(["build", "--out-dir", "out", file])
        .env("AETHER_RT_OS_LIB", &rt)
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let script = dir.join("commands.gdb");
    std::fs::write(
        &script,
        "set pagination off\n\
         break debug_info.greet\n\
         break debug_info.first\n\
         run\n\
         next\n\
         print twice\n\
         bt 2\n\
         continue\n\
         print r\n\
         print *xs.ptr@xs.len\n\
         print o\n\
         break debug_info.ae:42\n\
         continue\n\
         print x\n\
         continue\n",
    )
    .unwrap();
    let out = Command::new("gdb")
        .args(["-q", "-batch", "-x"])
        .arg(&script)
        .arg(dir.join("out/debug_info"))
        .current_dir(&dir)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    for want in [
        "debug_info.greet (n=20) at ",
        "debug_info.ae:10",
        "= 40",
        "in debug_info.Hello.main.body",
        "debug_info.first (r=..., xs=..., o=...) at ",
        "debug_info.ae:16",
        "= {temp = 21.5, count = 3}",
        "= {4, 5, 6}",
        "= {tag = Some, payload = {None = {<No data fields>}, Some = {_0 = 41}}}",
        "info main: done 41 45",
        // The inner `x`, which shadows the outer one in its block.
        "= 50",
    ] {
        assert!(text.contains(want), "no `{want}` in:\n{text}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The ground station (SPEC E.18): the simulated satellite sends its
/// downlink as bytes over the raw link (`aether sim --link 8091`), and
/// `examples/native/ground`, built for Linux, connects, finds the packets in
/// the byte stream and decodes them with the satellite's `Housekeeping`.
/// What it prints matches what the simulator's own ground side printed, and
/// it keeps the packets durably in its archive, which it reads back when
/// started again.
#[test]
fn the_ground_station_receives_the_satellites_downlink() {
    let _port = PORT_8091.lock().unwrap_or_else(|e| e.into_inner());
    let Some(rt) = aether_tests::build_os_runtime() else {
        panic!("the runtime for native programs didn't build");
    };
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let dir = std::env::temp_dir().join(format!("aether-ground-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_aether"))
        .args(["build", "--out-dir"])
        .arg(&dir)
        .arg("examples/native/ground/src/main.ae")
        .env("AETHER_RT_OS_LIB", &rt)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let mut sim = Command::new(env!("CARGO_BIN_EXE_aether"));
    sim.args(["sim", "--for", "4s", "--link", "8091", "examples/obc/src/main.ae"])
        .current_dir(root)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    if let Some(rt) = aether_tests::build_runtime() {
        sim.env("AETHER_RT_LIB", rt);
    }
    let sim = sim.spawn().unwrap();
    // It tries the link each second until the simulator is up, and gives up
    // on this run when it closes.
    // In its own directory, where it keeps `telemetry.ccsds`.
    let ground = Command::new(dir.join("main"))
        .args(["--for", "12s"])
        .current_dir(&dir)
        .output()
        .unwrap();
    let sim = sim.wait_with_output().unwrap();
    let sat = String::from_utf8_lossy(&sim.stdout).into_owned();
    let got = String::from_utf8_lossy(&ground.stdout).into_owned();
    // Packet 2 on both sides: the ground station's line has the same
    // values as the simulator's.
    let theirs = sat
        .lines()
        .find(|l| l.contains("Housekeeping seq=2 "))
        .unwrap_or_else(|| panic!("no packet 2 at the simulator's ground side:\n{sat}"));
    let field = |name: &str| {
        let at = theirs.find(&format!("{name}=")).unwrap() + name.len() + 1;
        let rest = &theirs[at..];
        let end = rest
            .find(" faults=")
            .or_else(|| rest.find(" samples="))
            .unwrap_or(rest.len());
        rest[..end].split(' ').take(2).collect::<Vec<_>>().join(" ")
    };
    let want = format!(
        "info downlink: packet 2: {}, {}, {}, {} faults",
        field("op_mode").split(' ').next().unwrap(),
        field("temp"),
        field("battery"),
        field("faults").split(' ').next().unwrap(),
    );
    assert!(
        got.contains(&want),
        "no `{want}` in:\n{got}\nthe simulator:\n{sat}"
    );
    assert!(
        got.contains("info downlink: connected to the satellite's link"),
        "{got}"
    );
    assert!(got.contains("packets, 0 rejected"), "{got}");
    // Each packet is stored after a sync, and the archive is the packets as
    // they arrived: 16 bytes each.
    let stored = got
        .lines()
        .filter(|l| l.contains(" stored: the archive has "))
        .count();
    let archive = std::fs::read(dir.join("telemetry.ccsds")).unwrap();
    assert!(stored >= 2, "{got}");
    assert_eq!(archive.len(), stored * 16, "{got}");
    let last = got.lines().rfind(|l| l.contains(" stored: ")).unwrap();
    assert!(
        last.ends_with(&format!("the archive has {} bytes on disk", stored * 16)),
        "{got}"
    );
    // Started again, it reads the archive back first.
    let again = Command::new(dir.join("main"))
        .args(["--for", "100ms"])
        .current_dir(&dir)
        .output()
        .unwrap();
    let again = String::from_utf8_lossy(&again.stdout).into_owned();
    let seq = archive[archive.len() - 16 + 3];
    assert!(
        again.contains(&format!(
            "info downlink: the archive holds {stored} packets, the last one {seq}"
        )),
        "{again}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The M2 dashboard, unchanged, served by the ground station instead of the
/// simulator's bridge (SPEC E.18): the satellite runs with only `--link`,
/// and the ground station serves pages on port 8090. The page shows what
/// the simulator's ground side printed; in a browser, its Send button's
/// `SetMode` goes through the ground station and up the link, and the
/// satellite's next packet says Safe.
#[test]
fn the_ground_station_serves_the_dashboard() {
    let _page = PORT_8090.lock().unwrap_or_else(|e| e.into_inner());
    let _link = PORT_8091.lock().unwrap_or_else(|e| e.into_inner());
    let Some(rt) = aether_tests::build_os_runtime() else {
        panic!("the runtime for native programs didn't build");
    };
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let dir = std::env::temp_dir().join(format!("aether-ground-page-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_aether"))
        .args(["build", "--out-dir"])
        .arg(&dir)
        .arg("examples/native/ground/src/main.ae")
        .env("AETHER_RT_OS_LIB", &rt)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let station = Command::new(dir.join("main"))
        .args(["--for", "22s"])
        .current_dir(&dir)
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut sim = Command::new(env!("CARGO_BIN_EXE_aether"));
    sim.args([
        "sim",
        "--for",
        "18s",
        "--link",
        "8091",
        "examples/obc/src/main.ae",
    ])
    .current_dir(root)
    .stdout(std::process::Stdio::piped())
    .stderr(std::process::Stdio::piped());
    if let Some(rt) = aether_tests::build_runtime() {
        sim.env("AETHER_RT_LIB", rt);
    }
    let sim = sim.spawn().unwrap();
    let out = run_in_node(
        "dashboard-ground",
        "examples/web/dashboard/src/main.ae",
        "import { readFileSync } from \"node:fs\";\n\
         import { document, element } from \"./fakedom.mjs\";\n\
         globalThis.document = document;\n\
         const e = {};\n\
         for (const id of [\"status\", \"mode\", \"temp\", \"battery\", \"samples\", \"faults\", \"packets\", \"rejected\", \"command\", \"send\", \"sent\", \"log\"]) e[id] = element(\"span\", id);\n\
         const m = await import(\"./main.js\");\n\
         const p = await m.start({ wasm: readFileSync(new URL(\"./main.wasm\", import.meta.url)) });\n\
         const done = () => {\n\
           p.stop();\n\
           console.log([\"status\", \"mode\", \"temp\", \"battery\", \"samples\", \"faults\", \"packets\", \"rejected\"].map((id) => e[id].textContent).join(\"|\"));\n\
           process.exit(0);\n\
         };\n\
         const t = setInterval(() => { if (Number(e.packets.textContent) >= 2) { clearInterval(t); done(); } }, 20);\n\
         setTimeout(done, 9000);\n",
    );
    // In the browser, it also sends `SetMode` with the Send button: the
    // satellite's next packet says Safe, and its log line confirming the
    // command arrives over the bridge as text and shows in the page's log.
    let browser = run_in_browser(
        "dashboard-ground-browser",
        "dashboard",
        500,
        "(async () => {\n\
           const wait = (t) => new Promise((r) => setTimeout(r, t));\n\
           for (let i = 0; i < 90 && Number(document.querySelector(\"#packets\").textContent) < 2; i++) await wait(100);\n\
           const t = (id) => document.getElementById(id).textContent;\n\
           const shown = [\"status\", \"mode\", \"temp\", \"battery\", \"samples\", \"faults\", \"packets\", \"rejected\"].map(t).join(\"|\");\n\
           document.getElementById(\"send\").click();\n\
           for (let i = 0; i < 30 && t(\"mode\") !== \"Safe\"; i++) await wait(100);\n\
           const log = [...document.querySelectorAll(\"#log li\")].map((l) => l.textContent);\n\
           return shown + \" / \" + t(\"sent\") + \" / \" + t(\"mode\") + \" / \" + log.join(\"; \");\n\
         })()",
    );
    let sim = sim.wait_with_output().unwrap();
    let station = station.wait_with_output().unwrap();
    let ground = String::from_utf8_lossy(&sim.stdout).into_owned();
    let served = String::from_utf8_lossy(&station.stdout).into_owned();
    assert!(served.contains("info serve: a page connected"), "{served}");
    dashboard_shows(out.lines().next().unwrap_or(""), "", &ground);
    if let Some(b) = browser {
        let shown = result_line(&b).trim_matches('"').to_string();
        let [shown, sent, mode, _log] = shown.split(" / ").collect::<Vec<_>>()[..] else {
            panic!("{b}\n{ground}");
        };
        dashboard_shows(shown, "0", &ground);
        assert_eq!((sent, mode), ("sent: Safe", "Safe"), "{b}\n{ground}\n{served}");
        assert!(served.contains("info serve: a command of "), "{served}");
        assert!(
            ground.contains("ground uart2: sent SetMode seq=0 op_mode=Safe")
                && ground.contains("info uplink: command: mode Safe"),
            "{ground}"
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The hello-world project (`examples/native/hello`) builds as a Linux
/// program that prints its line and exits.
#[test]
fn the_hello_example_prints_and_exits() {
    let Some(rt) = aether_tests::build_os_runtime() else {
        panic!("the runtime for native programs didn't build");
    };
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let dir = std::env::temp_dir().join(format!("aether-hello-{}", std::process::id()));
    let r = Command::new(env!("CARGO_BIN_EXE_aether"))
        .args([
            "build",
            "--out-dir",
            dir.to_str().unwrap(),
            "examples/native/hello/src/main.ae",
        ])
        .env("AETHER_RT_OS_LIB", &rt)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let out = Command::new(dir.join("main")).output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{stdout}");
    assert!(
        stdout.trim_end().ends_with("info greet: hello, world"),
        "{stdout}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
