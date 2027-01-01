//! `aether explain <code>`: a longer explanation of each diagnostic code the
//! compiler emits (SPEC 14). The codes the demo shows have an example.

/// `(code, title, explanation)`. The explanation is plain text, wrapped at
/// 76 columns, and may end with an example.
pub const CODES: &[(&str, &str, &str)] = &[
    (
        "E0101",
        "Syntax error",
        "The parser expected something else here: a missing or unexpected token.
The message names what it expected and what it found.",
    ),
    (
        "E0102",
        "Invalid literal",
        "A literal can't be used as written: an integer too large for any type, a
bad escape in a string, an unknown unit, an enum discriminant or packet
APID out of range (APIDs have 11 bits, 0 to 0x7FF), or a task's period,
`min_interval` or deadline below 1 ns.",
    ),
    (
        "E0103",
        "Unterminated literal",
        "A string or character literal has no closing quote before the end of
the line.",
    ),
    (
        "E0110",
        "Module not available in this profile",
        "Some modules only make sense on some targets. A web page
(`@profile(wasm_browser)`) has no hardware, so it can't import a board
module such as `boards.SimSat`.

Put what both programs need (types, packets, unit conversions) in a module
that neither imports a board from, and import it from both.",
    ),
    (
        "E0111",
        "Unresolved name",
        "Nothing with this name is in scope. Check the spelling, or import it
from the module that declares it.",
    ),
    (
        "E0112",
        "Unresolved import or module",
        "An `import` names a module or item that doesn't exist. A module is a
file: `import sensors` looks for `sensors.ae` next to the importing file.",
    ),
    (
        "E0113",
        "Duplicate definition",
        "Two items, fields, variants or parameters in the same scope have the
same name. Rename one of them.",
    ),
    (
        "E0114",
        "Private item",
        "The item, field or function is declared in another module without
`pub`. Add `pub` to its declaration if other modules should use it.",
    ),
    (
        "E0115",
        "Attribute not allowed here",
        "An attribute is on the wrong kind of item, is given twice, or is
required and missing: `@repr` goes on enums, `@ccsds` on packets, and
`@profile` on systems.",
    ),
    (
        "E0116",
        "A type alias or constant refers to itself",
        "Its value depends on itself, directly or through others, so it has no
value. Give one of them an explicit value.",
    ),
    (
        "E0130",
        "`comptime assert` failed",
        "The condition of a `comptime assert` is false. It's checked when the
program is compiled, so the program is rejected until it holds.",
    ),
    (
        "E0131",
        "Not a constant expression",
        "A constant, an array length, a header clause or a `comptime assert`
needs a value the compiler can work out: literals, other constants,
arithmetic, comparisons, `as` between numbers, `WIRE_SIZE` and
`DATA_SIZE`, and arrays of these. An array constant needs its type
written: `const GAINS: [UInt8; 4] = [1, 2, 4, 8]`.",
    ),
    (
        "E0190",
        "Not supported yet",
        "The language has this feature, but this version of the compiler doesn't.
The message names the feature and the milestone that adds it.",
    ),
    (
        "E0201",
        "Mismatched types",
        "A value has a different type from the one expected. There are no
implicit conversions: convert numbers with `as`, or with `try_from` when
the value might not fit.",
    ),
    (
        "E0202",
        "Wrong arguments or fields",
        "A call has the wrong number of arguments, or a struct literal names an
unknown field, names one twice, or misses one.",
    ),
    (
        "E0203",
        "Incompatible units in arithmetic",
        "Quantities carry their unit in their type, and arithmetic must make
physical sense: volts can't be added to degrees, and two absolute
temperatures can't be added at all, since a `Celsius` value is a point on
a scale. Differences of temperatures (`K`) can be added.

Example:

    if r.battery + r.temp < 3.3 V {    // error: `Volt` + `Celsius`

Compare like with like: `if r.battery < 3.3 V`.",
    ),
    (
        "E0204",
        "No such member",
        "The type has no field, variant, method or associated function of this
name; or a method was called through its type, or an associated function on
a value.",
    ),
    (
        "E0205",
        "Invalid `as` conversion",
        "`as` converts only where nothing can be lost or the meaning is clear.
For a conversion that might not fit, use `T.try_from(x)`, which returns a
`Result`, or `T.clamp(x)`.

`try_from` takes integers, so round a float first:

    match Int16.try_from(x.round()) {
        .Ok(n) => ...
        .Err(_) => ...                 // out of range
    }

`round()`, `floor()` and `ceil()` return `Int32`. They saturate: 1e30
gives 2147483647, with no error. `Int16.try_from` refuses that value, but
a type that holds it can't tell, so compare `x` with the limits first.",
    ),
    (
        "E0206",
        "Unused value",
        "An expression's value is dropped without being used. A `Result` can hold
an error, so handle it with `match`, `?` or `or_raise`, or discard it with
`let _ = ...` to say so.",
    ),
    (
        "E0207",
        "`match` does not cover every value",
        "A `match` must handle every value of its subject. Add an arm for what's
missing, or a `_ => ...` arm.",
    ),
    (
        "E0208",
        "`.await` outside async code",
        "`.await` waits without blocking, so it can only be used where waiting
is allowed: in an `async fn` or an `async task`. Only async functions can
declare `uses await`.

Example:

    task tick every 1 s {
        sleep(10 ms).await   // error: not in async code
    }

Fix: write `async task tick { ... }`, with a loop and `sleep` for the
period, or move the waiting into an async task.",
    ),
    (
        "E0209",
        "Something awaited that can't be, or not awaited that must be",
        "Three things can be awaited: a call of an `async fn`, `sleep(d)`, and
`ch.rx.recv()`. Each of them must be awaited where it's called, with
`.await` right after the call; a future can't be kept in a variable.

Example:

    let w = words.rx.recv()        // error: must be awaited
    let w = words.rx.recv().await  // ok, in async code",
    ),
    (
        "E0210",
        "An async function awaits itself",
        "An awaited call keeps its state inside its caller's, which is how
async code needs no heap: each task's state has a size known when the
program is built. So an async function can't await itself, directly or
through other async functions, since its state would have to contain
itself.

Fix: write the repetition as a loop, or make the function that recurses
an ordinary `fn`.",
    ),
    (
        "E0211",
        "An `impl` that doesn't match its trait",
        "`impl Trait for Type` must give every method the trait declares, each
with the trait's signature (`Self` standing for the type), and nothing
else. Methods that aren't the trait's go in `extend Type { ... }`.

An implementation may use fewer effects than the trait's `uses`, never
more: code that calls through the trait relies on what it declares.

Example:

    trait Shape { fn area(&self) -> Int32 }
    impl Shape for Square {
        fn area(&var self) -> Int32 { ... }  // error: not `&self`
    }",
    ),
    (
        "E0212",
        "A type argument doesn't implement a bound",
        "A type parameter bounded by a trait (`<T: Shape>`) can only be given a
type that implements it, since the function's body calls the trait's
methods. Implement the trait for the type, or pass a value of a type that
does.

Example:

    fn total<T: Shape>(x: &T) -> Int32 { x.area() }
    total(&Circle { r: 1 })    // error: no `impl Shape for Circle`

Inside another generic function, add the bound to the parameter that's
passed on: `fn twice<U: Shape>(x: &U) -> Int32 { 2 * total(x) }`.",
    ),
    (
        "E0213",
        "A `spawn` that isn't one call of an async function",
        "`group.spawn(f(args))` starts the call as a task of its own, which runs
alongside the task that spawned it. So the argument must be one call of an
`async fn`, written without `.await`; the function must return `()`, since
nothing waits for its result; and it can't take references, since the
arguments move into the new task, which may outlive what they borrow.

Example:

    async fn answer() -> UInt32 { ... }
    tasks.spawn(answer())         // error: returns a value
    tasks.spawn(serve(c).await)   // error: awaited

Pass the values themselves, and send results back on a channel.",
    ),
    (
        "E0301",
        "Use of a moved value",
        "A value that isn't `Copy` has one owner. Passing it to a function or
sending it on a channel moves it, and the old name can't be used after.

Example:

    if let Err(Full(_)) = frames.tx.send(frame) { dropped += 1 }
    frame.len = 0                      // error: `frame` was sent

Finish with the value before sending it. A small plain-data type can derive
`Copy` instead, so that it's copied rather than moved.",
    ),
    (
        "E0302",
        "Conflicting borrows",
        "A value can have many shared borrows (`&x`) or one exclusive borrow
(`&var x`) at a time, not both. A borrow bound with `let` lasts until
the end of its block.",
    ),
    (
        "E0304",
        "A derive the fields don't support",
        "A type can derive `Copy`, `Eq` or `Debug` only if every field supports
it too. A `Vec` or a pool slot is never `Copy`.",
    ),
    (
        "E0305",
        "Assigning through an immutable binding",
        "A `let` binding can't be changed, or borrowed with `&var`. Declare it with
`var` if it should change.",
    ),
    (
        "E0306",
        "Cannot move out",
        "A value can't be moved out of a borrow, out of an array element, or out
of a task's `owns` or `state`, since that would leave a hole. Borrow it
instead, or make its type `Copy` if it's small plain data.",
    ),
    (
        "E0401",
        "Undeclared effects",
        "A public function's `uses` clause must cover what its body does: `hw`,
blocking (`block(t)` with a bound), and the faults it can raise. The
message says what the body does and the help gives the clause.",
    ),
    (
        "E0402",
        "Real-time task calls a function that may block",
        "A real-time task must finish before its deadline, so it can't wait on
something without a bound, such as `send` on a channel declared with
`overflow = block`, which waits while the channel is full.

Example:

    channel readings: Channel<Reading, capacity = 16, overflow = block>
    ...
    readings.tx.send(r)                // error, in task `sample`

Use `try_send`, which returns at once, or declare the channel with
`overflow = drop_oldest` or `overflow = reject`.",
    ),
    (
        "E0403",
        "Effect not allowed in this profile",
        "A task in a web page (`@profile(wasm_browser)`) runs on the browser's
main thread, which must never wait: while it waits, the page can't paint or
respond. So `block` isn't allowed there, bounded or not, and neither is
`hw`, since a web page has no hardware. The error points at the operation,
or at the call in the task that leads to it.

Example:

    channel jobs: Channel<UInt32, capacity = 4, overflow = block>
    ...
    jobs.tx.send(1)                    // error, in a wasm_browser task

Use `try_send`, or declare the channel with `overflow = drop_oldest` or
`overflow = reject`.

Heaps are the other case. A `heap` can grow without a fixed bound, so it's
only for native programs and web pages (`@profile(native)` and
`@profile(wasm_browser)`); a real-time system uses a `pool`, with a fixed
number of slots.",
    ),
    (
        "E0405",
        "Real-time task allocates from a heap",
        "A native task with a written `deadline` promises to finish in time, and
allocating from a `heap` has no time bound: the system's allocator can take
much longer on one call than on the next. So a task with a `deadline` must
not grow a `List`, `Text` or `HashMap`, or call a function that does. The
error points at the operation, or at the call in the task that leads to it.

Example:

    task mix every 10 ms deadline 5 ms {
        voices.push(v)                 // error: `push` uses alloc(main)
    }

Allocate in a task without a written `deadline`, or use a fixed-size `Vec`
or a `pool`. A task without one still runs every period, but makes no
promise about its allocations.",
    ),
    (
        "E0406",
        "Real-time clause in a profile without real-time tasks",
        "`priority`, `deadline` and `@wcet` describe real-time tasks. In a web
page (`@profile(wasm_browser)`) tasks run one at a time on the browser's
event loop, as soon as it gets to them, so nothing can promise a deadline
and priorities have no meaning. Remove the clause.

The same goes for an async task in a native program (`@profile(native)`):
it runs in the background, when no real-time task is ready, so it takes no
`priority`, `deadline` or `@wcet`. Make it a periodic task if it needs
them.",
    ),
    (
        "E0407",
        "A misused executor",
        "A native system may declare one executor, `ThreadPerCore`, which runs
the async tasks marked `@executor(name)` on several cores. Each core is a
process with its own copy of the tasks and their state; nothing is shared.

    executor cores: ThreadPerCore<cores = all>   // or a number, 1 to 1024

    @executor(cores)
    async task serve { ... }

So `@executor` names the system's executor and goes on an async task. A
system with an executor has no plain channels or pools, since they can't
join tasks on different cores; it has channels per core instead,
`PerCore<Channel<T, capacity = N, overflow = reject>>`, and reply slots,
`PerCore<Replies<T, slots = N>>`, which only such a system can have. Their
items are copied between processes, so they hold plain data: no
references, heap values or function values. Listen with
`tcp.listen_reuse_port` to share a port between the cores.",
    ),
    (
        "E0501",
        "Stack budget may be exceeded",
        "The stack each task needs, measured from the compiled code's deepest call
path, adds up to more than the system's `@budget(stack = ...)`. Make the
largest task's locals smaller or its calls shallower, or raise the budget.
`aether report memory` shows each task's stack.",
    ),
    (
        "E0502",
        "Pool memory exceeds the budget",
        "The system's pools (slots times slot size) add up to more than
`@budget(pool = ...)`.

Example:

    @budget(stack = 8 KiB, pool = 16 KiB, static = 8 KiB)
    ...
    pool frame_pool: Pool<TelemetryFrame, 64>    // error: 16.5 KiB

Use fewer or smaller slots, or raise `pool` in `@budget`. `aether report
memory` shows each pool.",
    ),
    (
        "E0503",
        "Unbounded recursion",
        "A function calls itself, directly or through others, so its stack has no
bound. Aether has no `@recursion` yet; write it as a bounded `for` loop.",
    ),
    (
        "E0504",
        "Unbounded loop in a real-time task",
        "A real-time task must finish before its deadline, so every loop in it
needs a bound: `for` over a range or collection, or `while cond bound N`.
A periodic task already repeats, so a `loop` around its body isn't needed.

Example:

    task sample every 100 ms deadline 20 ms {
        loop { ... }                   // error: no bound
    }",
    ),
    (
        "E0505",
        "Static memory exceeds the budget",
        "Channels' buffers and tasks' `owns` and `state` add up to more than
`@budget(static = ...)`. Reduce a channel's capacity or a task's state, or
raise the budget.",
    ),
    (
        "E0506",
        "Value too big for its slot",
        "A `Slot<dyn Trait, N>` keeps its value in place, in `N` bytes, so it
needs no heap. `Slot.new(x)` with an `x` whose type is bigger than `N`
bytes, or needs an alignment above 8, can't go in it. Make the slot
bigger, or keep less in the value.",
    ),
    (
        "E0507",
        "Download size exceeds the budget",
        "A web page's release build, its `.wasm` module, `.js` loader and
JavaScript modules after gzip, is bigger than `[budget] download` in
`aether.toml`. `aether report size` shows where the module's bytes go.
Remove what the page doesn't need, or raise the budget.",
    ),
    (
        "E0601",
        "Channel endpoint used by more than one task",
        "Each end of a channel belongs to one task. If two tasks need to send,
give them a channel each.",
    ),
    (
        "E0602",
        "Message type does not match the channel",
        "A channel carries one type, written in its declaration, and every `send`
must give that type.

Example:

    channel to_health: Channel<Reading, capacity = 4, ...>
    ...
    to_health.tx.send(r.temp)          // error: `Celsius`, not `Reading`",
    ),
    (
        "E0603",
        "A task can miss its deadline",
        "Response-time analysis adds up a task's own execution time (`@wcet`),
its blocking, and the interference from tasks of higher priority. If that
can pass the deadline, the program is rejected. The note shows each part.

Example:

    @wcet(1 ms)
    task sample every 100 ms deadline 1 ms priority 3   // error: 1.3 ms

Relax the deadline, or make the task or the tasks above it faster.
`aether report schedule` shows every task's response time.",
    ),
    (
        "E0604",
        "`take()` outside the task the channel releases",
        "`rx.take()` is only allowed in a task released by that channel (`on
ch.rx`), where a message is sure to be waiting. Elsewhere, use
`try_recv()`, which returns an option.",
    ),
    (
        "E0605",
        "Deadline longer than the period",
        "A task's deadline must be no longer than its period (or `min_interval`),
or one activation could still be running when the next is due.",
    ),
    (
        "W0606",
        "The schedule is only partly checked",
        "A warning. Some of the system's tasks have `@wcet` and some don't.
Response-time analysis needs the execution time of a task, and of every
task of at least its priority, so the tasks the warning names could miss
their deadlines without an error.

Example:

    @wcet(1 ms)
    task fast every 10 ms priority 3 { ... }

    task slow every 50 ms priority 2 { ... }     // warning: no `@wcet`

Give each task a `@wcet`. `aether report schedule` estimates the missing
ones by running the program on the simulator, which is a place to start,
not a bound. A system with no `@wcet` at all isn't analysed, and gets no
warning.",
    ),
    (
        "E0702",
        "Peripheral already owned",
        "Each peripheral belongs to one task, so that no two tasks can drive the
same hardware at once.

Example:

    task sample ...
        owns adc = board.adc1
    task health_check ...
        owns adc = board.adc1          // error: `sample` has it

Give the peripheral to one task, and send that task requests, or its
readings, through a channel.",
    ),
    (
        "E0703",
        "Malformed device declaration",
        "A `device` declaration isn't well formed; the message says which part.
SPEC 3.8 describes device declarations.",
    ),
    (
        "E0704",
        "Misplaced or missing `board`",
        "A system's `board = SimSat.take()` must be its first item and appear
once, and it's needed before `owns` can take a peripheral.",
    ),
    (
        "E0801",
        "Index out of bounds",
        "A constant index is past the end of an array constant, as in
`TABLE[3]` when `TABLE` has three values. Indexes start at 0, so the last
is one less than the length. (An index worked out at run time is checked
then instead, and raises `ContractFault`.)",
    ),
    (
        "E0802",
        "Value might be outside a range type",
        "A range type such as `UInt8 range 0..19` accepts only values the
compiler can show are inside it. Convert with a runtime check, using
`try_from` or `clamp` on the range type.",
    ),
    (
        "E0901",
        "Fault has no handler",
        "A task can raise a fault, and it has no `on fault` policy to handle it.
Give the task `on fault restart` (drop its state and make it again) or
`on fault ignore` (keep its state), or don't raise the fault.",
    ),
    (
        "E1201",
        "Type can't cross to JavaScript",
        "Values given to or returned from JavaScript (`extern \"js\"` and
`@export(js)` functions) are copied or lent only for the call. A type that
would let JavaScript keep something of the program's after the call can't
cross: `&var T`, `Owned<T>`, or a slice returned to JavaScript. A quantity
can't cross either, because JavaScript would get a number without its
unit, and `Size` is the size of things in memory.

Example:

    extern \"js\" {
        fn show(v: Volt)            // error: which unit is the number in?
    }

Fix: pass a number in a unit you name, as `show(v.value_in(mV))` with a
`Float64` parameter; pass values rather than `&var`; return a copy rather
than a slice.",
    ),
    (
        "E1202",
        "JavaScript outside a web page",
        "`extern \"js\"` and `@export(js)` functions talk to JavaScript, which
runs only in a web page. The program's system is for another profile,
such as `realtime`.

Fix: use `@profile(wasm_browser)` on the system, or move the JavaScript
functions to a program for a web page. A program with no system and
JavaScript functions is a module for a web page.",
    ),
    (
        "E1203",
        "`net.tcp`, `net.ws_server`, `io.fs` or `par` outside a native program",
        "`net.tcp` and `net.ws_server` open sockets, and `io.fs` files, through
the operating system, so they're for programs with `@profile(native)`. A
web page can't open sockets (it talks to servers with `net.ws`) or files,
and a real-time system has no network stack or file system yet. `par`
runs threads, which only native programs have.

Fix: use `@profile(native)` on the system, or, in a web page, use
`net.ws`.",
    ),
    (
        "E1501",
        "a value that isn't `Share` used by the threads of `par`",
        "The threads of `par for` and `par { }` run at once. They may read
values from outside the body, borrow them, and change the parts no other
thread touches. Two kinds of value can't be used that way: channels,
pools, heaps and peripherals, which serve one thread at a time (they
aren't `Share`); and values moved into the body, which every thread would
try to take.

Fix: use the channel, pool or peripheral before or after `par`. Borrow a
value instead of moving it, or make a copy inside the body.",
    ),
    (
        "E1502",
        "a value mutated from several threads at once",
        "Every thread of a `par for` runs the same body, so changing a value
from outside it, or borrowing it with `&var`, would change it from all of
them at once. In `par { }`, each statement is a thread: one may change a
value only if no other statement uses it.

Fix: go over `&var xs` so each thread changes its own element, and combine
the results after `par`; in `par { }`, change each value in one statement
only.",
    ),
    (
        "E1505",
        "a write acknowledged before it's durable",
        "`io.fs`'s `append` gives a `Pending`: the data has reached the
operating system, which may keep it in memory for a while, so a power cut
can still lose it. Only a sync (`pending.sync().await`) gives a `Durable`,
and a function that acknowledges a write, telling someone it's safe, takes
a `Durable`. Passing it a `Pending` is this error.

Fix: sync first. Or, if losing the last writes is acceptable, say so with
`fs.Durable.by_policy(pending, policy)`; `aether report assumptions` lists
every place that does.",
    ),
    (
        "E1506",
        "control leaving a `par` body",
        "A `par` ends when every one of its threads has finished, so no thread
can leave it early: `return`, `break`, `continue` and `?` are errors in a
`par` body (they are fine in a function the body calls). A `let` at the
top of `par { }` is one too, because its statement is a thread of its own,
and the binding would end with it.

Fix: set a variable declared before `par`, and look at it afterwards;
declare values with `var` before `par { }` and assign them in it.",
    ),
    (
        "E1507",
        "a `par` body that waits, blocks, allocates or uses hardware",
        "The threads of a `par` run at once and to the end. Peripherals,
blocking channels and heaps serve one thread at a time, and an `.await`
would give way to other tasks in the middle of the body. So a `par` body
can't use `hw`, `block` or `alloc`, directly or through a call, and can't
`.await`.

Fix: do that work before or after `par`, and pass the threads what they
need, such as a slice to fill.",
    ),
];

