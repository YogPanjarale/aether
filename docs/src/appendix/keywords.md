# Keywords and syntax

:::planned More than is built
This page covers the whole design. Every reserved word below is reserved in today's compiler too, but using one for a feature that isn't built is an error, usually `E0190`. Tagged literals and macro calls (`#name`) aren't built. The attributes that are: `@profile`, `@budget` (on a system), `@wcet(t)`, `@derive`, `@repr`, `@fault`, `@ccsds`, `@export(js)`, `@js`, `@default_alloc` and `@executor`. `SPEC.md` has the exact rules.
:::

## Reserved keywords

These words cannot be used as identifiers.

| | | | | |
| --- | --- | --- | --- | --- |
| `and` | `as` | `assert` | `assume` | `async` |
| `await` | `board` | `bound` | `break` | `bus` |
| `channel` | `comptime` | `const` | `continue` | `device` |
| `dyn` | `else` | `ensures` | `enter` | `enum` |
| `extend` | `extern` | `false` | `field` | `fn` |
| `for` | `from` | `if` | `impl` | `import` |
| `in` | `initial` | `interrupt` | `invariant` | `let` |
| `link` | `loop` | `match` | `message` | `mode` |
| `not` | `or` | `otherwise` | `owns` | `packet` |
| `par` | `pool` | `protocol` | `pub` | `quantity` |
| `raise` | `reg` | `requires` | `return` | `schema` |
| `select` | `Self` | `self` | `service` | `shared` |
| `state` | `static` | `struct` | `supervise` | `system` |
| `task` | `test` | `trait` | `true` | `type` |
| `unit` | `unsafe` | `uses` | `var` | `where` |
| `while` | | | | |

## Contextual keywords

These have special meaning only in specific positions and can otherwise be used as names.

| Word | Where |
| --- | --- |
| `every`, `deadline`, `priority`, `min_interval`, `on`, `background` | Task headers |
| `result`, `old` | Inside `ensures` |
| `range` | Type declarations and field types |
| `per` | Packet field scaling |
| `of` | Quantity declarations |
| `roles`, `flow`, `repeat` | Protocol declarations |
| `read`, `write`, `read_write`, `write_only`, `irq` | Device declarations |
| `over` | Link and network bindings |
| `topic`, `network`, `params`, `slot`, `provides`, `heap`, `executor`, `threads` | System bodies |
| `rpc`, `stream` | Service declarations |
| `reserved` | Schema declarations |
| `quote` | Inside `@macro` functions |

## Operators

| Operator | Meaning |
| --- | --- |
| `+ - * / %` | Arithmetic (unit-aware on quantities) |
| `== != < <= > >=` | Comparison |
| `and or not` | Boolean logic (short-circuiting) |
| `& \| ^ << >> ~` | Bitwise operations on integers |
| `= += -= *= /=` | Assignment (only to `var` bindings and fields through `&var`) |
| `&x`, `&var x` | Shared and exclusive borrows |
| `*x` | Copy out of a borrow (for `Copy` types) |
| `?` | Propagate `Err` or `None` |
| `a..b`, `a..=b` | Half-open and inclusive ranges |
| `.` | Field access, method call, module path, enum variant |
| `#name` | Macro call; the input is a balanced `{ }` or `( )` group |
| `=>` | Match arm |
| `->` | Return type; message direction in protocols |
| `@` | Attribute; register offset; field bit position |

## Literals

| Literal | Example |
| --- | --- |
| Integer | `42`, `1_000`, `0x4001_2000`, `0b1010` |
| Float | `3.14`, `1.0e-3` |
| Quantity | `3.7 V`, `450 mA`, `100 ms`, `21.5 degC`, `16 KiB`, `7.66 km/s`, `2.2 kN`, `9.81 m/s^2` |
| Character | `'A'`, `'\n'` |
| String | `"nominal"`, `"temp = {t}"` (interpolation in `log` and `fmt` only) |
| Array | `[1, 2, 3]`, `[0; 64]` |
| Boolean | `true`, `false` |
| Tagged | `ascii"OK\r\n"`, `ip"10.0.0.7"`, `url"https://example.com/{id}"`, `topic"fleet/{sat: UInt16}/hk"`, `hex"DEADBEEF"` |

