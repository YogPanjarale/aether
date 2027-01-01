# Grammar summary

This appendix gathers the syntax the course used, following the grammar fragments in `SPEC.md` sections 2, 3, 6 and 7 and its Appendices D to F. `{ x }` means zero or more, `[ x ]` optional, `|` a choice, and quoted words are written as they are. It's a reader's summary, not the compiler's grammar; where they differ, `SPEC.md` and the compiler win.

## Lexical structure

- **Comments:** `//` to the end of the line; `///` documents the next item or field. No block comments.
- **Newlines** end statements and separate fields, variants and system items, except inside `( )` and `[ ]`, after a token that can't end a statement (a binary operator, `=`, `,`, `.`, `->`, `=>`, `:`, `(`, `[`, `{`), before `else`, and inside an item's header. `;` can stand for a newline.
- **Identifiers:** ASCII letters, digits and `_`, not starting with a digit. Reserved keywords are never names; this course tripped over `channel`, `bus` and `mode`.
- **Numbers:** `42`, `1_000`, `0x4001_2000`, `0b1010`, `3.14`, `1.0e-3`.
- **Quantities:** a number and a unit, one token: `100 ms`, `3.3 V`, `250 mA`, `21.5 degC`, `5.5 K`, `7.66 km`, `7660 m/s`, `10 Hz`, `90.0 deg`, `4 KiB`.

| Quantity | Units |
| --- | --- |
| `Duration` | `ns`, `us`, `ms`, `s`, `min`, `h` |
| `Hertz` | `Hz`, `kHz`, `MHz` |
| `Volt`, `Ampere`, `Watt` | `mV`, `V`; `mA`, `A`; `mW`, `W` |
| `Celsius`, `TempDelta` | `degC`; `K` |
| `Meter`, `MeterPerSecond` | `mm`, `m`, `km`; `m/s`, `km/s` |
| `Radian` | `rad`, `deg` |
| `Bytes` | `B`, `KiB`, `MiB` |
| `Kilogram`, `Newton`, `NewtonSecond` | `g`, `kg`; `N`, `kN`, `lbf`; `N*s`, `kN*s`, `lbf*s` |
| `MeterPerSecondSquared`, `Pascal` | `m/s^2`; `Pa`, `kPa` |

- **Other literals:** `true`, `false`, `'A'`, `'\u{3A9}'`, `"text\n"`, `b"PING\r\n"`, `[1, 2, 3]`, `[0; 256]`.
- **Placeholders** in log strings and `Text.write`: `{name}`, `{a.b}`, `{name:?}`; `{{` and `}}` for braces.

## Items

```text
file       = { import | item }
import     = "import" path [ "." "{" ident { "," ident } "}" ]
item       = { attribute } [ "pub" ] ( const | type | struct | enum | fn | extend
             | trait | impl | device | packet | extern_js | system | comptime_assert )
attribute  = "@" ident [ "(" args ")" ]
const      = "const" ident [ ":" type ] "=" const_expr
comptime_assert = "comptime" "assert" const_expr
type       = "type" ident "=" type_expr          // alias, or `T range a..=b`
struct     = "struct" ident [ generics ] "{" { [ "pub" ] ident ":" type_expr } "}"
enum       = "enum" ident [ generics ] "{" { ident [ "(" types ")" ] [ "=" int ] } "}"
fn         = [ "async" ] "fn" ident [ generics ] "(" [ params ] ")" [ "->" type_expr ]
             [ "uses" effect { "," effect } ] [ where ] block
params     = param { "," param }
param      = ident ":" type_expr | "self" | "&self" | "&var self"
generics   = "<" gparam { "," gparam } ">"
gparam     = ident [ ":" bound { "+" bound } ] | "const" ident ":" type_expr
effect     = "hw" | "block" [ "(" duration ")" ] | "alloc" "(" ident ")" | "raise" "(" path ")"
extend     = "extend" type_expr "{" { fn } "}"
trait      = "trait" ident [ generics ] "{" { fn_signature | fn | "type" ident } "}"
impl       = "impl" path "for" type_expr "{" { fn | "type" ident "=" type_expr } "}"
extern_js  = "extern" "\"js\"" "{" { fn_signature } "}"
```

## Devices and packets

