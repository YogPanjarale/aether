use std::process::Command;

#[test]
fn builds_links_and_runs() {
    let out = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("llvm_hello");
    let built = llvm_hello::build(&out).expect("build the hello program");

    let ir = std::fs::read_to_string(&built.ir).expect("read the IR");
    assert!(ir.contains("define i32 @main()"), "unexpected IR:\n{ir}");
    assert!(ir.contains("declare i32 @puts(ptr)"), "unexpected IR:\n{ir}");

    let output = Command::new(&built.executable).output().expect("run the program");
    assert!(output.status.success(), "exit status {:?}", output.status);
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        format!("{}\n", llvm_hello::MESSAGE)
    );
}
