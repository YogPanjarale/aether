//! The `aether` command.
//!
//! `check` and `report` load the program (the file and everything it
//! imports), parse it, resolve its names, type-check it and run every
//! analysis except stack sizes, and report the errors. `report` then prints
//! its report. The commands are specified in SPEC.md section 11.
//!
//! The `debug` commands are for compiler tests. `aether debug parse <file>`
//! and `aether debug parse-stmts <file>` parse one file (as items, or as a
//! list of statements) and print the AST. `aether debug resolve <file>`
//! loads and resolves a program and lists what every name refers to.
//! `aether debug types <file>` prints every item's types, and `aether debug
//! air <file>` checks a program, then prints its AIR. `aether debug llvm
//! <file>` prints the LLVM IR the backend makes for it.
//!
//! `build` checks a program and compiles it with the LLVM backend.

use std::process::ExitCode;

mod explain;
mod flash;
mod fmt;
mod gzip;
mod project;
mod query;
mod serial;
mod size;

use aether_diag::Diagnostic;
use aether_resolve::{Program, RealFs, Resolution};
use aether_syntax::SourceFile;
use aether_types::Types;

const VERSION: &str = env!("CARGO_PKG_VERSION");

const HELP: &str = "\
Usage: aether <command> [options]

Commands:
  new <name>                   Create a project: aether.toml and src/main.ae
  check [file.ae]              Check a program without building it
  query hover|definition|complete <file.ae> <offset> [--stdin]
                               For editors: what's at a byte offset, as JSON
  query symbols <file.ae> [--stdin]
                               For editors: the file's outline, as JSON
  fmt [--check] <file.ae|dir>... | --stdin
                               Lay files out in the standard style
  report assumptions [file.ae] Check, then list what the program takes on trust
  report memory [file.ae]      Check, then print the memory report
  report schedule [file.ae]    Check, then print the schedule report
  build [file.ae]              Check, compile, and link a program for its board
                               or profile: a simulator program for SimSat, a
                               .uf2 file for the Shrike-Lite, a Linux program
                               for @profile(native), a .wasm module for a page
                               (--target windows: a Windows .exe for a native
                               program, linked from WSL; see WINDOWS.md)
  sim [file.ae]                Build a program and run it on the simulator
  flash [file.ae]              Build a Shrike-Lite program and copy it to the
                               board (restarting it into its boot loader, or
                               waiting for BOOTSEL)
  monitor [file.ae]            Show what the board sends over USB: log lines,
                               and its packets decoded by the ground side
  explain <code>               Explain a diagnostic code, such as E0702

Without a file, a command works on the project around the current
directory: the nearest aether.toml, and its src/main.ae.

Build options:
  --out-dir <dir>   Where the object file and program go (default: `build`,
                    or `target/host/debug` in a project; `target/rp2040/debug`
                    for the Shrike-Lite)
  --release         Optimise
  --no-link         Stop at the object file
  --sim             Build a native program for the simulator, as `sim` does

Sim options:
  --for <duration>   How much simulated time to run (default: `10s`)
  --script <file>    A simulation script: events and expectations
  --trace            Print when each activation starts, is preempted and ends
  --trace-file <f>   Write a timeline for ui.perfetto.dev (Chrome trace format)
  --bridge <port>    Run in real time; packets to WebSocket clients on the port
  --link <port>      Run in real time; packets as bytes to TCP clients on the port
  --jit              Run in LLVM's JIT, without writing or linking the program
  --timing           Print each task's measured time at the end (for tools)
  --release          Run the optimised build

Monitor options:
  --for <duration>   Stop after this long, in wall time (default: until Ctrl-C)
  --from <file>      Read the board's lines from a file instead of the board

Options:
  --message-format json   With `check`: print diagnostics as JSON lines on stdout
  -V, --version           Print the version
  -h, --help              Print this help
";