## Attributes

| Attribute | Applies to | Meaning |
| --- | --- | --- |
| `@profile(p)` | system | Execution profile |
| `@budget(stack =, pool =, static =)` | system, task, fn | Resource limits |
| `@wcet(t)`, `@wcet(from = "...")` | task, interrupt | Declared worst-case execution time |
| `@recursion(max = n)` | fn | Bound on recursion depth |
| `@derive(...)` | struct, enum | Generate trait implementations |
| `@repr(T)` | enum | Fixed representation |
| `@layout(c)`, `@layout(packed)` | struct | Fixed field layout |
| `@fault` | enum | Type can be raised as a fault |
| `@ccsds(...)`, `@can(...)`, `@spacewire(...)`, `@frame(...)` | packet | Wire format |
| `@endian(little)` | packet | Byte order |
| `@extern(stack = n)` | extern fn | Stack bound for foreign code |
| `@expect(warning)` | any | Acknowledge a specific warning |
| `@runtime(service = value, ...)` | system | Replace a runtime service such as `log`, `clock` or `net` |
| `@export(js)` | fn | Callable from JavaScript (WebAssembly profiles) |
| `@js(module = "...")` | extern block | JavaScript module that implements the declarations |
| `@macro` | const fn | The function is a macro, called as `#name` |
| `@literal(prefix = "...")` | impl Literal | Defines a tagged literal |
| `@derivable` | trait | The trait can be used with `@derive` |
| `@json(rename = ...)`, `@cbor(...)` | field | Options read by the codec derives |
| `@open` | schema enum | Unknown values decode to an `Unknown(Int32)` variant |
| `@keep_unknown(max = ...)` | schema | Preserve unknown fields when re-encoding |
| `@deadline(t)` | rpc | Default deadline for a call |
| `@app(slot = ..., base = ...)` | system | The system is an app for a slot in a base system |
| `@safety("...")` | unsafe block, unsafe fn | Why the unsafe code is correct; required |
| `@default_alloc(heap)` | module | Default allocator for growable collections in the file |
| `@executor(name)` | task | Which executor runs an async task |
| `@align(n)`, `@layout(soa)` | struct | Alignment; struct-of-arrays storage in collections |
| `@multiversion(...)` | fn | Compile for several CPU feature sets and choose at startup |
| `@inline(...)`, `@cold` | fn | Code-generation hints |
| `@load(lazy)` | import | Browser: compile the module to a separate chunk loaded on first use |

## Grammar sketch

A simplified grammar of the top-level forms. `SPEC.md` has the grammar of what is built.

```text
file        = { import } { item }
item        = [ "pub" ] ( fn | struct | enum | trait | impl | extend | type_alias
              | const | static | pool | device | board | packet | protocol
              | schema | service | unit | quantity | system | test )

schema      = { attribute } "schema" [ "enum" ] ident "{" { field "@" int [ "=" expr ]
              | "reserved" "@" int { "," "@" int } | "invariant" expr } "}"
service     = "service" ident "{" { "rpc" ident "(" [ "stream" ] type ")" "->" [ "stream" ] type
              { attribute } } "}"

fn          = [ "const" | "async" ] "fn" ident [ generics ] "(" params ")"
              [ "->" type [ "from" idents ] ] [ "uses" effects ]
              { "requires" expr | "ensures" expr } [ where ] block

system      = { attribute } "system" ident "{" { system_item } "}"
system_item = "board" "=" expr | channel | topic | pool | shared | params | link | bus | network
            | task | async_task | interrupt | mode | "initial" ident | supervise

macro_call  = "#" path { token } ( "{" tokens "}" | "(" tokens ")" )

task        = { attribute } "task" ident ( "every" expr | "on" expr [ "min_interval" expr ] )
              [ "deadline" expr ] [ "priority" ( expr | "background" ) ]
              { "owns" ident "=" expr | "state" ident ":" type "=" expr | "on" "fault" policy }
              block
```
