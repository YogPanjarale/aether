# Operators, literals and derives

A language for robots, spacecraft and the web has to fit many domains. Vector maths should read like maths, a URL like a URL, and a JSON encoder should not have to be written by hand for every type. Aether lets libraries shape how code reads, in layers that go from least to most powerful:

:::planned Mostly not built
Today's compiler has built-in derives only: `Copy`, `Eq`, `Hash`, `Debug` and `Default`. Operator traits, tagged literals (`E0190`), the other derives, `@derivable` and compile-time reflection aren't in the compiler. Byte strings, `b"GET\r\n"`, are (`SPEC.md` 2.5).
:::

| Mechanism | What it changes | Chapter |
| --- | --- | --- |
| Operator traits | What `+`, `*`, `==`, `a[i]` mean for your types | This page |
| Tagged literals | New literal forms such as `ip"10.0.0.7"`, checked at compile time | This page |
| Derives | Code generated from a type's fields, such as `@derive(Json)` | This page |
| Macros | New syntax inside a `#name { ... }` block | [Macros](macros.md) |
| Runtime services | The clock, log sink, network stack and more beneath the language | [Layers and runtimes](runtimes.md) |

One rule holds for all of them: **every extension becomes ordinary Aether before it is checked.** Ownership, effects, budgets and timing analysis see the result, so no library can extend its way around them. Use the least powerful mechanism that does the job; it will be the easiest for the next reader.

## Operator traits

Operators are methods of standard traits, so any type can support them:

```aether
@derive(Copy, Debug, Eq)
pub struct Vec3 { pub x: Float32, pub y: Float32, pub z: Float32 }

impl Add for Vec3 {
    type Output = Vec3
    fn add(self, rhs: Vec3) -> Vec3 { Vec3 { x: self.x + rhs.x, y: self.y + rhs.y, z: self.z + rhs.z } }
}

impl Mul<Float32> for Vec3 {
    type Output = Vec3
    fn mul(self, k: Float32) -> Vec3 { Vec3 { x: self.x * k, y: self.y * k, z: self.z * k } }
}

let next = pos + vel * dt.value_in(s)
```

| Trait | Operator | Trait | Operator |
| --- | --- | --- | --- |
| `Add`, `Sub` | `a + b`, `a - b` | `Neg` | `-a` |
| `Mul`, `Div`, `Rem` | `a * b`, `a / b`, `a % b` | `Eq` | `==`, `!=` |
| `BitAnd`, `BitOr`, `BitXor` | `a & b`, `a \| b`, `a ^ b` | `Ord` | `<`, `<=`, `>`, `>=` |
| `Shl`, `Shr` | `a << b`, `a >> b` | `Index`, `IndexVar` | `a[i]` read, `a[i] = v` |
| `AddAssign`, … | `a += b`, … | | |