/// Exit codes: 0 success, 1 the program has errors, 2 the command was used wrongly.
const EXIT_ERRORS: u8 = 1;
const EXIT_USAGE: u8 = 2;

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    // `--message-format json` (or `=json`) may go anywhere after `check`.
    let mut json = false;
    if let Some(i) = args.iter().position(|a| a.starts_with("--message-format")) {
        let value = match args[i].strip_prefix("--message-format=") {
            Some(v) => Some(v.to_string()),
            None if i + 1 < args.len() => Some(args.remove(i + 1)),
            None => None,
        };
        args.remove(i);
        match value.as_deref() {
            Some("json") => json = true,
            Some("human") => {}
            Some(other) => {
                return usage(&format!(
                    "unknown message format `{other}`; formats are `human` and `json`"
                ));
            }
            None => return usage("`--message-format` needs a value: `human` or `json`"),
        }
    }
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["-V" | "--version"] => {
            println!("aether {VERSION}");
            ExitCode::SUCCESS
        }
        [] | ["-h" | "--help"] => {
            print!("{HELP}");
            ExitCode::SUCCESS
        }
        ["explain", code] => match explain::explain(code) {
            Some(text) => {
                print!("{text}");
                ExitCode::SUCCESS
            }
            None => usage(&format!("there's no diagnostic code `{code}`")),
        },
        ["explain", ..] => usage("`explain` needs a code, e.g. `aether explain E0702`"),
        ["new", name] => new_project(name),
        ["new", ..] => usage("`new` needs a name, e.g. `aether new hello_sat`"),
        ["check"] => match target("check", None) {
            Ok(t) => check(&t.file, json),
            Err(code) => code,
        },
        ["check", file] => check(file, json),
        ["fmt", rest @ ..] => fmt::run(rest),
        ["query", "symbols", file, rest @ ..] => {
            let text = match rest {
                [] => match std::fs::read_to_string(file) {
                    Ok(t) => t,
                    Err(e) => return usage(&format!("cannot read `{file}`: {e}")),
                },
                ["--stdin"] => {
                    let mut t = String::new();
                    if std::io::Read::read_to_string(&mut std::io::stdin(), &mut t).is_err() {
                        return usage("`--stdin` needs the file's text on standard input");
                    }
                    t
                }
                _ => return usage("`query symbols` takes only `--stdin` after the file"),
            };
            println!("{}", query::symbols(&file.replace('\\', "/"), text));
            ExitCode::SUCCESS
        }
        ["query", kind, file, offset, rest @ ..] => {
            let Ok(offset) = offset.parse::<u32>() else {
                return usage("`query` needs a byte offset, e.g. `aether query hover src/main.ae 120`");
            };
            let text = match rest {
                [] => None,
                ["--stdin"] => {
                    let mut t = String::new();
                    if std::io::Read::read_to_string(&mut std::io::stdin(), &mut t).is_err() {
                        return usage("`--stdin` needs the file's text on standard input");
                    }
                    Some(t)
                }
                _ => return usage("`query` takes only `--stdin` after the offset"),
            };
            match query::run(kind, file, offset, text) {
                Ok(answer) => {
                    println!("{answer}");
                    ExitCode::SUCCESS
                }
                Err(message) => usage(&message),
            }
        }
        ["query", ..] => {
            usage("`query` needs a kind, a file and a byte offset, e.g. `aether query hover src/main.ae 120`")
        }
        ["debug", "parse-stmts", file] => debug_parse(file, true),
        ["debug", "parse", file] => debug_parse(file, false),
        ["debug", "resolve", file] => debug_resolve(file),
        ["debug", "types", file] => debug_types(file),
        ["debug", "air", file] => debug_air(file),
        ["debug", "llvm", file] => debug_llvm(file),
        ["build", rest @ ..] => build(rest),
        ["sim", rest @ ..] => sim(rest),
        ["flash", rest @ ..] => flash(rest),
        ["monitor", rest @ ..] => monitor(rest),
        ["report", "size"] => match target("report", None) {
            Ok(t) => report_size(&t),
            Err(code) => code,
        },
        ["report", "size", file] => match target("report", Some(file)) {
            Ok(t) => report_size(&t),
            Err(code) => code,
        },
        ["report", "assumptions"] => match target("report", None) {
            Ok(t) => report_assumptions(&t),
            Err(code) => code,
        },
        ["report", "assumptions", file] => match target("report", Some(file)) {
            Ok(t) => report_assumptions(&t),
            Err(code) => code,
        },
        ["report", kind @ ("memory" | "schedule")] => match target("report", None) {
            Ok(t) => report(&t, kind),
            Err(code) => code,
        },
        ["report", kind @ ("memory" | "schedule"), file] => match target("report", Some(file)) {
            Ok(t) => report(&t, kind),
            Err(code) => code,
        },
        ["report", kind, _] => usage(&format!(
            "unknown report `{kind}`; reports are `assumptions`, `memory`, `schedule` and `size`"
        )),
        ["report", ..] => usage("`report` needs a kind and a file, e.g. `aether report schedule main.ae`"),
        [other, ..] => usage(&format!("unknown command `{other}`")),
    }
}

/// What a command works on: the file given, or the project's
/// `src/main.ae`.
struct Target {
    file: String,
    project: Option<project::Project>,
}

/// The file given, or else the project around the current directory, whose
/// manifest warnings are printed. `command` names the command in errors.
fn target(command: &str, file: Option<&str>) -> Result<Target, ExitCode> {
    if let Some(f) = file {
        return Ok(Target {
            file: f.to_string(),
            project: None,
        });
    }
    let cwd = std::env::current_dir().unwrap_or_default();
    match project::find(&cwd) {
        Ok(Some((p, warnings))) => {
            for w in warnings {
                eprint!("{}", w.render(None));
            }
            Ok(Target {
                file: p.entry.clone(),
                project: Some(p),
            })
        }
        Ok(None) => Err(usage(&format!(
            "`{command}` needs a file, or a project: there's no `aether.toml` here or in a directory above"
        ))),
        Err(d) => {
            eprint!("{}", d.render(None));
            Err(ExitCode::from(EXIT_ERRORS))
        }
    }
}

/// `aether new <name>`.
fn new_project(name: &str) -> ExitCode {
    match project::create(std::path::Path::new(name), name) {
        Ok(()) => {
            eprintln!("Created project `{name}`: {name}/aether.toml and {name}/src/main.ae");
            ExitCode::SUCCESS
        }
        Err(d) => {
            eprint!("{}", d.render(None));
            ExitCode::from(EXIT_ERRORS)
        }
    }
}

fn usage(message: &str) -> ExitCode {
    eprint!(
        "{}",
        Diagnostic::error(message)
            .note("run `aether --help` for usage")
            .render(None)
    );
    ExitCode::from(EXIT_USAGE)
}

fn read(file: &str) -> Result<SourceFile, ExitCode> {
    match std::fs::read_to_string(file) {
        Ok(source) => Ok(SourceFile::new(file.replace('\\', "/"), source)),
        Err(e) => {
            eprint!(
                "{}",
                Diagnostic::error(format!("cannot read `{file}`: {e}")).render(None)
            );
            Err(ExitCode::from(EXIT_ERRORS))
        }
    }
}

fn debug_parse(file: &str, stmts: bool) -> ExitCode {
    let file = match read(file) {
        Ok(f) => f,
        Err(code) => return code,
    };
    let (tokens, lex_errors) = aether_syntax::lex(&file);
    let (printed, parse_errors) = if stmts {
        let (stmts, errors) = aether_syntax::parse_stmts(&file, &tokens);
        (aether_syntax::print::stmts(&stmts), errors)
    } else {
        let (ast, errors) = aether_syntax::parse_file(&file, &tokens);
        (aether_syntax::print::file(&ast), errors)
    };
    let errors = aether_syntax::merge_errors(lex_errors, parse_errors);
    if !errors.is_empty() {
        eprint!("{}", aether_diag::render_all(&errors, Some(&file.text)));
        return ExitCode::from(EXIT_ERRORS);
    }
    if !printed.is_empty() {
        println!("{printed}");
    }
    ExitCode::SUCCESS
}

/// The most errors printed before stopping (SPEC 12.1 rule 7).
const MAX_ERRORS: usize = 20;

