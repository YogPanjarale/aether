# Functions

:::planned Partly available
`requires` and `ensures`, `@budget` on a function (it goes on the system), `@recursion` (any recursion is `E0503`) and register access, including `modify`, aren't built. The compiler accepts `uses io` only on JavaScript functions (`extern "js"`). Named arguments, methods, closures and function types are in the compiler.
:::

```aether
fn add(a: Int, b: Int) -> Int {
    a + b
}
```

Functions are declared with `fn`. Parameter types are always written; the return type follows `->` and is omitted when the function returns `()`. The last expression in the body is the result, and `return` exits early.

```aether
fn first_fault(codes: &[FaultCode]) -> Option<FaultCode> {
    for c in codes {
        if c.is_critical() { return Some(*c) }
    }
    None
}
```

## Named arguments

Any argument can be passed by name, which makes call sites read well when several parameters share a type:

```aether
fn configure_uart(baud: UInt32, data_bits: UInt8, stop_bits: UInt8) uses hw { ... }

configure_uart(115_200, data_bits: 8, stop_bits: 1)
```

Positional arguments must come before named ones. Names are checked, so renaming a parameter is a compile error at every call site that used the old name.

## Function signatures carry more than types

An Aether signature can state three things beyond parameter and return types. Each is covered in its own chapter, but you will see them from the start:

```aether
fn encode(frame: &Frame, out: &var [UInt8]) -> Result<Size, EncodeError>
    uses alloc(scratch), hw                          // effects
    requires out.len() >= Frame.WIRE_SIZE            // contract
{
    ...
}
```

- `uses` lists the function's [effects](../memory/effects.md): allocation, blocking, I/O, hardware access, awaiting and raising faults. A public function with no `uses` clause has none of these effects; a private function's are worked out from its body. Logging isn't counted, and neither are [runtime faults](errors.md#no-panics) such as overflow.
- `requires` and `ensures` state [contracts](../correctness/contracts.md).
- `@budget(stack = ...)` limits the function's worst-case stack usage, including everything it calls. See [Memory budgets](../memory/budgets.md).

## Methods

Methods are defined in an `extend` block for a type. The first parameter says how the method receives the value:

```aether
extend Frame {
    fn empty() -> Frame { ... }                    // associated function: Frame.empty()
    fn len(&self) -> Size { self.used }            // shared borrow
    fn clear(&var self) { self.used = 0 }          // exclusive borrow
    fn into_bytes(self) -> [UInt8; 256] { ... }    // takes ownership
}
```

Call them with a dot: `frame.len()`, `frame.clear()`. The compiler borrows the receiver as the method requires. See [Borrowing](../memory/borrowing.md).

## Closures

Closures are anonymous functions written with `|params| body`. They are used mostly with iterators and register updates:

```aether
let hot = readings.iter().filter(|r| r.temp > 60.0 degC).count()
adc.CR2.modify(|r| r.adon = true)
```

A closure never allocates. It captures variables by borrowing them, and it cannot outlive what it borrows. Closures that need to be stored, for example in a struct field, must capture nothing and coerce to a plain function type `fn(Int) -> Int`.

A function that takes any closure, capturing or not, takes `&fn(...)`:

```aether
fn each(xs: &[Reading], f: &fn(&Reading)) {
    for r in xs { f(r) }
}

var hot = 0
each(&readings, |r| { if r.temp > 60.0 degC { hot += 1 } })
```

The closure borrows `hot` exclusively while it's live, so `hot` can't be used elsewhere until the call ends.

## Recursion

Recursion is allowed, but the [resource analyzer](../memory/budgets.md) must be able to bound it. Direct recursion with a decreasing argument is accepted when annotated:

```aether
@recursion(max = 8)
fn walk(node: &Node, depth: UInt8) -> UInt32 { ... }
```

Unbounded recursion is rejected with `E0503`, because without a bound there is no worst-case stack size.
