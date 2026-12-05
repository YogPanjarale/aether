# Sitting 16: methods, associated functions, and known intervals

Sittings 14 and 15 checked function bodies, enums and patterns, but left every method call unknown. This sitting checks them. (The split of sittings 14–19 is in `sessions/14-function-bodies.md`.)

**Goal:** every method call and associated function call outside task bodies is type-checked. Range types get the known intervals of SPEC 5.4.

**Done when:**

- **User methods (SPEC 3.7):**
  - `x.m(args)` finds `m` among the `extend` functions of `x`'s type, looking through `&`, `&var` and `Owned<T>`. `Type.f(args)` calls an associated function.
  - Arguments follow the rules for calls (positional, then named; `E0202`).
  - **Errors:**
    - an unknown method or function is `E0204`, listing what exists;
    - calling a method through the type, or an associated function on a value, is `E0204`, with help.
- **Receivers (SPEC 9.2):**
  - A `&var self` method needs a receiver that can be changed: a `var` binding, `owns` or `state`, a `&var` borrow, or `Owned<T>` reached through one of those. Otherwise it's `E0305`.
  - `&self` takes any receiver.
  - `self` takes the value; moves are checked in sitting 20.
- **Built-in methods:**
  - **Collections (Appendix A):**
    - `Vec.new()`;
    - `push`, which gives `Result<(), Full<T>>`;
    - `len`, which gives `Size range 0..=N`;
    - `get`, which gives `T?`;
    - `Ring.new()`, `push_overwrite` and `len`.
    - `Vec.new()` and `Ring.new()` need the type from context. Without it they're `E0201`, with help to write it on the binding.
  - **SimSat (Appendix B):**
    - `Adc.read`, `Uart.write`, `Pin.into_output`, and `OutputPin.set_high`, `set_low` and `toggle`, with the signatures in the appendix;
    - `Gpio`'s fields `pa0` … `pa15` and `pb0` … `pb15`.
  - **Numbers (SPEC 5.1, 5.3, 5.4):**
    - `Volt.from_counts(raw, full_scale:, bits:)`;
    - `q.value_in(unit)`, where `unit` is a unit symbol of the same quantity (otherwise `E0201`), giving `Float`;
    - `x.round()`, `x.floor()` and `x.ceil()` on floats, giving `Int`;
    - `T.try_from(x)` for integer and range types, giving `Result<T, RangeError>`;
    - `T.clamp(x)` for integer and range types, giving `T`.
  - **`RangeError`** is a prelude enum with one variant, `OutOfRange`, as the guide writes it.
  - **Services (SPEC 9.4):**
    - `clock.now()` gives `Instant`, and `fault_log.count()` gives `UInt16`;
    - `log.debug/info/warn/error` take one string literal. Checking the names inside the format string comes with task bodies in sitting 17.
- **Module functions:** `sensors.read(&var adc)` is checked like a call.
- **Known intervals (SPEC 5.4):**
  - `+`, `-`, `*`, `/` and `%` of integers combine their operands' intervals, within the result type's range;
  - `as` keeps its source's interval;
  - `len()` is `0..=N` through its range type.
  - So `n % 19` fits `UInt8 range 0..19`, and `window.len() as UInt8` is allowed.
- **Still not checked:**
  - task bodies, `owns`, `state`, channels and pools, `raise` and `or_raise`, and `log` format names (sitting 17);
  - `get` needing a `Copy` element, and `==` needing `@derive(Eq)` (sitting 18).
- **Tests:**
  - unit tests per rule;
  - a UI test;
  - the demo's functions check fully, with no unknown types left outside task bodies.

## Done

**Built:**

- **`aether_types/src/check/method.rs`:** method calls and associated functions.
  - A call `a.b(...)` is a module function, a service (`log`, `clock`, `fault_log`), `Vec.new()`/`Ring.new()`, a function of a named type (`Counter.new()`, `Volt.from_counts`, `Ch.try_from`, enum variants), or a method of a value, in that order.
  - Values are looked through `&`, `&var` and `Owned<T>` to find the method.
  - Built-in methods are a small table (`builtin_method`), so adding one is one line.
- **`Ty::Std`:** the prelude enums `RangeError` (`OutOfRange`) and `EncodeError` (`Range`, `BufferTooSmall`). They can be written in signatures and matched like other enums.
- **Resolver:** the argument of `value_in` is left unresolved when it's a unit symbol, so `v.value_in(mV)` no longer fails name lookup.
- **Known intervals:** `interval` now follows arithmetic (`+ - * / %`) and casts, within the result type's range; `len()` is `Size range 0..=N` by its type.

**Rules implemented:** everything listed in the brief.

- **User methods:**
  - arguments as for calls;
  - `E0204` for an unknown method or function, listing the ones that exist, and for a method called through its type or an associated function called on a value, with help;
  - `E0114` for a private `extend` function called from another module.
- **Receivers:** a `&var self` method needs a receiver that can change (`E0305`), with the same messages and help as assignment; through `&` the help is to borrow with `&var`.
- **Built-ins:**
  - `Vec.new()`, `push`, `len`, `get`; `Ring.new()`, `push_overwrite`, `len`. `new()` without a known type is `E0201`, with help.
  - `Adc.read`, `Uart.write`, `Pin.into_output`, `OutputPin.set_high/set_low/toggle`, and `Gpio`'s pins (`E0204` for others, with the list).
  - `hk.encode(&var buf)`.
  - `Volt.from_counts`, `value_in`, `round`/`floor`/`ceil`, `try_from`, `clamp`.
  - `log.debug/info/warn/error` with one string literal (`E0202` otherwise), `clock.now()`, `fault_log.count()`.
- **Constants through a type:** `Counter.n` that isn't a variant or packet size is `E0204`, with help to call it if it's meant as a function.

**Decisions:**

- **Recorded in SPEC:**
  - **5.1:** `T.clamp(x)` and `RangeError`.
  - **5.3:** the argument of `value_in` is a unit symbol.
  - **5.4:** how arithmetic and casts give intervals.
  - **3.10:** `EncodeError` is in the prelude.
  - **14:** `E0204` and `E0114` descriptions cover functions.
- **Receivers that can change** include `owns` and `state` names (SPEC 9.3), as for assignment.
- **`try_from` and `clamp`** take any integer type; a bare literal defaults to `Int`.
- **Not done:** an interval doesn't follow a local binding (`let b = a + 1` then `b`): the binding has its type's interval. SPEC 5.4 doesn't ask for it.

**Tests:**

- **`aether_types/tests/check.rs`:** seven new tests: user methods, methods from other modules, collections, SimSat peripherals, number functions, services and packets, known intervals. `not_yet_checked_parts_stay_quiet` was removed, since everything in it is now checked.
- **New UI test:** `tests/ui/types/methods.ae`.
- **Re-recorded:** `types/ok-signatures.stdout` (`let raw` is now `UInt16`), and the E0001 note in `check/not-implemented.stderr` and `lex/all-literals.stderr`.
- **Demo and guide:**
  - Every binding in the demo's functions has its type; the demo has no errors.
  - All 190 guide code blocks ran without panics, with no new type errors.

**Different from the brief:** none.

**Left for later:**

- **Sitting 17:** task bodies, `owns`, `state`, channels and pools (`send`, `take`, `drain`), `SimSat.take()`, board fields, `raise`, `or_raise`, and the names in `log` format strings.
- **Sitting 18:** `get` needing a `Copy` element, and `==` needing `@derive(Eq)`.

**Time:** one sitting.
