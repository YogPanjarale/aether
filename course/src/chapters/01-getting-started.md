# Getting started and a tour

::: objectives
- build the compiler from the repository, and know where `aether` and its runtime live;
- write, check and run a first program on the simulator;
- use the toolchain's commands: `check`, `sim`, `build`, the reports, `explain`, `fmt`, `new` and `query`;
- read a diagnostic: its code, its location, its labels, its notes and help;
- know what a program looks like: a `system` of `task`s, with no `main`.
:::

## Installing the compiler

The quickest way is a release: one archive from the [releases page](https://github.com/YogPanjarale/aether/releases) with the compiler and everything it links programs with. You need no Rust or C compiler:

```text
curl -LO https://github.com/YogPanjarale/aether/releases/download/v0.0.1/aether-0.0.1-linux-x86_64.tar.xz
curl -LO https://github.com/YogPanjarale/aether/releases/download/v0.0.1/aether-0.0.1-linux-x86_64.tar.xz.sha256
sha256sum -c aether-0.0.1-linux-x86_64.tar.xz.sha256
mkdir -p ~/.local && tar -xJf aether-0.0.1-linux-x86_64.tar.xz -C ~/.local
export PATH="$HOME/.local/aether-0.0.1-linux-x86_64/bin:$PATH"   # add this line to ~/.bashrc or ~/.zshrc to keep it
aether --version
```

It runs on **Ubuntu 24.04**, the system it was built and tried on, and on WSL with Ubuntu 24.04. It needs glibc 2.39 or later and a few system libraries; if one is missing, `sudo apt install libffi8 libzstd1 libxml2` installs them. Other distributions may lack the ICU version it links (74).

**On Windows**, install WSL with Ubuntu 24.04 from PowerShell (`wsl --install -d Ubuntu-24.04`), then run the steps above inside it. From there `aether build --target windows app.ae` makes a `.exe` that runs on Windows with nothing installed. A compiler that runs on Windows itself is planned (`WINDOWS.md`).

To build the compiler from source instead (it's a Rust program in the repository's `compiler/` folder), you need Rust through `rustup` (the version is pinned in `rust-toolchain.toml`), LLVM 23 and `lld` from Homebrew, and a C compiler to drive the linker. `QUICKSTART.md` has the steps and `DEVELOPING.md` the exact versions:

```text
curl https://sh.rustup.rs -sSf | sh       # rustup installs the pinned Rust on first use
brew install llvm lld                     # Homebrew, no sudo
export CARGO_TARGET_DIR=$HOME/.cache/aether-target

cd compiler
cargo build                               # the `aether` command and the runtime library
export PATH="$CARGO_TARGET_DIR/debug:$PATH"
aether --version
```

A source build makes two things: the `aether` command, and `libaether_rt.a`, the runtime library that programs link with. `aether` looks for the runtime beside itself. The other targets have runtimes of their own, built once with `cargo build-os` (Linux programs), `cargo build-browser` (web pages) and `cargo build-rp2040` (the Shrike-Lite board).

Everything in this course was run with the debug build of the compiler at `~/.cache/aether-target/debug/aether`, which reports itself like this:

```output
$ aether --version
aether 0.0.1
```

## A first program

Aether has no `main` function. A program is a **system**: a set of **tasks** that the runtime releases, plus the channels and memory they share. Here is the smallest program that does something:

@run 01/hello.ae

Read it from the top:

- `@profile(realtime)` is an attribute on the system. The profile says what kind of program this is: `realtime` for the simulator and boards, `native` for Linux programs, `wasm_browser` for web pages. A system must have one.
- `system Hello { ... }` declares the system. A program has exactly one.
- `task greet every 1 s { ... }` is a periodic task, released at time 0 and then every second. `1 s` is a *quantity literal*: a number and a unit, in one token.
- `log.info("...")` writes a log line. The log service is always in scope.

`aether check hello.ae` printed nothing: no news is good news, and its exit code was 0. `aether sim --for 3s hello.ae` compiled the program, linked it with the simulator's runtime and ran it for three seconds of *simulated* time. Each line starts with the time, then the level (`info`), then the task's name. The last line is the run's summary.

The first line says `[10 ns]`, not `[0]`. The simulator charges each step of compiled code 10 ns, as if on a 100 MHz processor, so the log call happens 10 ns into the first activation. These times come from a cost model, not from measuring any processor.

The release at 3 s doesn't run: `--for 3s` runs from 0 up to, but not including, 3 s.

## Tasks, state and the clock

A program usually has several tasks at different rates:

@run 01/two-tasks.ae

@fig two-tasks The releases of `two-tasks.ae`. Both tasks are released at 0; `fast` runs four times and `slow` twice in one second.

At 0 both tasks are released together, and `fast` runs first. Without a written `priority`, the compiler gives the task with the shorter deadline (here, the shorter period) the higher priority. Chapter 7 covers priorities in full.

A task keeps nothing between activations unless you say so. `state` declares a variable that belongs to the task and lives from one activation to the next:

@run 01/counter.ae

`state n: UInt32 = 0` sits in the task's *header*, between `every 100 ms` and the body's `{`. Headers may span several lines.

## Log lines and placeholders

`log.debug`, `log.info`, `log.warn` and `log.error` take a string literal. Inside it, `{name}` prints a value and `{name:?}` prints it in its *debug* form, which shows the structure of tuples, arrays, structs and enums:

@run 01/levels.ae

A placeholder names a local, a field path such as `{r.temp}`, or a task's `state`. It is not an expression:

@run 01/placeholder.ae

Bind the value to a name first (`let y = x + 1`), then print `{y}`.

## The toolchain

@fig commands The `aether` commands. The two board commands, `flash` and `monitor`, need a Shrike-Lite and aren't run in this course.

Every command takes a file, or works on the project around the current directory. These are the ones you'll use most:

| Command | Does |
| --- | --- |
| `aether check f.ae` | Parse, resolve, type-check and run every analysis except the stack check. Prints diagnostics only |
| `aether sim [--for 2s] f.ae` | Check, build for the simulator in a temporary directory, and run it. `--for` defaults to 10 s |
| `aether build f.ae` | Check and build into `build/` (or `target/` in a project): a simulator program, a Linux program, an RP2040 image, or a web module, depending on the program |
| `aether report memory f.ae` | Stack, pool and static memory, against the budgets |
| `aether report schedule f.ae` | Each task's worst-case response time |
| `aether report assumptions f.ae` | What the program takes on trust (chapter 6) |
| `aether report size f.ae` | A web page's download size (chapter 10) |
| `aether explain E0702` | A longer explanation of a diagnostic code |
| `aether fmt f.ae` | Lay the file out in the standard style |
| `aether new name` | Make a project |

### How a program is built

@fig pipeline The compiler's stages. `check` runs everything up to the analyses; `build`, `sim` and `report memory` go on through AIR and LLVM, and link with a runtime for the program's target.

The compiler reads source into tokens and an AST, resolves names across modules, checks types, then runs its analyses: moves and borrows, peripheral ownership, effects, the real-time rules, memory budgets and the schedule. A program that passes is lowered to AIR, the compiler's intermediate form, and from there to LLVM IR, an object file, and a program linked with the runtime for its target. The stack check needs the frame sizes LLVM chooses, so it runs only in `build`, `sim` and `report memory`, never in `check`.

### Reports

The reports run `check` first, then print to standard output:

@run 01/reports.ae

The memory report lists each task's stack, measured from the debug build, and the static memory: each channel's buffer (`8 × 4 + 16 = 48 B` for eight `UInt32`s) and each task's `state`. The schedule report uses the execution times declared with `@wcet` to work out each task's worst-case response time. Chapters 5 and 7 explain both in detail.

### Projects

`aether new` makes a project: a folder with a manifest, `aether.toml`, and an entry file, `src/main.ae`. Inside a project, commands need no file name:

@code 01/new-project.cmds
@out 01/new-project

The generated program owns a peripheral of the simulated board, `SimSat`: pin `pa5`, configured as an output. Chapter 8 is about boards.

### Formatting

`aether fmt` lays out a file in one style: four spaces per level, one space around `=` and after `:`, none inside parentheses. It keeps every token, line break and comment, so it can't change what a program means. `--check` changes nothing and exits 1 if a file would change, for scripts:

@code 01/messy.ae
@out 01/messy

### Editors

`aether check --message-format json` prints each diagnostic as one line of JSON, and `aether query hover|definition|complete|symbols` answers questions about a file for an editor. The repository's `editors/vscode/` extension uses them for inline errors, an outline and completion.

## Reading diagnostics

Make a mistake on purpose: misspell `total`.

@run 01/typo.ae

@fig diagnostic The parts of a diagnostic.

Every diagnostic has the same shape:

1. **The headline**: `error[E0111]: cannot find `totl` in this scope`. The code identifies the rule; the message says what went wrong here.
2. **The location**: `--> typo.ae:7:9`, file, line and column, counting from 1.
3. **The snippet**: each line involved, with labels under it. `^` marks the *primary* label, where the problem is; `-` marks *secondary* labels, which explain it (you'll see one in the next chapter).
4. **Notes and help**: `note:` adds facts; `help:` suggests a fix.

`aether explain` prints a longer explanation of any code:

@code 01/explain.cmds
@out 01/explain

The same diagnostic, as an editor gets it:

@run 01/typo-json.ae

### Errors come in stages

The compiler checks in stages, and a stage that finds errors stops the later ones. Here are two mistakes: an unknown name, and a literal too big for its type.

@run 01/two-errors.ae

Only the name was reported. Name resolution runs before type checking, so the literal wasn't looked at yet. Fix the name, and the next stage speaks:

@run 01/two-errors-fixed.ae

Within one stage, every error is reported, in source order, up to 20. Fix the first one first: a later error is sometimes a consequence of an earlier one.

### A taste of what's checked

Errors in Aether go beyond types. Adding a voltage to a temperature is a dimension error:

@run 01/units.ae

The labels show both operands' types. Notice the secondary labels (`-`) on `battery` and `temp`, and the primary (`^`) on the `+`. The rest of the course meets many more: moving a value twice, two tasks owning one pin, a deadline the schedule can't meet, a loop with no bound in a real-time task.

::: mistake Expecting `aether check` to catch stack overflows
`check` doesn't build the program, so it can't measure stacks. A system over its `@budget(stack = …)` passes `check` and fails in `aether build`, `aether sim` or `aether report memory` with `E0501` (chapter 5 shows one).
:::

::: mistake Leaving out the profile
Every system needs a profile; this course uses `realtime` until chapter 9. Without one:

@run 01/no-profile.ae

:::

## Summary

- A program is one `system` of tasks; there is no `main`. `@profile` says what kind of program it is.
- `aether check` checks; `aether sim` runs on simulated time; `aether build` makes something to run; the reports show memory, timing and assumptions.
- Diagnostics have a code, a location, labels, notes and help. `aether explain` says more.
- Simulated times come from a cost model, 10 ns a step.

## Exercises

1. Run `hello.ae` with `--for 2500ms`. How many lines does `greet` print, and what time does the summary line show? Check your answer by running it.
2. Write a program with three tasks, released every 100 ms, 200 ms and 400 ms, each logging its name. Predict the lines `aether sim --for 400ms` prints, in order, then run it.
3. In `counter.ae`, change `state n: UInt32 = 0` to `var n: UInt32 = 0` inside the body. What does the program print now, and why?
4. Run `aether check` on a copy of `typo.ae` with `totl` replaced by `total` and `+= 1` replaced by `+= "one"`. Which stage reports the error this time? Use `aether explain` on its code.
5. What do the `^` and `-` marks mean in a diagnostic? In `units.out`, which part of the expression is the primary label on?

## Solutions

**1.** Releases at 0, 1 s and 2 s fall inside the run, so `greet` prints three lines, and the summary shows `[2.5 s]`:

@run 01/ex1-hello.ae

**2.** At 0 all three run; then `t100` runs at 100 ms, `t100` and `t200` at 200 ms, and `t100` at 300 ms. Shorter periods get higher priorities, so at each instant `t100` runs first:

@run 01/ex2-three.ae

**3.** A `var` in the body is a local: it's made at the start of each activation and gone at its end, so every activation prints `activation 1`.

@run 01/ex3-local.ae

**4.** The name now resolves, so type checking runs and reports a type mismatch, `E0201`:

@run 01/ex4-types.ae

**5.** `^` marks the primary label, where the problem is; `-` marks secondary labels that explain it. In `units.out` the primary label is on the `+` operator; the secondary labels name the types of `battery` and `temp`.
