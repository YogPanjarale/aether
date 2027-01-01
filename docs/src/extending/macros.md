# Macros

Sometimes a domain has a notation that is clearer than any function call: a table of HTTP routes, an HTML template, a state machine, a table of test cases. **Macros** let a library accept that notation and turn it into ordinary Aether at compile time.

:::planned Not in the compiler yet
Today's compiler has no macros: no `#name { ... }` calls, no `@macro`, and no `aether expand` command. This page is the design.
:::

```aether
#route req {
    GET "/health" => reply.text("ok").await
    GET "/frames/{seq: UInt16}" => send_frame(seq, reply).await
    _ => reply.status(404).empty().await
}
```

## Using macros

A macro call is `#` followed by the macro's name and its input: any tokens up to and including a balanced `{ ... }` or `( ... )` group. Macros can appear wherever an expression, a statement or an item can.

| Macro | From | Expands to |
| --- | --- | --- |
| `#route req { ... }` | `net.http` | A typed matcher over method and path ([HTTP](../networking/http.md#serving-http)) |
| `#html { ... }` | `web.html` | DOM construction with escaping ([WebAssembly](../networking/webassembly.md#a-small-web-app)) |
| `#test_cases fn_name { ... }` | `test` | One test per row of a table |
| `#state_machine Name { ... }` | Example below | An enum of states, an enum of events and a transition function |

The `#` is mandatory and deliberate. It marks every place where code you cannot see is generated, so a reader always knows when the normal rules of reading Aether are suspended. It also lets every tool, from the formatter to an editor that has never heard of a given macro, skip over the macro's input safely: whatever is inside, it is a balanced group of tokens.

To see what a macro produced, ask the compiler:

```sh
$ aether expand src/api.ae:14
```

Editors that use the language server show the same expansion inline.

## Writing a macro

A macro is a `const fn` marked `@macro` that takes tokens and returns tokens. Here is a small state-machine macro of the kind used for robot behaviours:

```aether
#state_machine Door {
    Closed  --open-->     Opening
    Opening --done-->     Open
    Open    --close-->    Closing
    Closing --done-->     Closed
    Closing --obstacle--> Opening
}

var door = Door.Closed
door = door.step(DoorEvent.Open).unwrap_or(door)
```

The implementation:

```aether src/fsm.ae
import core.macro.{Tokens, Ident, Diagnostic, quote}

@macro
pub const fn state_machine(input: Tokens) -> Result<Tokens, Diagnostic> {
    var p = input.parser()
    let name = p.ident()?
    var body = p.braces()?

    var states: Vec<Ident, 64> = Vec.new()
    var events: Vec<Ident, 64> = Vec.new()
    var arms: Vec<Tokens, 256> = Vec.new()
    let ev_type = name.with_suffix("Event")

    while not body.is_empty() {
        let from = body.ident()?
        body.punct("--")?
        let ev = body.ident()?.to_pascal_case()
        body.punct("-->")?
        let to = body.ident()?
        states.insert_unique(from)?
        states.insert_unique(to)?
        events.insert_unique(ev)?
        arms.push(quote { ($name.$from, $ev_type.$ev) => Some($name.$to) })?
    }

    for s in states.iter().skip(1) {
        if not arms.iter().any(|a| a.mentions_target(s)) {
            return Err(Diagnostic.error(s.span(), "state is never entered"))
        }
    }

    Ok(quote {
        @derive(Copy, Eq, Debug)
        pub enum $name { $..states }

        @derive(Copy, Eq, Debug)
        pub enum $ev_type { $..events }

        extend $name {
            pub fn step(self, e: $ev_type) -> Option<$name> {
                match (self, e) {
                    $..arms
                    _ => None
                }
            }
        }
    })
}
```

`quote { ... }` builds tokens, `$x` splices one value into them, and `$..xs` splices a list. `Diagnostic.error` reports a problem at the exact token in the caller's source, so a macro's errors look like the compiler's own.

## The rules

1. **Macros run at compile time, under the `const fn` rules.** They are pure, deterministic and step-limited. A macro cannot read files, open sockets or behave differently on different machines, so builds stay reproducible.
2. **Macros are hygienic.** Names introduced inside `quote` cannot accidentally capture or shadow names at the call site. Only identifiers that came from the macro's input, such as `Door` above, refer to the caller's scope.
3. **The output is ordinary Aether, and everything is checked again.** The expansion is type-checked, borrow-checked, effect-checked and counted in budgets. A macro cannot hide an effect: if its expansion allocates, the enclosing function's `uses` clause must say so.
4. **Errors point at your code.** A type error inside an expansion is reported at the macro call, with a note showing the expanded line:

```diag
error[E0301]: use of moved value `reply`
  --> src/api.ae:16:68
   |
16 |     GET "/frames/{seq: UInt16}" => { send_frame(seq, reply).await; reply.text("sent").await }
   |                                                      -----         ^^^^^ used again here
   |                                                      |
   |                                                      value moved here
   |
note: in this expansion of `#route` (see `aether expand src/api.ae:14`)
help: an arm must answer exactly once; remove one of the replies
```

5. **Macros extend, they do not redefine.** A macro cannot change what `if`, `match` or `+` mean outside its own input, cannot introduce new operators, and in 0.2 cannot appear in type positions.

:::design Why not more?
Lisp, Racket and Scala allow syntax extension that reaches much deeper than this, and some systems languages allow none at all. Aether sits in between on purpose. Flight and field software is reviewed line by line, often by people who did not write it, so the reader must always be able to tell ordinary code from generated code (the `#`), find out what was generated (`aether expand`), and trust that the compiler's guarantees still hold (rule 3). Within those limits, a library is free to make its domain read naturally.
:::