/// Prints diagnostics, each with its own file's source. As JSON, every
/// diagnostic goes to stdout, one per line, with no cap.
fn print_diagnostics(program: &Program, diags: &[Diagnostic], json: bool) {
    if json {
        for d in diags {
            println!("{}", d.to_json());
        }
        return;
    }
    let shown = &diags[..diags.len().min(MAX_ERRORS)];
    let rendered: Vec<String> = shown
        .iter()
        .map(|d| {
            let source = d
                .file
                .as_deref()
                .and_then(|name| program.files.iter().find(|f| f.source.name == name))
                .map(|f| f.source.text.as_str());
            d.render(source)
        })
        .collect();
    eprint!("{}", rendered.join("\n"));
    if diags.len() > MAX_ERRORS {
        eprint!(
            "\n{}",
            Diagnostic::error(format!("too many errors; stopping after {MAX_ERRORS}")).render(None)
        );
    }
}

fn check(file: &str, json: bool) -> ExitCode {
    let file = match read(file) {
        Ok(f) => f,
        Err(code) => return code,
    };

    let (program, diags) = front_end(file);
    if !diags.is_empty() {
        print_diagnostics(&program, &diags, json);
    }
    if diags.iter().any(|d| d.severity == aether_diag::Severity::Error) {
        return ExitCode::from(EXIT_ERRORS);
    }

    // Every check SPEC 11 asks of `check` has run; stack sizes come with
    // `aether build`.
    ExitCode::SUCCESS
}

/// Loads, resolves and type-checks; each stage runs only if the one before
/// it found no errors. A program without errors can have warnings.
fn front_end(file: SourceFile) -> (Program, Vec<Diagnostic>) {
    let (program, res, mut errors) = aether_resolve::check(file, &RealFs);
    if let (Some(res), true) = (&res, errors.is_empty()) {
        let (types, more) = aether_types::analyse(&program, res);
        // The analyses need a well-typed program (SPEC 12.1: one mistake,
        // one diagnostic).
        if more.is_empty() {
            errors.extend(aether_analysis::check(&program, res, &types));
            if errors.is_empty() {
                errors.extend(aether_analysis::warnings(&program, res, &types));
            }
        }
        errors.extend(more);
        aether_resolve::sort(&program, &mut errors);
    }
    (program, errors)
}

/// Runs the whole check (SPEC 11). With errors, prints them and gives the
/// exit code; otherwise gives the checked program.
fn checked(file: &str) -> Result<(Program, Resolution, Types), ExitCode> {
    let file = read(file)?;
    let (program, res, mut errors) = aether_resolve::check(file, &RealFs);
    let Some(res) = res.filter(|_| errors.is_empty()) else {
        print_diagnostics(&program, &errors, false);
        return Err(ExitCode::from(EXIT_ERRORS));
    };
    let (types, more) = aether_types::analyse(&program, &res);
    if more.is_empty() {
        errors.extend(aether_analysis::check(&program, &res, &types));
    }
    errors.extend(more);
    if !errors.is_empty() {
        aether_resolve::sort(&program, &mut errors);
        print_diagnostics(&program, &errors, false);
        return Err(ExitCode::from(EXIT_ERRORS));
    }
    Ok((program, res, types))
}

/// `aether report memory` and `aether report schedule`: check, then print
/// the report (SPEC 11, 12.3 and 12.4). Nothing goes to stdout if the check
/// finds errors.
fn report(t: &Target, kind: &str) -> ExitCode {
    let (program, res, types) = match checked(&t.file) {
        Ok(c) => c,
        Err(code) => return code,
    };
    let out = match kind {
        "memory" => {
            // The stack table: compile the debug build in memory.
            let module = aether_air::lower(&program, &res, &types);
            let (stacks, frames) =
                match aether_llvm::stack_sizes(&module, aether_air::backend::OptLevel::Debug) {
                    Ok((s, f)) => (task_stacks(&module, &s), task_frames(&module, &f)),
                    Err(e) => {
                        eprint!("{}", Diagnostic::error(e.message).render(None));
                        return ExitCode::from(EXIT_ERRORS);
                    }
                };
            let mut errors = aether_analysis::stack_check(&program, &res, &types, &stacks, &frames);
            if !errors.is_empty() {
                aether_resolve::sort(&program, &mut errors);
                print_diagnostics(&program, &errors, false);
                return ExitCode::from(EXIT_ERRORS);
            }
            aether_analysis::memory_report(&program, &res, &types, Some(&stacks), &frames)
        }
        _ => {
            let module = aether_air::lower(&program, &res, &types);
            let on_board = (module.board.is_some() && module.board.as_deref() != Some("SimSat"))
                .then(|| board_timing(&timing_file(t)))
                .flatten();
            let measured = match on_board {
                Some(m) => Some((m, aether_analysis::Measured::Board)),
                None => measure(&module, &t.file).map(|m| (m, aether_analysis::Measured::Simulator)),
            };
            aether_analysis::schedule_report(
                &program,
                &res,
                &types,
                measured.as_ref().map(|(m, on)| (m.as_slice(), *on)),
            )
        }
    };
    print!("{out}");
    ExitCode::SUCCESS
}

/// `aether report assumptions`: what the program takes on trust (SPEC
/// E.15).
fn report_assumptions(t: &Target) -> ExitCode {
    let (program, res, types) = match checked(&t.file) {
        Ok(c) => c,
        Err(code) => return code,
    };
    print!("{}", aether_analysis::assumptions_report(&program, &res, &types));
    ExitCode::SUCCESS
}

