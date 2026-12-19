# Ownership and memory

::: objectives
- tell `Copy` types from types that move, and read `E0301`;
- borrow with `&` and `&var`, and work with M1's lexical borrows;
- use pools and `Owned<T>`, and the fixed-capacity `Vec` and `Ring`;
- set memory budgets, and read the memory report;
- use heaps, `List`, `Text`, `HashMap` and `Box` in native programs and web pages, and know where they're refused.
:::

Aether has no garbage collector, and a real-time program has no heap. Every value has one owner, and its memory is known: on a task's stack, in static memory, in a pool slot, or (outside real-time programs) in a heap with a limit. This chapter shows how values move between owners, how borrowing lends them, and how the compiler adds up the memory.

## Copy and move

A type that derives `Copy` is copied by assignment, so both names stay usable:

@run 05/copy.ae

A type that isn't `Copy` *moves*: assignment hands the value to the new name, and the old name can't be used again:

@run 05/move.ae

@fig move-copy A copy leaves two values; a move leaves one, under its new name.

Why not copy everything? Some values own something: a pool slot, a heap buffer, a pin. Copying them would make two owners of one thing. Plain data can be `Copy`; things that own can't (chapter 4 showed a struct with a pin refused as `Copy`).

Passing a value to a function moves it too:

@run 05/move-call.ae

A move inside a loop is caught on the second time round:

@run 05/move-loop.ae

Moving one field moves only that field. The other fields stay usable, but the whole value doesn't:

@run 05/partial-move.ae

## Borrowing

A *borrow* lends a value without moving it. `&x` lends it to read; `&var x` lends it to change. The owner keeps it:

@run 05/borrow.ae

The rule: at any moment, a value has either one `&var` borrow, or any number of `&` borrows, never both. While it's borrowed, it can't be assigned or moved.

In M1, borrows are *lexical*: a borrow bound with `let` lasts until the end of its block, not until its last use. A borrow passed as an argument lasts for the call.

@run 05/borrow-conflict.ae

@fig borrow-lexical A borrow bound with `let` lives to the end of its block, so the assignment inside it conflicts.

The fix the help suggests is an inner block. Exercise 1 does it.

Borrows of different fields don't conflict. Borrows of different elements of one array do, since the compiler doesn't follow indices:

@pair 05/borrow-fields.ae 05/borrow-two-var.ae

A function can't return a borrow in M1. It has to return a value, or write its result through a `&var` parameter:

@run 05/return-borrow.ae

## Fixed-capacity collections

`Vec<T, N>` and `Ring<T, N>` hold up to `N` elements, inline, with no heap. `Vec.push` refuses when full and gives the value back in `Err(Full(x))`; `Ring.push_overwrite` drops the oldest:

@run 05/vec-ring.ae

## Pools

A *pool* is a system item with a fixed number of slots. `take(value)` moves a value into a free slot and gives an `Owned<T>`, a handle that owns the slot, or `None` when every slot is in use:

@run 05/pools.ae

When the `Owned<T>` is dropped, at the end of its scope, the slot is free again. A pool of two can serve any number of values, two at a time:

@run 05/pools-drop.ae

@fig pool A pool's slots, the bitmap that records which are free, and the handles that own them.

An `Owned<T>` is 8 bytes, so moving one through a channel moves a handle, not the value. Chapter 8's onboard computer passes telemetry frames from task to task that way.

## Memory budgets

A system can declare budgets for three kinds of memory: `@budget(stack = ..., pool = ..., static = ...)`. The compiler adds up what the program uses and refuses a program over budget:

@run 05/budget.ae

64 frames of 260 bytes is 16.3 KiB, over 16 KiB. With 32, the report shows what's used, against each budget:

@run 05/budget-ok.ae

Reading the report:

- **stack:** each task's deepest call path, from the frames LLVM builds in the debug build. The runtime's own frames aren't counted.
- **pools:** slots × slot size, plus a bitmap of 8 bytes per 64 slots.
- **static:** each channel's buffer (capacity × size + 16 bytes), each task's `state`, and async frames (chapter 9).

@fig memory-regions The kinds of memory, and the budget and report that count each.

The stack check runs only where the compiler builds code: `aether build`, `aether sim` and `aether report memory`. `aether check` passes a program that's over its stack budget:

@run 05/stack-budget.ae

The 2 KiB array in `big` puts `t` over the 1 KiB budget.

