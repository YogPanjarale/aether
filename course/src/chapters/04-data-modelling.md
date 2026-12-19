# Data modelling

::: objectives
- define structs and enums, add methods with `extend`, and derive `Copy`, `Eq`, `Debug` and `Default`;
- know how structs and enums are laid out in memory;
- return errors with `Result` and pass them on with `?`;
- write generic functions and types, with bounds;
- define traits, implement them, and choose between static dispatch, `&dyn` and `Slot`;
- use closures and iterator chains;
- split a program into modules.
:::

## Structs

A struct groups named fields. Fields are separated by newlines (or `;`). `@derive(Debug)` lets `{r:?}` print the whole struct, and `@derive(Copy)` makes it copy instead of moving (chapter 5):

@run 04/struct.ae

`{r.temp}` prints one field: a placeholder can be a field path. When a local has the same name as a field, the struct literal can say just the name, and a struct pattern takes fields out, with `..` for the rest:

@run 04/struct-shorthand.ae

Every field must be given:

@run 04/struct-missing.ae

Without `@derive(Debug)`, the debug placeholder is refused, and the help says what to add:

@run 04/no-debug.ae

## Methods

`extend Type { ... }` adds functions to a type. A function whose first parameter is `self`, `&self` or `&var self` is a *method*, called as `c.bump()`. One without is an *associated function*, called as `Counter.new(2)`:

@run 04/methods.ae

`&self` borrows the value to read it; `&var self` borrows it to change it; `self` takes it. A `&var self` method needs a value that can change:

@run 04/method-on-let.ae

## Enums

An enum is one of several variants, each of which may carry values. `match` takes them apart. Where the type is known, `.Reset` is short for `Command.Reset`:

@run 04/enums.ae

For wire formats, `@repr(UInt8)` fixes the type and values of the tag. Variants without a value count up from the one before, so here `Nominal` is 2 and `Off` is 11:

@run 04/repr.ae

### Derives

`@derive` can give a type `Copy`, `Eq`, `Debug`, `Hash` (for map keys) and `Default`. `==` needs `Eq`:

@run 04/derive-eq.ae

`Default` gives each field its default: zero for numbers and quantities, `false`, `None`, an empty collection. `T.default()` works in generic code too:

@run 04/derive-default.ae

A derive must be true of every field. A pin can't be copied, so a struct holding one can't be `Copy`:

@run 04/derive-copy-bad.ae

## How values are laid out

Struct fields stay in the order you write them, each at its natural alignment, with padding where needed. The compiler doesn't reorder them. An enum is a tag followed by the largest payload, at that payload's alignment. You can see the sizes in the memory report: a channel with room for one value takes the value's size plus 16 bytes.

@run 04/sizes.ae

Subtract 16 from each: `UInt8` is 1 byte, `Mixed` 12, `Sorted` 8, `UInt32?` 8, `Cmd` 16, `Duration` 8, `Volt` 4, and the tuple `(UInt8, UInt64)` 16.

@fig struct-layout `Mixed` and `Sorted` hold the same fields; the order decides the padding. Sizes from `sizes.ae`.

@fig enum-layout `Cmd` is a one-byte tag, padding to 8, then room for its largest payload, a `Float64`. Every variant takes the same 16 bytes.

## Results and ?

`Result<T, E>` is `Ok(value)` or `Err(error)`. `?` after a result gives the value if it's `Ok`, and returns the `Err` from the function if not:

@run 04/results.ae

`?` works on options too, in a function that returns an option:

@run 04/question-option.ae

`?` never converts one error type into another. The function's error type must be the same:

@run 04/question-mismatch.ae

## Generics

A generic function has type parameters in angle brackets. Each call decides them, from the arguments or from the type wanted:

@run 04/generic-fn.ae

An unbounded type parameter promises nothing: no comparison, no arithmetic, no copying. A *bound* asks for what the body uses. The built-in bounds are `Copy`, `Eq`, `Debug`, `Hash`, `Ord`, `Numeric` and `Default`:

@pair 04/generic-unbounded.ae 04/generic-bound.ae

`largest` works for `Int32`s and for `Volt`s: quantities are `Ord`. Structs and enums can be generic too, and `extend` can add methods to them:

@run 04/generic-types.ae

A *constant parameter* makes a number part of the type, such as an array's length:

@run 04/const-param.ae

The compiler builds a separate copy of a generic function for each set of arguments it's used with, so a generic call costs the same as any other.

## Traits

A trait names methods that several types can provide. `impl Trait for Type` provides them. A method with a body in the trait is a default, which an `impl` may replace:

@run 04/traits.ae

An `impl` must give every method that has no default:

@run 04/trait-missing.ae

### Static dispatch: bounds

A bound can name your own trait. `total` works for any slice of a type that implements `Shape`, and each copy calls that type's method directly:

@run 04/trait-bound.ae

A type without the `impl` is refused at the call:

