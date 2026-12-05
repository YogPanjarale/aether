use aether_diag::Diagnostic;

#[test]
fn json_has_every_field() {
    let d = Diagnostic::error("cannot find `x` in this scope")
        .with_code("E0111")
        .in_file("src/main.ae")
        .primary(3, 5, 1, "not found")
        .secondary(1, 9, 2, "first")
        .note("a note")
        .help("a similar name exists: `y`");
    assert_eq!(
        d.to_json(),
        r#"{"severity":"error","code":"E0111","message":"cannot find `x` in this scope","file":"src/main.ae","labels":[{"line":3,"column":5,"width":1,"text":"not found","primary":true},{"line":1,"column":9,"width":2,"text":"first","primary":false}],"notes":["a note"],"help":["a similar name exists: `y`"]}"#
    );
}

#[test]
fn json_escapes_strings_and_handles_missing_parts() {
    let d = Diagnostic::warning("quote \" backslash \\ newline\n tab\t bell\u{7}");
    assert_eq!(
        d.to_json(),
        r#"{"severity":"warning","code":null,"message":"quote \" backslash \\ newline\n tab\t bell\u0007","file":null,"labels":[],"notes":[],"help":[]}"#
    );
}