/// `aether report size`: builds the release module in a temporary
/// directory and prints where its bytes go (SPEC D.9).
fn report_size(t: &Target) -> ExitCode {
    let dir = std::env::temp_dir().join(format!("aether-size-{}", std::process::id()));
    let name = t.project.as_ref().map_or("main", |p| p.name.as_str());
    let built = compile(
        &t.file,
        Some(name),
        aether_air::backend::OptLevel::Release,
        &|_| dir.clone(),
        true,
        Mode::Build,
    );
    let result = match built {
        Ok((Some(wasm), _)) if wasm.extension().is_some_and(|e| e == "wasm") => {
            measure_page(&t.file, &dir, name)
        }
        Ok(_) => {
            eprint!(
                "{}",
                Diagnostic::error("`report size` measures web pages; this program isn't one")
                    .note("`report memory` shows a board program's memory")
                    .render(None)
            );
            Err(ExitCode::from(EXIT_USAGE))
        }
        Err(code) => Err(code),
    };
    let _ = std::fs::remove_dir_all(&dir);
    match result {
        Ok((sizes, systems)) => {
            let budget = t.project.as_ref().and_then(|p| p.download);
            print!("{}", size::report(&systems, &sizes, budget));
            match budget.and_then(|b| size::check(&sizes, b)) {
                Some(d) => {
                    eprint!("{}", d.render(None));
                    ExitCode::from(EXIT_ERRORS)
                }
                None => ExitCode::SUCCESS,
            }
        }
        Err(code) => code,
    }
}

/// Measures a web page built in `dir` (SPEC D.9): links its object file
/// again with names, and gives the sizes and the program's systems.
fn measure_page(
    file: &str,
    dir: &std::path::Path,
    name: &str,
) -> Result<(size::Sizes, Vec<String>), ExitCode> {
    let (program, res, types) = checked(file)?;
    let module = aether_air::lower(&program, &res, &types);
    let named = dir.join(format!("{name}.names.wasm"));
    let fail = |message: String| {
        eprint!("{}", Diagnostic::error(message).render(None));
        ExitCode::from(EXIT_ERRORS)
    };
    aether_llvm::wasm_with_names(&module, &dir.join(format!("{name}.o")), &named)
        .map_err(|e| fail(e.message))?;
    let mut js: Vec<String> = Vec::new();
    for i in &module.js_imports {
        if let Some(m) = &i.module {
            let f = aether_llvm::js::module_file(m);
            if !js.contains(&f) {
                js.push(f);
            }
        }
    }
    let modules: Vec<String> = program.modules.iter().map(|m| m.name.clone()).collect();
    let sizes = size::measure(dir, name, &js, &named, &modules);
    let _ = std::fs::remove_file(&named);
    let sizes = sizes.map_err(fail)?;
    let systems = module
        .systems
        .iter()
        .map(|s| s.name.rsplit('.').next().unwrap_or(&s.name).to_string())
        .collect();
    Ok((sizes, systems))
}

/// Where `aether monitor` keeps the times a board measured: in a project,
/// `target/rp2040/timing.txt`; otherwise `build/<file>.timing.txt`.
fn timing_file(t: &Target) -> std::path::PathBuf {
    match &t.project {
        Some(p) => p.root.join("target").join("rp2040").join("timing.txt"),
        None => {
            let stem = std::path::Path::new(&t.file)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "main".into());
            std::path::Path::new("build").join(format!("{stem}.timing.txt"))
        }
    }
}

/// The times `aether monitor` recorded from the board, if there are any.
fn board_timing(path: &std::path::Path) -> Option<Vec<aether_analysis::Timing>> {
    let text = std::fs::read_to_string(path).ok()?;
    let measured = timing_lines(&text);
    (!measured.is_empty()).then_some(measured)
}

/// `timing <system> <task> <activations> <longest ns> [<longest own ns>]`
/// lines; the board's have no last number.
fn timing_lines(text: &str) -> Vec<aether_analysis::Timing> {
    text.lines()
        .filter_map(|line| {
            let mut w = line.strip_prefix("timing ")?.split(' ');
            Some(aether_analysis::Timing {
                system: w.next()?.to_string(),
                task: w.next()?.to_string(),
                activations: w.next()?.parse().ok()?,
                longest: w.next()?.parse().ok()?,
                own: w.next().and_then(|n| n.parse().ok()),
            })
        })
        .collect()
}

/// For `report schedule`: runs the program on the simulator with
/// `--timing`, and returns each task's measured time, to estimate the tasks
/// without `@wcet` and to compare the others' `@wcet` with. If it can't,
/// says why on stderr and returns `None`.
///
/// When every task has `@wcet`, nothing has to be estimated. Then a program
/// for a real board isn't run, since its `@wcet`s are about another
/// processor than the simulator's, and nor is a native one, since a run
/// reads and writes real files.
///
/// A simulator program runs in the JIT (`aether sim --jit`, in a process of
/// its own, so its output doesn't mix with the report). A program for a
/// board, which `sim` doesn't take, is built for the simulator and linked.
fn measure(module: &aether_air::Module, file: &str) -> Option<Vec<aether_analysis::Timing>> {
    let tasks = || module.systems.iter().flat_map(|s| &s.tasks);
    let estimating = tasks().any(|t| t.wcet_ns.is_none());
    let simulated = module.board.is_none() || module.board.as_deref() == Some("SimSat");
    if tasks().next().is_none() || (!estimating && (module.native || !simulated)) {
        return None;
    }
    let what = if estimating {
        "tasks without @wcet aren't estimated"
    } else {
        "the @wcet figures aren't compared with a run"
    };
    if simulated {
        let output = std::env::current_exe()
            .map_err(|e| e.to_string())
            .and_then(|exe| {
                std::process::Command::new(exe)
                    .args([
                        "sim",
                        "--jit",
                        "--timing",
                        "--for",
                        aether_analysis::ESTIMATE_RUN,
                        file,
                    ])
                    .output()
                    .map_err(|e| format!("couldn't run the simulator: {e}"))
            });
        return match output {
            Ok(o) => timed(&o, what),
            Err(why) => {
                eprintln!("warning: {what}: {why}");
                None
            }
        };
    }
    let dir = std::env::temp_dir().join(format!("aether-measure-{}", std::process::id()));
    let request = aether_air::backend::Request {
        module,
        name: "measure",
        target: aether_air::backend::Target::SimSat,
        opt: aether_air::backend::OptLevel::Debug,
        out_dir: &dir,
        link: true,
    };
    let result = aether_air::backend::build(&mut aether_llvm::LlvmBackend, &request)
        .map_err(|e| e.message)
        .and_then(|out| {
            let exe = out.executable.ok_or("nothing was linked")?;
            std::process::Command::new(exe)
                .args(["--for", aether_analysis::ESTIMATE_RUN, "--timing"])
                .output()
                .map_err(|e| format!("couldn't run the simulator: {e}"))
        });
    let _ = std::fs::remove_dir_all(&dir);
    match result {
        Ok(o) => timed(&o, what).map(|mut measured| {
            // The simulator's times estimate this board's, but they don't
            // show one of its `@wcet`s to be wrong.
            measured.retain(|m| tasks().any(|t| t.name == m.task && t.wcet_ns.is_none()));
            measured
        }),
        Err(why) => {
            eprintln!("warning: {what}: {why}");
            None
        }
    }
}