@run 04/trait-bound-fail.ae

### Dynamic dispatch: &dyn

`&dyn Shape` is a borrow of a value of *any* type that implements `Shape`. One copy of `describe` serves all of them; the method is looked up at run time in a table built for each type:

@run 04/dyn.ae

@fig dispatch A bound makes one copy per type; `&dyn` is the value's address plus its type's table of methods.

### Slots: owning a trait object without a heap

A `&dyn` borrows. To *own* values of different types behind one trait, on a target with no heap, use `Slot<dyn Trait, N>`: a vtable address and N bytes in place. An array of slots can hold different sensors:

@run 04/slots.ae

A value bigger than the slot is refused, with the sizes:

@run 04/slot-too-small.ae

@fig slot A `Slot<dyn Sensor, 16>` is 24 bytes: the type's table and up to 16 bytes of value.

`Box<dyn Trait>` owns a trait object on a heap; chapter 5 covers heaps.

## Closures

`|x| x + k` is a closure. A closure that uses variables from around it borrows them, and its type is `&fn(Int32) -> Int32`. One that uses nothing from around it is a plain `fn(Int32) -> Int32`, the same type as a named function:

@run 04/closures.ae

Since a capturing closure borrows, it can't outlive what it borrows. Returning one is refused:

@run 04/closure-return.ae

## Iterators

An iterator chain has a source (`xs.iter()` or a range in parentheses), adapters (`map`, `filter`, `take_while`, `take`, `skip`, `enumerate`) and a consumer at the end (`count`, `sum`, `min`, `max`, `any`, `all`, `find`, `position`, `fold`, `for_each`, `collect_bounded`), or a `for` loop:

@run 04/iterators.ae

The compiler turns a chain into one loop, with no iterator values in between, bounded by its source. `fold` carries a running value. Here it adds temperature differences, since absolute temperatures can't be added:

@run 04/iterator-fold.ae

(The debug form of the `Celsius` inside the option prints the number without its unit.) `collect_bounded` gathers into a `Vec` of fixed capacity, and gives an error with the first element that didn't fit:

@run 04/collect.ae

`SPEC.md` describes the error as `Err(Full(x))`; its debug form prints the element alone, `Err(30)`.

An iterator lives only in its chain. It can't be kept in a variable:

@run 04/iterator-let.ae

::: planned Iterator features not in 0.0.1
`collect()` without a bound, `zip`, `chain`, `rev`, `flat_map`, mutable iteration and user-defined iterators aren't implemented yet.
:::

## Modules

Each file is a module. `import units` loads `units.ae` from beside the importing file; `units.to_fahrenheit` then names an item in it, and `import units.{BOILING}` brings items in by name. Only `pub` items can be used from other modules:

@code 04/modules/units.ae

@run 04/modules/main.ae

@run 04/private/main.ae

Projects (chapter 1) find modules under `src/`, and can depend on other projects through `[dependencies]` in `aether.toml`. Chapter 9's ground station imports the satellite's packet definitions that way.

## Common mistakes

::: mistake Forgetting a derive
`{x:?}` needs `Debug`, `==` needs `Eq`, and a value used twice needs `Copy`. The help names the derive to add.
:::

::: mistake Expecting `?` to convert errors
Each `?` needs the same error type as the function. Match on the inner result and return your own error.
:::

::: mistake Keeping an iterator
`let evens = xs.iter().filter(...)` is `E0190`. Finish the chain where it starts.
:::

::: mistake Returning a capturing closure
A closure that uses a local borrows it and can't be returned. Return a `fn` that captures nothing, or pass the closure down instead of up.
:::

## Summary

- Structs keep their field order; enums are a tag and the largest payload. The memory report shows real sizes.
- `Result` and `?` pass errors up without converting them.
- Generic code is built once per type; bounds say what it may do with a type.
- Traits give shared behaviour: bounds for static calls, `&dyn` and `Slot` for choosing at run time.
- Closures borrow what they use; iterator chains become plain loops.

## Exercises

1. Write a `Vec2` struct with `new`, `plus` and `length` (`sqrt` is a method on floats). Print the length of (3, 0) + (0, 4).
2. Write an enum `Shape` with `Square`, `Rect` and `Circle` variants carrying `Float32`s, and a function giving the area with `match`.
3. Write a trait `Sensor` with a required `raw` and a default `scaled` (ten times `raw`), two types implementing it (one replacing the default), and a generic `sum_scaled<T: Sensor>`.
4. Given readings `[812, 1020, 990, 1500, 640, 1210]`, use iterator chains to count those over 1000, sum them, and find the index of the first.

## Solutions

**1.**

@run 04/ex1-vec2.ae

**2.**

@run 04/ex2-shapes.ae

**3.** `Offset` replaces the default: `(1 + 5) * 10` is 60.

@run 04/ex3-sensors.ae

**4.**

@run 04/ex4-chain.ae
