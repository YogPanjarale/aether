# Diagnostic codes

Every code below was produced by a program in the course's `examples/` folder, run with compiler 0.0.1. The table gives the code, what it means, and a program that triggers it. Codes first met in this appendix are shown in full after the table. `aether explain <code>` prints the compiler's own explanation of any of them.

| Code | Meaning | Example |
| --- | --- | --- |
| `E0101` | Syntax error | `02/chained.ae`, `02/tuple-field.ae`, `07/header-struct.ae` |
| `E0102` | Invalid literal: too large, bad escape, unknown unit | `02/literal-too-big.ae`, `01/two-errors-fixed.ae` |
| `E0103` | Unterminated string or character | `b/e0103.ae` |
| `E0110` | A module not available in this profile | `10/web-board.ae` |
| `E0111` | Unresolved name | `01/typo.ae`, `06/unknown-effect.ae` |
| `E0112` | Unresolved import or module | `b/e0112.ae` |
| `E0113` | Duplicate definition | `b/e0113.ae` |
| `E0114` | Private item | `04/private/main.ae` |
| `E0115` | Attribute misplaced, repeated or missing | `01/no-profile.ae` |
| `E0116` | A constant or alias refers to itself | `b/e0116.ae` |
| `E0130` | `comptime assert` failed | `02/comptime-fail.ae` |
| `E0131` | Not a constant expression | `b/e0131.ae` |
| `E0190` | Not supported yet | `01/placeholder.ae`, `02/unnamed-dimension.ae`, `04/iterator-let.ae`, `05/return-borrow.ae`, `09/async-realtime.ae` |
| `E0201` | Mismatched types | `02/mixed-ints.ae`, `03/if-not-bool.ae`, `04/no-debug.ae` and many more |
| `E0202` | Wrong arguments or fields | `03/fn-args.ae`, `04/struct-missing.ae` |
| `E0203` | Dimension mismatch; a packet field's scale or wire type | `01/units.ae`, `02/temps-add.ae`, `08/packet-units.ae`, `08/packet-no-per.ae`, `08/packet-bool.ae` |
| `E0204` | No such field, variant or method | `b/e0204.ae` |
| `E0205` | Invalid `as` conversion | `02/narrow.ae`, `02/float-cast.ae`, `02/char-narrow.ae` |
| `E0206` | Unused value | `03/unused-value.ae`, `03/line-breaks.ae`, `07/reject-unused.ae` |
| `E0207` | `match` not exhaustive | `03/match-enum.ae`, `03/match-no-default.ae` |
| `E0208` | `.await` outside async code | `09/await-outside.ae` |
| `E0209` | An async call not awaited | `09/async-not-awaited.ae` |
| `E0210` | An async function awaits itself | `09/async-recursion.ae` |
| `E0211` | An `impl` that doesn't match its trait | `04/trait-missing.ae` |
| `E0212` | A type argument without a needed trait | `04/trait-bound-fail.ae` |
| `E0213` | A spawned call that returns a value | `09/spawn-value.ae` |
| `E0301` | Use of a moved value | `05/move.ae`, `05/move-loop.ae`, `05/partial-move.ae` |
| `E0302` | Borrow conflict | `05/borrow-conflict.ae`, `05/borrow-two-var.ae` |
| `E0304` | A derive a field doesn't support | `04/derive-copy-bad.ae` |
| `E0305` | Assignment through an immutable binding | `02/let-assign.ae`, `04/method-on-let.ae` |
| `E0306` | Moving out of a task's state, a borrow or a box | `07/owns-state-move.ae` |
| `E0401` | Undeclared effects on a public function | `06/effects.ae`, `06/block-loop.ae`, `05/undeclared-alloc.ae` |
| `E0402` | Unbounded blocking in a real-time task | `06/blocking-task.ae` |
| `E0403` | Something the profile can't have: a heap in `realtime`, blocking or `hw` in a page | `05/heap-realtime.ae` |
| `E0405` | Allocation in a task with a deadline | `05/alloc-deadline.ae` |
| `E0406` | Real-time clauses on an async task or in a page | `09/async-priority.ae`, `10/web-priority.ae` |
| `E0407` | A misused executor or channel between cores | `09/executor-channel.ae`, `09/percore-text.ae` |
| `E0501` | Stack over budget (found when building) | `05/stack-budget.ae` |
| `E0502` | Pool memory over budget | `05/budget.ae` |
| `E0503` | Recursion | `03/recursion.ae`, `03/mutual.ae` |
| `E0504` | A loop without a bound where one is needed | `03/while-unbounded.ae`, `03/loop-realtime.ae`, `10/web-loop.ae` |
| `E0505` | Static memory over budget | `b/e0505.ae` |
| `E0506` | A value too big for its `Slot` | `04/slot-too-small.ae` |
| `E0507` | A page over its download budget | `b/e0507.cmds` |
| `E0601` | A channel endpoint used by two tasks | `07/two-receivers.ae` |
| `E0602` | Wrong message type for a channel | `07/wrong-message.ae` |
| `E0603` | A deadline the schedule can't meet | `07/deadline-miss.ae`, `07/overload.ae` |
| `E0604` | `take()` outside the task the channel releases | `07/take-outside.ae` |
| `E0605` | Deadline longer than the period | `07/deadline-past-period.ae` |
| `E0702` | A peripheral owned twice | `08/owned-twice.ae`, `08/owned-parent.ae` |
| `E0703` | Malformed device declaration | `08/device-bad.ae`, `08/device-access.ae` |
| `E0704` | `board` misplaced | `08/board-not-first.ae` |
| `E0801` | A constant index past the end of an array constant | `b/e0801.ae` |
| `E0802` | A value that might be outside its range type | `02/range-reject.ae`, `03/for-range-lost.ae` |
| `E0901` | A fault with no handler | `06/no-handler.ae` |
| `E1201` | A type that can't cross to JavaScript | `10/js-quantity.ae` |
| `E1202` | JavaScript or `web.dom` outside a page | `10/js-realtime.ae`, `10/dom-realtime.ae` |
| `E1203` | Native-only features in another profile | `09/par-realtime.ae` |
| `E1501` | A value that isn't `Share` used from `par` threads | `09/par-channel.ae` |
| `E1502` | A value changed from several threads at once | `09/par-race.ae`, `09/scope-race.ae` |
| `E1505` | A `Pending` write where a `Durable` one is needed | `06/not-durable.ae` |
| `E1506` | Leaving a `par` body | `b/e1506.ae` |
| `E1507` | Waiting, blocking or allocating in a `par` body | `09/par-await.ae` |