/// The text `aether explain <code>` prints.
pub fn explain(code: &str) -> Option<String> {
    let code = code.to_ascii_uppercase();
    CODES
        .iter()
        .find(|(c, _, _)| *c == code)
        .map(|(c, title, text)| format!("{c}: {title}\n\n{text}\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every code the compiler emits is explained: each `"E0…"` string in
    /// the compiler's sources.
    #[test]
    fn every_emitted_code_is_explained() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
        let mut missing = Vec::new();
        for crate_dir in std::fs::read_dir(root).unwrap().flatten() {
            let src = crate_dir.path().join("src");
            if !src.is_dir() {
                continue;
            }
            let mut stack = vec![src];
            while let Some(dir) = stack.pop() {
                for e in std::fs::read_dir(dir).unwrap().flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        stack.push(p);
                    } else if p.extension().is_some_and(|x| x == "rs") && !p.ends_with("explain.rs") {
                        let text = std::fs::read_to_string(&p).unwrap();
                        for (i, _) in text.match_indices("\"E0").chain(text.match_indices("\"W0")) {
                            let code = &text[i + 1..i + 6];
                            if code.chars().skip(1).all(|c| c.is_ascii_digit())
                                && code != "E0001"
                                && explain(code).is_none()
                                && !missing.contains(&code.to_string())
                            {
                                missing.push(code.to_string());
                            }
                        }
                    }
                }
            }
        }
        assert!(missing.is_empty(), "codes without an explanation: {missing:?}");
    }

    #[test]
    fn explanations_are_sorted_and_wrapped() {
        // By number: `W0606` comes after `E0605`.
        let codes: Vec<&str> = CODES.iter().map(|c| &c.0[1..]).collect();
        let mut sorted = codes.clone();
        sorted.sort();
        assert_eq!(codes, sorted);
        for (code, _, text) in CODES {
            for line in text.lines() {
                assert!(line.chars().count() <= 76, "{code}: {line}");
            }
        }
        assert!(
            explain("e0702")
                .unwrap()
                .starts_with("E0702: Peripheral already owned\n\n")
        );
        assert_eq!(explain("E9999"), None);
    }
}