Operator traits declare no effects, and an implementation [may never use more effects than its trait](../basics/traits-and-generics.md#traits). So operators are always pure: `a + b` can never allocate, block, raise or touch hardware, whatever the types. That keeps the first design principle, *nothing hidden*, true even for user-defined operators.

You cannot invent new operator symbols. A reader who sees `<=>` or `|>` in Aether code knows it is not Aether.

## Tagged literals

A **tagged literal** is a string literal with a prefix: `ip"10.0.0.7"`, `url"https://ops.example.com"`, `topic"fleet/{sat: UInt16}/hk"`. The prefix names a type, and the compiler parses the text at compile time by calling that type's `const fn`. A malformed literal is a build error, and the program receives an already-parsed value.

| Literal | Type | Example |
| --- | --- | --- |
| `ip"..."` | `IpAddr`, `SocketAddr` or `IpNet`, by form | `ip"10.0.0.7"`, `ip"10.0.0.2:7000"`, `ip"10.0.0.0/24"` |
| `url"..."` | `Url<N>` | `url"https://ops.example.com/passes?station={id}"` |
| `topic"..."` | `mqtt.Topic` or `mqtt.Filter` | `topic"fleet/{sat: UInt16}/hk"` |
| `hex"..."` | `[UInt8; N]` | `hex"DEAD BEEF 0102"` |
| `mac"..."` | `MacAddr` | `mac"02:00:5e:10:00:01"` |
| `uuid"..."` | `Uuid` | `uuid"6f1c0b52-6a0e-4c43-9d1f-0b8c1f6f2a11"` |

```diag
error[E1301]: invalid `ip` literal
  --> src/net_config.ae:3:22
   |
 3 | const GATEWAY = ip"10.0.0.256"
   |                    ^^^^^^^^^^^^ `256` is out of range for an IPv4 octet (0–255)
```

### Defining a literal

A type becomes a literal by implementing `Literal` and choosing a prefix:

```aether
@literal(prefix = "mac")
impl Literal for MacAddr {
    const fn parse(text: Str) -> Result<MacAddr, LiteralError> {
        var bytes = [0 as UInt8; 6]
        var parts = text.split(':')
        for i in 0..6 {
            let part = parts.next().ok_or(LiteralError.new("expected six groups"))?
            bytes[i] = UInt8.parse_hex(part).ok_or(LiteralError.at(part, "not a hex byte"))?
        }
        if parts.next().is_some() { return Err(LiteralError.new("more than six groups")) }
        Ok(MacAddr(bytes))
    }
}
```

Because `parse` is a `const fn`, it follows the [compile-time rules](../correctness/comptime.md): it is pure and step-limited, so literals cannot read files or make builds non-reproducible.

### Interpolation

A literal type may also accept `{expr}` holes, as `url` and `topic` do. Its `TemplateLiteral` implementation receives the fixed parts of the text and the *types* of the holes at compile time. It validates the template once, and works out the largest value the template can produce. For `url"https://ops.example.com/passes?station={id}"` with `id: UInt32`, that is the template plus ten digits, so the URL is built in a fixed buffer of exactly that size. The holes are percent-encoded or otherwise escaped by the literal's own rules, which is why string-building cannot be used to inject a second query parameter or a `/../` into a URL.

## Derives

`@derive(...)` generates trait implementations from a type's definition:

| Derive | Generates |
| --- | --- |
| `Copy`, `Eq`, `Ord`, `Default`, `Debug` | The standard traits |
| `Json`, `Cbor` | Encoders and decoders, bounded by field capacities |
| `Js` | Conversion to and from JavaScript objects, for [WebAssembly](../networking/webassembly.md) |
| `Encode`, `Decode` | Byte encodings; usually generated by [`packet`](../hardware/packets.md) instead |

### Writing your own derives

A derive in Aether is not a separate code generator. It is a trait whose default methods use **compile-time reflection** to work over a type's fields, an approach taken from Zig. Mark the trait `@derivable`:

```aether
@derivable
pub trait Describe {
    fn describe(&self, out: &var String<256>) -> Result<(), Full> {
        out.push_str(Self.NAME)?
        comptime for f in Self.fields() {
            out.push_str(" ")?
            out.push_str(f.name)?
            out.push_str("=")?
            f.get(self).describe(out)?
        }
        Ok(())
    }
}

@derive(Describe)
struct Reading { temp: Celsius, battery: Volt }
```

`comptime for` is unrolled during compilation, so `Reading.describe` compiles to exactly the code you would have written by hand, with no runtime reflection or field table. The compiler checks the derived code like any other code: if `Celsius` did not implement `Describe`, the error names the field.

Reflection is available only at compile time, where it covers `Self.NAME`, `Self.fields()` with each field's name, type and attributes, and `Self.variants()` for enums. Field attributes are how derives take options: `@json(rename = "maxElevation")` is read by the `Json` derive through `f.attribute(json.rename)`.

:::design Why derives are traits
Rust's derive macros are separate programs that generate source text; Zig's `comptime` reflection writes the generic code once and specialises it. Aether takes Zig's route for derives because the result is type-checked as a single generic definition, and its errors point at real fields rather than at generated text. When a derive cannot be expressed this way, a [macro](macros.md) can generate the implementation instead.
:::
