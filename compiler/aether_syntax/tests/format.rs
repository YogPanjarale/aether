//! `aether fmt` (SPEC 12.6): its layout, on small cases and on every `.ae`
//! file in the repository.

use aether_syntax::format::{Refused, format};

fn fmt(src: &str) -> String {
    match format("t.ae", src) {
        Ok(s) => s,
        Err(e) => panic!("not formatted: {e:?}\n{src}"),
    }
}

/// Every `.ae` file under `dir`.
fn files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        let name = p.file_name().unwrap().to_string_lossy();
        if p.is_dir() {
            if !matches!(name.as_ref(), "node_modules" | "target" | "build" | ".git") {
                files(&p, out);
            }
        } else if name.ends_with(".ae") {
            out.push(p);
        }
    }
}

/// Every file that parses formats, and formatting it again changes
/// nothing. (The formatter itself checks that the tokens, line breaks and
/// comments are the same.)
#[test]
fn every_repository_file_formats_and_stays_formatted() {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let mut all = Vec::new();
    for d in ["tests", "examples", "bench", "compiler", "docs/live"] {
        files(&root.join(d), &mut all);
    }
    assert!(all.len() > 200, "only {} files", all.len());
    let (mut formatted, mut changed) = (0, 0);
    let mut problems = Vec::new();
    for p in &all {
        let text = std::fs::read_to_string(p).unwrap();
        match format("f.ae", &text) {
            Err(Refused::Errors) => {}
            Err(Refused::Changed(why)) => problems.push(format!("{}: {why}", p.display())),
            Ok(once) => {
                formatted += 1;
                if once != text {
                    changed += 1;
                }
                match format("f.ae", &once) {
                    Ok(twice) if twice == once => {}
                    Ok(_) => problems.push(format!("{}: not stable", p.display())),
                    Err(e) => problems.push(format!("{}: the result is refused: {e:?}", p.display())),
                }
            }
        }
    }
    eprintln!("{formatted} files formatted, {changed} changed");
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn indents_spaces_and_blank_lines() {
    let messy = "\
import types.{ Reading,Mode }


fn add(a:Int32,b :Int32)->Int32{
  let s=a+b


      if s>10{ return s*2 }
  else {
     s
  }
}
";
    let tidy = "\
import types.{Reading, Mode}

fn add(a: Int32, b: Int32) -> Int32 {
    let s = a + b

    if s>10 { return s*2 }
    else {
        s
    }
}
";
    assert_eq!(fmt(messy), tidy);
}

#[test]
fn lines_that_carry_on_and_headers() {
    let messy = "\
@profile(realtime)
system S {
channel c: Channel<Int32, capacity = 4, overflow = reject>
task t every 10 ms
priority 2
state n: UInt8 = 0
{
let total = n +
1
let m = match total {
.Low => 1
_ => 2
}
}
}
";
    let tidy = "\
@profile(realtime)
system S {
    channel c: Channel<Int32, capacity = 4, overflow = reject>
    task t every 10 ms
        priority 2
        state n: UInt8 = 0
    {
        let total = n +
            1
        let m = match total {
            .Low => 1
            _ => 2
        }
    }
}
";
    assert_eq!(fmt(messy), tidy);
}

#[test]
fn comments_stay_where_they_are() {
    let messy = "\
// Top.
fn f() {
        // Leading.
  let a = 1   // lined up
  let bb = 22 // with this
    /// A doc comment on an item inside.
    let c = a
// Before the brace.
}
";
    let tidy = "\
// Top.
fn f() {
    // Leading.
    let a = 1   // lined up
    let bb = 22 // with this
    /// A doc comment on an item inside.
    let c = a
    // Before the brace.
}
";
    assert_eq!(fmt(messy), tidy);
    assert_eq!(fmt(tidy), tidy);
}

#[test]
fn files_with_errors_are_left_alone() {
    assert!(matches!(format("t.ae", "fn f( {\n"), Err(Refused::Errors)));
    // Windows line endings and a byte-order mark go.
    assert_eq!(fmt("\u{feff}fn f() {\r\n}\r\n"), "fn f() {\n}\n");
}
