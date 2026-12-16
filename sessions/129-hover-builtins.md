# Sitting 129: hover for built-ins, fields and keywords

The owner tried sitting 128's hover: "it works on hover but only for defined functions and stuff". Built-in methods, fields, keywords and built-in types gave nothing, or just a type.

## Done

- **Built-in methods:** the checker's table of built-in methods moved into a public `aether_types::check::Builtins { types, res }`, which the checker and `aether query` share. Its `signature` writes one as it would be declared, such as `fn push(&var self, x: Int32) -> Result<(), Full<Int32>>`, and the hover adds the receiver's type.
- **Fields:** `p.a` and `Flat { x: ... }` show the declared type (with the type's arguments), the struct, and the field's `///` lines. Those count only when the field starts its own line, so a one-line struct doesn't lend it the struct's docs. Go to definition jumps to the field.
- **Keywords:** keywords and words that are keywords only in their place (`every`, `deadline`, `priority`, `min_interval`) get one line on what they do. Built-in types and services (`Vec`, `HashMap`, `Slot`, `log`, `clock`, ...) get one too. The lines were checked against the SPEC (`Int` is `Int32`, a higher priority number runs first).
- **How it finds them:** `query.rs` walks the AST for a method call, field or struct-literal field whose name is under the cursor, and the lexer for a keyword.
- **Tests:** two more in `compiler/aether/tests/query.rs`, for fields (with and without docs), a struct-literal field, `push` on a `Vec`, `every`, `priority`, `Vec`, `log` and going to a field.
- **Docs:** SPEC 12.5, the extension's README and the PLAN check-in. The extension itself is unchanged: the compiler does the work, so the rebuilt `aether` is all that's needed.

## Not done

- **Associated functions of built-in types** (`UInt8.clamp`, `Vec.new`): these show the result's type.
- **Completion,** which is next.