```text
device    = "device" ident "{" { register } "}"
register  = "reg" ident "@" expr ":" type access [ "{" { reg_field } "}" ]
reg_field = "field" ident ":" type "@" bits [ access ]
access    = "read" | "write" | "read_write" | "write_only"
packet    = "@ccsds(apid = N, kind = telemetry|telecommand)"
            "packet" ident "{" { ident ":" type [ "as" int_type [ "per" quantity ] ] } "}"
```

## Types

```text
type_expr = path [ "<" type_args ">" ]           // UInt8, List<UInt32, in main>
          | type_expr "?"                        // Option
          | "[" type_expr ";" const_expr "]"     // array
          | "&" type_expr | "&var" type_expr     // borrows; &[T] is a slice
          | "(" type_expr { "," type_expr } ")"  // tuple
          | "fn" "(" types ")" [ "->" type_expr ] | "&fn" "(" types ")" [ "->" type_expr ]
          | "dyn" path                           // in &dyn T, Box<dyn T>, Slot<dyn T, N>
          | int_type "range" a ".." b | int_type "range" a "..=" b
```

## Statements and expressions

```text
block     = "{" { statement } [ expr ] "}"
statement = "let" pattern [ ":" type_expr ] "=" expr [ "else" block ]
          | "var" ident [ ":" type_expr ] "=" expr
          | place ( "=" | "+=" | "-=" | "*=" | "/=" ) expr
          | expr | "return" [ expr ] | "break" [ expr ] | "continue" | "raise" expr
expr      = if | match | for | while | loop | par | block | call | literal | path
          | expr binop expr | prefix expr | expr "as" type_expr | expr "?" | expr ".await"
          | "|" params "|" expr                  // closure
if        = "if" expr block [ "else" ( if | block ) ] | "if" "let" pattern "=" expr block [ "else" block ]
match     = "match" expr "{" { pattern [ "if" expr ] "=>" expr } "}"
for       = "for" pattern "in" expr block
while     = "while" expr [ "bound" const_expr ] block
loop      = "loop" block
par       = "par" "for" pattern "in" expr block | "par" block
```

Precedence, highest first: postfix (call, method, field, index, slice, `?`, `.await`); prefix `-`, `not`, `~`, `&`, `&var`, `*`; `as`; `* / %`; `+ -`; `<< >>`; `&`, then `^`, then `|`; comparisons (which don't chain); `and`; `or`.

Patterns: literals, ranges `a..=b`, `_`, names, `var x`, `.Variant(p)`, `Enum.Variant(p)`, `(p, q)`, `Name { field, field: p, .. }`, `Some(p)`, `None`, `Ok(p)`, `Err(p)`, `Full(p)`, `p | q`.

## Systems

```text
system      = { attribute } "system" ident "{" { system_item } "}"
system_item = "board" "=" path ".take()"
            | "channel" ident ":" ( "Channel<" T ", capacity = " N ", overflow = " policy ">"
                                  | "PerCore<Channel<...>>" | "PerCore<Replies<T, slots = N>>" )
            | "pool" ident ":" "Pool<" T "," N ">"
            | "heap" ident ":" "Heap<limit = " bytes ", exhausted = " ( "raise" | "error" ) ">"
            | "executor" ident ":" "ThreadPerCore<cores = " ( N | "all" ) ">"
            | { attribute } task
task        = "task" ident release { clause } block
            | "async" "task" ident { "state" ... | "on" "fault" ... } block
release     = "every" duration | "on" path "min_interval" duration
clause      = "deadline" duration | "priority" N
            | "owns" ident "=" expr | "state" ident ":" type_expr "=" expr
            | "on" "fault" ( "restart" | "ignore" )
policy      = "drop_oldest" | "reject" | "block"
```

System attributes: `@profile(realtime | native | wasm_browser)` (required), `@budget(stack = , pool = , static = )`. Task attributes: `@wcet(t)`, `@executor(name)`. File attribute: `@default_alloc(heap)`. Item attributes: `@derive(Copy, Eq, Debug, Hash, Default)`, `@repr(T)`, `@fault`, `@ccsds(...)`, `@export(js)`.

## Projects

`aether.toml`:

```text
[package]
name = "obc"
version = "0.1.0"

[target]
profile = "realtime"        # or "native", "wasm-browser"
arch = "host"               # "wasm32" for pages, "rp2040" for the Shrike-Lite
board = "SimSat"            # or "ShrikeLite"

[budget]
download = "64 KiB"         # web pages

[dependencies]
obc = { path = "../obc" }
```