`SPEC.md` also lists `E0001`, an internal code no longer emitted; `aether explain` doesn't know it.

## Codes first shown here

An unterminated string. The parser carries on, so the errors after the first are consequences of it:

@run b/e0103.ae

A module that doesn't exist:

@run b/e0112.ae

Two items with one name:

@run b/e0113.ae

Constants defined through each other:

@run b/e0116.ae

A function call in a constant:

@run b/e0131.ae

A field the struct doesn't have:

@run b/e0204.ae

Static memory over its budget: one channel of 64 `UInt32`s takes 64 × 4 + 16 = 272 bytes.

@run b/e0505.ae

A page over its download budget. The budget is in the project's `aether.toml`, and only release builds are checked:

@code b/e0507/aether.toml

@code b/e0507.cmds
@out b/e0507

A constant index past the end:

@run b/e0801.ae

`return` inside `par`:

@run b/e1506.ae

`aether explain` describes each code. `E0001` is no longer used, so it has no explanation:

@code b/explain.cmds
@out b/explain

## Issues found while writing this course

Six places where the compiler didn't match `SPEC.md` were found while this course was written, and have since been fixed in the compiler. The course now teaches the fixed behaviour:

| # | Was | Now | Example |
| --- | --- | --- | --- |
| 1 | `let x: Int8 = -128` faulted when run | the minimum of each signed type is a valid literal | `02/int-min.ae` |
| 2 | `{s:?}` on a slice printed `()` | it prints the elements, `[3, 5]`, or `[]` | `02/slice-debug.ae` |
| 3 | `{c:?}` on a `Char` printed `A` | it prints `'A'`, as `SPEC.md` 9.4 says | `02/chars.ae` |
| 4 | `E0703` was never reported | layout and access mistakes with literal offsets and bits are `E0703` | `08/device-bad.ae` |
| 5 | a packet scale in the wrong unit passed | it's `E0203`, and so is a quantity field with no `per` | `08/packet-units.ae` |
| 6 | a `Bool` packet field with no `as` stopped the build with an internal error | it's `E0203` at `check` | `08/packet-bool.ae` |

Two smaller differences: the debug form of `collect_bounded`'s error prints `Err(30)` where `SPEC.md` names the value `Err(Full(x))` (`04/collect.ae`), and `report size` names a single-file program's module `main.wasm` whatever the file is called (`10/size.ae`).
