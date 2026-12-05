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

#[test]
fn device_from_the_spec_and_guide() {
    let src = "device Adc {
    reg SR @ 0x00: UInt32 read {
        field eoc: Bool @ 1
        field ovr: Bool @ 5
    }
    reg CR2 @ 0x08: UInt32 read_write {
        field adon: Bool @ 0; field align: Align @ 11
        field swstart: Bool @ 30 write_only
    }
    reg SQR3 @ 0x34: UInt32 read_write {
        field sq1: UInt8 range 0..19 @ 0..5
    }
    reg DR @ 0x4C: UInt16 read
}";
    assert_eq!(
        p(src),
        "(device Adc \
         (reg SR @0 UInt32 read (field eoc Bool @1) (field ovr Bool @5)) \
         (reg CR2 @8 UInt32 read_write (field adon Bool @0) (field align Align @11) (field swstart Bool @30 write_only)) \
         (reg SQR3 @52 UInt32 read_write (field sq1 (UInt8 range 0 .. 19) @(.. 0 5))) \
         (reg DR @76 UInt16 read))"
    );
    assert_eq!(p("device Empty {}"), "(device Empty)");
}

#[test]
fn boards() {
    let sim = "board SimSat {
    adc1: Adc           // channels 0 to 18
    uart1: Uart
    pins: Gpio
}";
    assert_eq!(p(sim), "(board SimSat (adc1 Adc) (uart1 Uart) (pins Gpio))");
    let real = "board ObcRevB {
    clock = 84 MHz

    adc1: Adc @ 0x4001_2000
    pins: Gpio @ 0x4002_0000
}";
    assert_eq!(
        p(real),
        "(board ObcRevB (clock = 84MHz) (adc1 Adc @1073815552) (pins Gpio @1073872896))"
    );
}

#[test]
fn packets() {
    let src = "@ccsds(apid = 0x042, kind = telemetry)
pub packet Housekeeping {
    state_code: Mode as UInt8
    temp: Celsius as Int16 per 0.01 degC
    battery: Volt as UInt16 per 1 mV
    samples: UInt8
}";
    assert_eq!(
        p(src),
        "@ccsds(apid = 66, kind = telemetry) pub (packet Housekeeping (state_code Mode as UInt8) \
         (temp Celsius as Int16 per 0.01degC) (battery Volt as UInt16 per 1mV) (samples UInt8))"
    );
}

#[test]
fn error_messages() {
    let cases: &[(&str, &[&str])] = &[
        (
            "device D { reg R @ 0: UInt32 }",
            &[
                "error[E0101]: expected an access mode: `read`, `write`, `read_write` or `write_only`, found `}`",
            ],
        ),
        (
            "device D { reg R @ 0: UInt32 readonly }",
            &[
                "error[E0101]: expected an access mode: `read`, `write`, `read_write` or `write_only`, found identifier `readonly`",
            ],
        ),
        (
            "device D {\n reg R @ 0: UInt32 read {\n  field f: Bool @ 1 rw\n }\n}",
            &[
                "error[E0101]: expected an access mode: `read`, `write`, `read_write` or `write_only`, found identifier `rw`",
            ],
        ),
        (
            "device D { reg R 0: UInt32 read }",
            &["error[E0101]: expected `@`, found a number"],
        ),
        (
            "device D { R @ 0: UInt32 read }",
            &["error[E0101]: expected `reg`, found identifier `R`"],
        ),
        (
            "device D {\n reg R @ 0: UInt32 read {\n  f: Bool @ 1\n }\n}",
            &["error[E0101]: expected `field`, found identifier `f`"],
        ),
        (
            "device D { irq rx = 37 }",
            &["error[E0190]: interrupts are not supported yet"],
        ),
        (
            "board B { retained log: 4 KiB @ 0x4002_4000 }",
            &["error[E0190]: retained memory is not supported yet"],
        ),
        (
            "board B { adc1 Adc }",
            &["error[E0101]: expected `:` or `=`, found identifier `Adc`"],
        ),
        (
            "packet P { t: Celsius per 0.01 degC }",
            &["error[E0101]: `per` needs a wire type"],
        ),
        (
            "packet P { a: UInt8, b: UInt8 }",
            &["error[E0101]: members are separated by new lines or `;`, not `,`"],
        ),
    ];
    for (src, want) in cases {
        assert_eq!(headlines(src), *want, "{src}");
    }
}

#[test]
fn recovery_inside_a_device_keeps_the_other_registers() {
    let src = "device D {\n    reg A @ 0: UInt32\n    reg B @ 4: UInt32 read\n}\nfn after() { }";
    assert_eq!(headlines(src).len(), 1);
    let file = SourceFile::new("t.ae", src);
    let (tokens, _) = lex(&file);
    let (ast, _) = parse_file(&file, &tokens);
    let printed = print::file(&ast);
    assert!(
        printed.contains("(reg B @4 UInt32 read)") && printed.ends_with("(fn after {})"),
        "{printed}"
    );
}

#[test]
fn fuzz_no_panics() {
    let pieces = [
        "device",
        "board",
        "packet",
        "reg",
        "field",
        "irq",
        "retained",
        "per",
        "as",
        "read",
        "write_only",
        "@",
        "0x10",
        "0..5",
        ":",
        "=",
        "{",
        "}",
        "(",
        ")",
        ";",
        ",",
        "\n",
        "A",
        "b",
        "UInt8",
        "range",
        "1 mV",
        "..",
    ];
    let mut seed: u64 = 0x1234_5678_9ABC_DEF1;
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
