# Control flow and functions

::: objectives
- use blocks, `if` and `match` as expressions, and know the newline rules;
- write `for` loops, and `while` loops with a bound, as real-time tasks require;
- write functions with named arguments and early returns;
- use `if let` and `let ... else` to take values out of options;
- explain why recursion is refused, and replace it with a loop.
:::

## Blocks and newlines

A block is a list of statements in braces. If its last statement is an expression, that's the block's value:

@run 03/blocks.ae

A newline ends a statement. That's convenient, and has one consequence to learn early. The parser ignores a newline only where a statement can't end: after a binary operator, `=`, `,`, `.`, `(`, `{` and a few others, inside `( )` and `[ ]`, and before `else`. An operator at the *start* of a line begins a new statement:

@pair 03/line-breaks.ae 03/line-breaks-ok.ae

On the left, `let c = a` ended at the newline, and `- b` became a statement of its own, a value nobody used. On the right, the line ends with `-`, so the expression continues. `E0206`, the unused-value error, exists to catch this kind of slip, and calls whose result you forgot:

@run 03/unused-value.ae

When you mean to throw a value away, say so with `let _ =`:

@run 03/let-underscore.ae

`;` may stand for a newline anywhere, as in `enum Light { Red; Amber; Green }`.

## if

`if` is an expression. Its branches give the value:

@run 03/if-expr.ae

The condition must be a `Bool`; there's no truthiness for numbers:

@run 03/if-not-bool.ae

When an `if` gives a value, both branches must have the same type:

@run 03/if-branch-types.ae

`{integer}` in the message is a literal whose exact integer type isn't settled yet.

## match

`match` compares a value against patterns, in order, and takes the first arm that fits. Patterns can be literals, ranges, alternatives with `|`, names with a guard (`c if c >= 500`), and `_`, which matches anything:

@run 03/match-ints.ae

A `match` must cover every value, or it's refused. The compiler doesn't count integer ranges, so a match on an integer always needs a `_` arm, even when the ranges between them cover every value:

@run 03/match-no-default.ae

On an enum, naming every variant is enough, and the error names the one you missed:

@run 03/match-enum.ae

## Loops

`for` walks over a range, an array, or a borrowed array. `0..5` excludes the end; `1..=9` includes it. `continue` skips to the next element and `break` leaves the loop:

@run 03/for-loops.ae

Iterating `&xs` gives a reference to each element, `&Int32`; `*x` reads the value.

### Real-time loops need a bound

A real-time task has a deadline, so the compiler needs to know that every loop in it ends. A `for` loop over a range or an array has a bound: its length. A `while` loop doesn't, unless you give it one. In a real-time task, `while` needs `bound N`, a constant limit on the number of iterations:

@run 03/while-bound.ae

The loop's value says why it ended: `true` if the condition became false, `false` if the bound stopped it. The Collatz sequence from 27 takes 111 steps, so with a bound of 100 the function reports that it didn't finish, instead of running for longer than anyone planned.

@fig while-bound How `while c bound N` ends, and the value it gives.

Without the bound, the error points at the call in the task, since that's where the problem matters, and names the loop:

@run 03/while-unbounded.ae

The check follows calls into functions, so a loop can't hide in a helper. `loop`, which only ends with `break`, is refused in a real-time task for the same reason, even when it obviously ends:

@run 03/loop-realtime.ae

The help mentions the usual fix: a periodic task already repeats, so a `loop` around the body isn't needed.

In a native program's `async` task (chapter 9), `loop` is allowed if each time round it waits, since other tasks run while it waits. `break value` gives the loop a value:

@pair 03/loop-native.ae 03/loop-native-busy.ae

On the right, without the wait, the loop would hold the event loop, and the compiler refuses it. (The output on the left is from the simulator, whose native programs run on simulated time.)

## Functions

A function has typed parameters and, after `->`, a result type. The last expression of its body is the result; `return` leaves early. Arguments can be named, in any order after the positional ones:

@run 03/functions.ae

A function with no `->` returns `()`, the empty value. A missing argument, or a name the function doesn't have, is `E0202`:

@run 03/fn-args.ae

### No recursion

Every task's stack must have a size known before the program runs, so the stack check can compare it with the budget (chapter 5). A function that calls itself has a stack whose depth depends on its input, so recursion is refused:

@run 03/recursion.ae

The compiler looks at the whole call graph, so mutual recursion is caught too, and the note shows the cycle:

@run 03/mutual.ae

@fig call-graph The call graph must have no cycles: that's what gives every task a stack bound.

Rewrite recursion as a loop. A `for` over a range has its bound built in:

@run 03/iterative.ae

@fig frames The stack of a task calling `factorial`: the task's frame, a return address and the callee's frame. `aether report memory` adds up the deepest path.

### Ranges and for loops

A `for` variable doesn't keep its range. In `for i in 0..10`, `i` is a plain `Int32` to the range check, even though every value is from 0 to 9:

@run 03/for-range-lost.ae

Convert with a check. `Digit.clamp(i)` never changes a value here, but it gives the compiler the proof it needs:

@run 03/for-range-clamp.ae

## Options: if let and let ... else

`if let` runs a block when a value matches a pattern. `let ... else` binds the pattern, or runs the `else` block, which must leave with `return`, `break`, `continue` or `raise`:

@run 03/let-else.ae

`let ... else` keeps the main path unindented: check, leave if it fails, carry on with the value.

## Common mistakes

::: mistake Starting a line with an operator
`let c = a` newline `- b` is two statements. End the first line with the operator instead.
:::

::: mistake A `while` or `loop` in a real-time task
Both are `E0504` in a real-time task, even inside a called function. Use `for`, or `while c bound N`.
:::

::: mistake Matching an integer without `_`
Ranges that cover every value still need `_ =>` in M1.
:::

::: mistake Recursion
`E0503`, direct or mutual. Use a bounded loop.
:::

## Summary

- Blocks, `if` and `match` are expressions. A newline ends a statement unless the line obviously continues.
- `match` must be exhaustive; integers need `_`.
- Real-time code loops with `for` or `while c bound N`; `loop` and plain `while` are for native async tasks that wait.
- No recursion: every stack has a bound.

## Exercises

1. Write `state_of(mv: UInt16) -> Str` that returns `"critical"` below 3300 mV, `"low"` below 3600, `"good"` up to 4200, and `"over"` above, using `match` with ranges.
2. Write Euclid's greatest common divisor with a bounded `while`, returning `None` if the bound is hit. Is a bound of 64 enough for any two `UInt32`s?
3. Write `digit_sum(n: UInt32) -> UInt32`. What bound does the loop need?
4. Write `first_over(xs: &[Int32], limit: Int32) -> Size?`, the index of the first element over `limit`, and use it with `let ... else`.

## Solutions

**1.**

@run 03/ex1-clamp-match.ae

**2.** Euclid's algorithm on two `UInt32`s takes at most 47 steps (the worst case is two consecutive Fibonacci numbers), so 64 is enough, and the `None` branch is never taken:

@run 03/ex2-gcd.ae

**3.** A `UInt32` has at most 10 decimal digits, so `bound 10` is exact. The loop's value doesn't matter here, so it's discarded with `let _ =`:

@run 03/ex3-sum-digits.ae

**4.**

@run 03/ex4-first.ae