/// The `timing` lines of a measuring run, with a warning if it stopped
/// early. `what` is what a failed run leaves undone.
fn timed(output: &std::process::Output, what: &str) -> Option<Vec<aether_analysis::Timing>> {
    let measured = timing_lines(&String::from_utf8_lossy(&output.stdout));
    if measured.is_empty() && !output.status.success() {
        let why = String::from_utf8_lossy(&output.stderr);
        let why = why.lines().next().unwrap_or("the simulator failed");
        eprintln!("warning: {what}: {why}");
        return None;
    }
    if !output.status.success() {
        eprintln!(
            "warning: the simulator stopped early while measuring the tasks; the times cover what ran before that"
        );
    }
    Some(measured)
}

/// `aether debug air`: check, then lower to AIR and print it.
fn debug_air(file: &str) -> ExitCode {
    let (program, res, types) = match checked(file) {
        Ok(c) => c,
        Err(code) => return code,
    };
    let module = aether_air::lower(&program, &res, &types);
    print!("{}", aether_air::dump::module(&module));
    // A malformed module is a compiler bug.
    let problems = aether_air::validate::module(&module);
    if problems.is_empty() {
        ExitCode::SUCCESS
    } else {
        for p in problems {
            eprintln!("internal error: invalid AIR: {p}");
        }
        ExitCode::from(EXIT_ERRORS)
    }
}

/// `aether build [--release] [--sim] [--out-dir <dir>] [--no-link] <file>`:
/// checks the program, compiles it to `<dir>/<name>.o`, where `name` is
/// the file's stem, and links it with the runtime into `<dir>/<name>`.
fn build(args: &[&str]) -> ExitCode {
    let mut file = None;
    let mut out_dir = None;
    let mut opt = aether_air::backend::OptLevel::Debug;
    let mut link = true;
    let mut mode = Mode::Build;
    let mut i = 0;
    while i < args.len() {
        match args[i] {
            "--release" => opt = aether_air::backend::OptLevel::Release,
            "--no-link" => link = false,
            // For the simulator, as `aether sim` builds: a native program
            // runs on simulated time instead of the operating system's.
            "--sim" => mode = Mode::Sim,
            "--target" => match args.get(i + 1) {
                Some(&"windows") => {
                    mode = Mode::Windows;
                    i += 1;
                }
                _ => return usage("`--target` takes `windows`: a native program built for Windows"),
            },
            "--out-dir" => match args.get(i + 1) {
                Some(d) => {
                    out_dir = Some(std::path::PathBuf::from(d));
                    i += 1;
                }
                None => return usage("`--out-dir` needs a directory"),
            },
            a if a.starts_with('-') => return usage(&format!("unknown option `{a}` for `build`")),
            a if file.is_none() => file = Some(a),
            _ => return usage("`build` takes one file"),
        }
        i += 1;
    }
    let t = match target("build", file) {
        Ok(t) => t,
        Err(code) => return code,
    };
    let release = opt == aether_air::backend::OptLevel::Release;
    // In a project, the program is named after it and goes in
    // `target/<target>/`.
    let name = t.project.as_ref().map(|p| p.name.as_str());
    let dir_for = |target: aether_air::backend::Target| match (&out_dir, &t.project) {
        (Some(d), _) => d.clone(),
        (None, Some(p)) => p.out_dir(target, release),
        (None, None) => "build".into(),
    };
    match compile(&t.file, name, opt, &dir_for, link, mode) {
        Ok((exe, out_dir)) => {
            // A web page's `download` budget, on the release build.
            let budget = t.project.as_ref().and_then(|p| p.download);
            if let (Some(budget), Some(wasm), true) = (budget, &exe, release)
                && wasm.extension().is_some_and(|e| e == "wasm")
            {
                let name = name.unwrap_or("main");
                match measure_page(&t.file, &out_dir, name) {
                    Ok((sizes, _)) => {
                        if let Some(d) = size::check(&sizes, budget) {
                            eprint!("{}", d.render(None));
                            let _ = std::fs::remove_file(wasm);
                            return ExitCode::from(EXIT_ERRORS);
                        }
                    }
                    Err(code) => return code,
                }
            }
            if t.project.is_some() {
                let built = exe.unwrap_or_else(|| out_dir.clone());
                let cwd = std::env::current_dir().unwrap_or_default();
                eprintln!("Built {}", built.strip_prefix(&cwd).unwrap_or(&built).display());
            }
            ExitCode::SUCCESS
        }
        Err(code) => code,
    }
}