::: note Stacks are measured, not proven
The stack check adds up frames of the code the compiler generates for the debug build. It doesn't count the runtime's own frames, which the report says on every run. Treat the budget as a check on your code, with margin left for the runtime.
:::

## Heaps

Native programs and web pages may declare heaps. A heap has a limit and a policy for what happens when it's full:

@run 05/heap-list.ae

This is a native program (`@profile(native)`, chapter 9) with an `async task`, which runs once. It ran in the simulator, and then as a Linux program built with `aether build`. `List<T, in main>` grows in the heap `main`, doubling its capacity from 4.

A real-time program can't have a heap, since a heap has no fixed bound:

@run 05/heap-realtime.ae

### When a heap is full

With `exhausted = error`, growing returns a `Result` and gives the value back:

@run 05/heap-error.ae

The heap has 256 bytes. The list's buffer doubles 4, 8, 16, 32 elements of 8 bytes; growing to 64 elements would need 512 bytes, so the 33rd `push` is refused.

@fig list-growth The list's buffer doubles; at 64 elements it would pass the heap's limit.

With `exhausted = raise`, growing raises `MemoryFault.Exhausted`. Here the list lives in a periodic task's `state`, so it keeps growing, ten at a time, until the fault; `on fault restart` then drops the state, which frees the list:

@run 05/heap-exhausted.ae

### Text, HashMap and Box

`Text` is UTF-8 text in a heap. `write` takes the same placeholders as a log line:

@run 05/text.ae

`@default_alloc(main)` at the top of a file makes `List<T>`, `Text` and `HashMap<K, V>` without `in ...` mean `in main`.

`HashMap<K, V>` needs keys that derive `Hash` and `Eq`. `insert` gives back the old value, if any, so its result must be used or discarded. A map iterates in insertion order:

@run 05/hashmap.ae

Floats can't be keys, since NaN isn't equal to itself:

@run 05/hash-float.ae

`Box<dyn Trait>` owns a value of any type with the trait, in a heap. A list of boxes holds different types:

@run 05/boxes.ae

### Allocation is an effect

Allocating has a cost and can fail, so it's an *effect*, `alloc(heap)` (chapter 6). A public function must declare it:

@run 05/undeclared-alloc.ae

A task with a written `deadline` may not allocate at all, since a heap's allocation time has no bound:

@run 05/alloc-deadline.ae

The memory report lists heaps with their limits, and says that they aren't analysed for a worst case:

@run 05/heap-report.ae

## Common mistakes

::: mistake Using a value after moving it
`E0301` names where it moved. Borrow instead (`&x`), or derive `Copy` for plain data.
:::

::: mistake Keeping a `let` borrow alive too long
A `let view = &xs` lasts to the end of the block. Put the borrow and its uses in an inner block.
:::

::: mistake Expecting `check` to measure stacks
`E0501` appears in `build`, `sim` and `report memory`. Run the report before you trust the budget.
:::

::: mistake A heap in a real-time program
`E0403`. Use a pool, `Vec` or `Ring`.
:::

## Summary

- Values have one owner. `Copy` types copy; others move, and the compiler tracks moves through calls, loops and fields.
- Borrows lend: one `&var` or many `&`. In M1 a `let` borrow lasts to the end of its block.
- Pools give fixed slots and `Owned<T>` handles; `Vec` and `Ring` have fixed capacity.
- Budgets cap stack, pool and static memory; the stack check needs a build.
- Heaps exist only in native programs and web pages, each with a limit and a policy.

## Exercises

1. Fix `borrow-conflict.ae` so it prints the array before and after the change.
2. Swap the first and last elements of `[1, 2, 3]` without `swap(&var xs[0], &var xs[2])`.
3. Give a system a pool of four 100-byte frames (plus a `UInt32` length) under `@budget(pool = 512 B)`. How much does the report show?
4. In a native program, count how often each word length occurs in `[3, 5, 3, 4, 5, 5]` with a `HashMap`.

## Solutions

**1.** The borrow lives in an inner block, which ends before the assignment:

@run 05/ex1-borrow-block.ae

**2.** Copy one element out first. `Int32` is `Copy`, so `xs[0]` is read into a local, and no borrow is held:

@run 05/ex2-swap.ae

**3.** Each slot is 104 bytes (100 bytes, then the `UInt32` at offset 100), and four slots plus an 8-byte bitmap are 424 B:

@run 05/ex3-pool.ae

**4.** The map iterates in insertion order: 3, then 5, then 4.

@run 05/ex4-words.ae