/// `aether flash [--release] [file.ae]`: builds a program for a real board
/// and copies it to the board (SPEC 11).
fn flash(args: &[&str]) -> ExitCode {
    let mut file = None;
    let mut opt = aether_air::backend::OptLevel::Debug;
    for a in args {
        match *a {
            "--release" => opt = aether_air::backend::OptLevel::Release,
            a if a.starts_with('-') => return usage(&format!("unknown option `{a}` for `flash`")),
            a if file.is_none() => file = Some(a),
            _ => return usage("`flash` takes one file"),
        }
    }
    let t = match target("flash", file) {
        Ok(t) => t,
        Err(code) => return code,
    };
    let release = opt == aether_air::backend::OptLevel::Release;
    let name = t.project.as_ref().map(|p| p.name.as_str());
    let dir_for = |target: aether_air::backend::Target| match &t.project {
        Some(p) => p.out_dir(target, release),
        None => "build".into(),
    };
    let image = match compile(&t.file, name, opt, &dir_for, true, Mode::Build) {
        Ok((Some(image), _)) if image.extension().is_some_and(|e| e == "uf2") => image,
        Ok((built, _)) => {
            let d = if built.is_some_and(|b| b.extension().is_some_and(|e| e == "wasm")) {
                Diagnostic::error("`aether flash` is for real boards; this program is for a web page")
                    .note("`aether build` built it; load the `.js` file it wrote from a page")
            } else {
                Diagnostic::error("`aether flash` is for real boards; this program is for SimSat")
                    .note("run it with `aether sim`")
            };
            eprint!("{}", d.render(None));
            return ExitCode::from(EXIT_USAGE);
        }
        Err(code) => return code,
    };
    let cwd = std::env::current_dir().unwrap_or_default();
    let shown = image.strip_prefix(&cwd).unwrap_or(&image).display().to_string();
    eprintln!("Built {shown}");
    match flash::flash(&image) {
        Ok(()) => {
            eprintln!("Flashed {shown}; the board restarts and runs it");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprint!(
                "{}",
                Diagnostic::error(e)
                    .note("to put the board in boot mode, hold BOOTSEL while plugging it in, then run `aether flash` again")
                    .render(None)
            );
            ExitCode::from(EXIT_ERRORS)
        }
    }
}

/// What `compile` builds for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// The program's board.
    Build,
    /// The simulator, which a program for a real board can't run on.
    Sim,
    /// The host, as the ground station for a program on a real board: it
    /// only reads the program's packet table.
    Ground,
    /// Windows, for a native program (`aether build --target windows`).
    Windows,
}

/// `aether monitor [--for <duration>] [--from <file>] [file.ae]`: the
/// ground station for a program on the board. It builds the program for
/// the host, for its packet table, and runs it with `--ground`, which
/// reads the board's lines from USB serial or from a file.
fn monitor(args: &[&str]) -> ExitCode {
    let mut file = None;
    let mut run_for = None;
    let mut from = None;
    let mut i = 0;
    while i < args.len() {
        match (args[i], args.get(i + 1)) {
            ("--for", Some(d)) => {
                match wall_duration(d) {
                    Some(t) => run_for = Some(t),
                    None => return usage(&format!("`--for` needs a duration such as `10s`, not `{d}`")),
                }
                i += 1;
            }
            ("--from", Some(f)) => {
                from = Some(*f);
                i += 1;
            }
            (a, _) if a.starts_with('-') => return usage(&format!("unknown option `{a}` for `monitor`")),
            (a, _) if file.is_none() => file = Some(a),
            _ => return usage("`monitor` takes one file"),
        }
        i += 1;
    }
    let t = match target("monitor", file) {
        Ok(t) => t,
        Err(code) => return code,
    };
    let dir = std::env::temp_dir().join(format!("aether-monitor-{}", std::process::id()));
    let fail = |message: String, note: Option<&str>, code: u8| {
        let _ = std::fs::remove_dir_all(&dir);
        let mut d = Diagnostic::error(message);
        if let Some(n) = note {
            d = d.note(n);
        }
        eprint!("{}", d.render(None));
        ExitCode::from(code)
    };
    let ground = match compile(
        &t.file,
        None,
        aether_air::backend::OptLevel::Debug,
        &|_| dir.clone(),
        true,
        Mode::Ground,
    ) {
        Ok((Some(exe), _)) => exe,
        Ok((None, _)) => return ExitCode::from(EXIT_ERRORS),
        Err(code) => return code,
    };
    let mut source = None;
    let input = match from {
        Some(f) => match std::fs::File::open(f) {
            Ok(f) => std::process::Stdio::from(f),
            Err(e) => return fail(format!("cannot read `{f}`: {e}"), None, EXIT_USAGE),
        },
        None => match serial::open() {
            Ok(mut child) => {
                let out = child.stdout.take().expect("piped");
                source = Some(child);
                std::process::Stdio::from(out)
            }
            Err(e) => return fail(e, None, EXIT_ERRORS),
        },
    };
    let timing = timing_file(&t);
    if let Some(d) = timing.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let mut child = match std::process::Command::new(&ground)
        .arg("--ground")
        .arg("--timing-file")
        .arg(&timing)
        .stdin(input)
        .spawn()
    {
        Ok(c) => c,
        Err(e) => return fail(format!("cannot run the ground side: {e}"), None, EXIT_ERRORS),
    };
    if let Some(limit) = run_for {
        let start = std::time::Instant::now();
        while start.elapsed() < limit && child.try_wait().ok().flatten().is_none() {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
    // The ground side ends when its input does: kill the reader to stop.
    if run_for.is_some()
        && let Some(s) = source.as_mut()
    {
        let _ = s.kill();
    }
    let status = child.wait();
    if let Some(mut s) = source {
        let _ = s.kill();
        if s.wait().is_ok_and(|st| st.code() == Some(3)) {
            return fail(
                "no board on USB serial".to_string(),
                Some("plug the board in, running a program put on it by `aether flash`"),
                EXIT_ERRORS,
            );
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    match status {
        Ok(s) if s.success() => ExitCode::SUCCESS,
        _ => ExitCode::from(EXIT_ERRORS),
    }
}

/// A wall-clock duration: `10s`, `500ms`, `2min`.
fn wall_duration(text: &str) -> Option<std::time::Duration> {
    let split = text.find(|c: char| !c.is_ascii_digit())?;
    let (n, unit) = text.split_at(split);
    let n: u64 = n.parse().ok()?;
    match unit {
        "ms" => Some(std::time::Duration::from_millis(n)),
        "s" => Some(std::time::Duration::from_secs(n)),
        "min" => Some(std::time::Duration::from_secs(n.checked_mul(60)?)),
        _ => None,
    }
}

/// Checks a program, compiles it for its board's target into
/// `out_dir(target)`, and links it unless `link` is false. Returns the
/// program, if one was linked, and the directory. For `sim`, a program
/// for a real board is an error. Errors have been printed when it fails.
fn compile(
    file: &str,
    name: Option<&str>,
    opt: aether_air::backend::OptLevel,
    out_dir: &dyn Fn(aether_air::backend::Target) -> std::path::PathBuf,
    link: bool,
    mode: Mode,
) -> Result<(Option<std::path::PathBuf>, std::path::PathBuf), ExitCode> {
    let (program, res, types) = checked(file)?;
    // `sim` and `monitor` leave them to `check` and `build`.
    if matches!(mode, Mode::Build | Mode::Windows) {
        let mut warnings = aether_analysis::warnings(&program, &res, &types);
        aether_resolve::sort(&program, &mut warnings);
        print_diagnostics(&program, &warnings, false);
    }
    let module = aether_air::lower(&program, &res, &types);
    let target = target_for(&module, mode)?;
    let out_dir = out_dir(target);
    let name = name.unwrap_or_else(|| {
        std::path::Path::new(file)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("main")
    });
    let request = aether_air::backend::Request {
        module: &module,
        name,
        target,
        opt,
        out_dir: &out_dir,
        link,
    };
    match aether_air::backend::build(&mut aether_llvm::LlvmBackend, &request) {
        Ok(out) => {
            if stacks_fit(&program, &res, &types, &module, &out.stacks, &out.frames) {
                return Ok((out.executable, out_dir));
            }
            if let Some(exe) = &out.executable {
                let _ = std::fs::remove_file(exe);
            }
            Err(ExitCode::from(EXIT_ERRORS))
        }
        Err(e) => {
            eprint!("{}", Diagnostic::error(e.message).render(None));
            Err(ExitCode::from(EXIT_ERRORS))
        }
    }
}

/// `E0501`, now that the stacks are known: whether they fit. The errors
/// have been printed when they don't.
fn stacks_fit(
    program: &aether_resolve::Program,
    res: &aether_resolve::Resolution,
    types: &aether_types::Types,
    module: &aether_air::Module,
    stacks: &[(aether_air::FnId, u64)],
    frames: &[(aether_air::FnId, u64)],
) -> bool {
    let stacks = task_stacks(module, stacks);
    let frames = task_frames(module, frames);
    let mut errors = aether_analysis::stack_check(program, res, types, &stacks, &frames);
    if errors.is_empty() {
        return true;
    }
    aether_resolve::sort(program, &mut errors);
    print_diagnostics(program, &errors, false);
    false
}

/// The target a program is built for in `mode`. For `sim`, a program for a
/// real board or a page is an error, printed here.
fn target_for(module: &aether_air::Module, mode: Mode) -> Result<aether_air::backend::Target, ExitCode> {
    let mut target = aether_air::backend::Target::for_module(module);
    // The simulator runs native programs too, as it always has.
    if mode == Mode::Ground || (mode == Mode::Sim && target == aether_air::backend::Target::Host) {
        target = aether_air::backend::Target::SimSat;
    }
    if mode == Mode::Windows {
        if target != aether_air::backend::Target::Host {
            let d = Diagnostic::error("`--target windows` builds native programs; this one isn't one")
                .note("a native program's system has `@profile(native)`");
            eprint!("{}", d.render(None));
            return Err(ExitCode::from(EXIT_USAGE));
        }
        target = aether_air::backend::Target::Windows;
    }
    if mode == Mode::Sim && target != aether_air::backend::Target::SimSat {
        let d = if target == aether_air::backend::Target::Wasm32 {
            Diagnostic::error("`aether sim` runs SimSat programs; this one is for a web page")
                .note("build it with `aether build`, and load the `.js` file it writes from a page")
        } else {
            let board = module.board.as_deref().unwrap_or_default();
            Diagnostic::error(format!(
                "`aether sim` runs SimSat programs; this one is for the {board} board"
            ))
            .note("build it with `aether build` and copy the `.uf2` file to the board")
        };
        eprint!("{}", d.render(None));
        return Err(ExitCode::from(EXIT_USAGE));
    }
    Ok(target)
}

/// `aether sim --jit`: checks the program and runs it in LLVM's JIT, in
/// this process, with the simulator's command line `args` (SPEC 11.4).
fn sim_jit(file: &str, opt: aether_air::backend::OptLevel, args: &[String]) -> ExitCode {
    let (program, res, types) = match checked(file) {
        Ok(c) => c,
        Err(code) => return code,
    };
    let module = aether_air::lower(&program, &res, &types);
    if let Err(code) = target_for(&module, Mode::Sim) {
        return code;
    }
    let name = std::path::Path::new(file)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("main");
    let argv: Vec<&str> = std::iter::once(name)
        .chain(args.iter().map(String::as_str))
        .collect();
    let run = aether_llvm::jit::run(&module, opt, &argv, |m| {
        stacks_fit(&program, &res, &types, &module, &m.stacks, &m.frames)
    });
    match run {
        Ok(Some(code)) => ExitCode::from(u8::try_from(code).unwrap_or(EXIT_ERRORS)),
        Ok(None) => ExitCode::from(EXIT_ERRORS),
        Err(e) => {
            eprint!("{}", Diagnostic::error(e.message).render(None));
            ExitCode::from(EXIT_ERRORS)
        }
    }
}

/// `aether sim [--for <duration>] [--script <file>] [--bridge <port>]
/// [--link <port>] [--jit] [--release] <file>`: builds the program in a
/// temporary directory and runs it on the simulator with `--summary`,
/// passing its output and exit code through (SPEC 11.2). `--jit` runs it
/// in LLVM's JIT in this process instead (SPEC 11.4). `--bridge` runs it in
/// real time and sends its packets to WebSocket clients (SPEC D.8);
/// `--link` sends them as bytes to TCP clients (SPEC E.18).
fn sim(args: &[&str]) -> ExitCode {
    let mut file = None;
    let mut run_for = "10s".to_string();
    let mut script = None;
    let mut trace = false;
    let mut trace_file = None;
    let mut bridge = None;
    let mut raw_link = None;
    let mut jit = false;
    let mut timing = false;
    let mut opt = aether_air::backend::OptLevel::Debug;
    let mut i = 0;
    while i < args.len() {
        match (args[i], args.get(i + 1)) {
            ("--release", _) => opt = aether_air::backend::OptLevel::Release,
            ("--jit", _) => jit = true,
            ("--timing", _) => timing = true,
            ("--for", Some(d)) => {
                run_for = d.to_string();
                i += 1;
            }
            ("--script", Some(s)) => {
                script = Some(*s);
                i += 1;
            }
            ("--trace", _) => trace = true,
            ("--trace-file", Some(f)) => {
                trace_file = Some(*f);
                i += 1;
            }
            ("--bridge", Some(p)) => {
                if p.parse::<u16>().is_err() {
                    return usage(&format!("`--bridge` needs a port number, not `{p}`"));
                }
                bridge = Some(*p);
                i += 1;
            }
            ("--bridge", None) => return usage("`--bridge` needs a port, e.g. `--bridge 8090`"),
            ("--link", Some(p)) => {
                if p.parse::<u16>().is_err() {
                    return usage(&format!("`--link` needs a port number, not `{p}`"));
                }
                raw_link = Some(*p);
                i += 1;
            }
            ("--link", None) => return usage("`--link` needs a port, e.g. `--link 8091`"),
            ("--trace-file", None) => return usage("`--trace-file` needs a path"),
            ("--for", None) => return usage("`--for` needs a duration, e.g. `--for 10s`"),
            ("--script", None) => return usage("`--script` needs a file"),
            (a, _) if a.starts_with('-') => return usage(&format!("unknown option `{a}` for `sim`")),
            (a, _) if file.is_none() => file = Some(a),
            _ => return usage("`sim` takes one file"),
        }
        i += 1;
    }
    let t = match target("sim", file) {
        Ok(t) => t,
        Err(code) => return code,
    };
    // The simulator's command line (SPEC 11.2).
    let mut run_args: Vec<String> = vec!["--for".into(), run_for.clone(), "--summary".into()];
    if let Some(s) = script {
        run_args.extend(["--script".into(), s.to_string()]);
    }
    if trace {
        run_args.push("--trace".into());
    }
    if timing {
        run_args.push("--timing".into());
    }
    if let Some(f) = trace_file {
        run_args.extend(["--trace-file".into(), f.to_string()]);
    }
    if let Some(p) = bridge {
        run_args.extend(["--bridge".into(), p.to_string()]);
    }
    if let Some(p) = raw_link {
        run_args.extend(["--link".into(), p.to_string()]);
    }
    if jit {
        return sim_jit(&t.file, opt, &run_args);
    }
    let dir = std::env::temp_dir().join(format!("aether-sim-{}", std::process::id()));
    let exe = match compile(&t.file, None, opt, &|_| dir.clone(), true, Mode::Sim) {
        Ok((Some(exe), _)) => exe,
        Ok((None, _)) => return ExitCode::from(EXIT_ERRORS),
        Err(code) => {
            let _ = std::fs::remove_dir_all(&dir);
            return code;
        }
    };
    let mut command = std::process::Command::new(&exe);
    command.args(&run_args);
    let status = command.status();
    let _ = std::fs::remove_dir_all(&dir);
    match status {
        Ok(s) => ExitCode::from(s.code().and_then(|c| u8::try_from(c).ok()).unwrap_or(EXIT_ERRORS)),
        Err(e) => {
            eprint!(
                "{}",
                Diagnostic::error(format!("couldn't run the simulator: {e}")).render(None)
            );
            ExitCode::from(EXIT_ERRORS)
        }
    }
}

/// Each task's stack as `(system, task, bytes)`.
fn task_stacks(
    module: &aether_air::Module,
    stacks: &[(aether_air::FnId, u64)],
) -> Vec<(String, String, u64)> {
    aether_air::backend::task_stacks(module, stacks)
        .into_iter()
        .map(|t| (t.system, t.task, t.bytes))
        .collect()
}

fn task_frames(
    module: &aether_air::Module,
    frames: &[(aether_air::FnId, u64)],
) -> Vec<(String, String, u64)> {
    aether_air::backend::task_frames(module, frames)
        .into_iter()
        .map(|t| (t.system, t.task, t.bytes))
        .collect()
}

/// `aether debug llvm <file>`: the unoptimised LLVM IR of a program.
fn debug_llvm(file: &str) -> ExitCode {
    let (program, res, types) = match checked(file) {
        Ok(c) => c,
        Err(code) => return code,
    };
    let module = aether_air::lower(&program, &res, &types);
    let context = aether_llvm::inkwell::context::Context::create();
    let result = aether_llvm::machine(
        aether_air::backend::Target::SimSat,
        aether_air::backend::OptLevel::Debug,
    )
    .and_then(|m| aether_llvm::codegen(&context, &module, &m, "main"));
    match result {
        Ok(m) => {
            print!("{}", m.print_to_string().to_string());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprint!("{}", Diagnostic::error(e.message).render(None));
            ExitCode::from(EXIT_ERRORS)
        }
    }
}

fn debug_types(file: &str) -> ExitCode {
    let file = match read(file) {
        Ok(f) => f,
        Err(code) => return code,
    };
    let (program, res, mut errors) = aether_resolve::check(file, &RealFs);
    let Some(res) = res.filter(|_| errors.is_empty()) else {
        print_diagnostics(&program, &errors, false);
        return ExitCode::from(EXIT_ERRORS);
    };
    let (types, more) = aether_types::analyse(&program, &res);
    errors.extend(more);
    if !errors.is_empty() {
        aether_resolve::sort(&program, &mut errors);
        print_diagnostics(&program, &errors, false);
        return ExitCode::from(EXIT_ERRORS);
    }
    print!("{}", aether_types::dump::dump(&program, &res, &types));
    ExitCode::SUCCESS
}

fn debug_resolve(file: &str) -> ExitCode {
    let file = match read(file) {
        Ok(f) => f,
        Err(code) => return code,
    };
    let (program, res, errors) = aether_resolve::check(file, &RealFs);
    if !errors.is_empty() {
        print_diagnostics(&program, &errors, false);
        return ExitCode::from(EXIT_ERRORS);
    }
    if let Some(res) = res {
        print!("{}", aether_resolve::dump::dump(&program, &res));
    }
    ExitCode::SUCCESS
}
