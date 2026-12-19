# Aether: a course

A course in the language, and in using it on satellites, boards, servers and web pages: ten chapters and three appendices, written against the compiler as it is today (`aether 0.0.1`, December 2026). Every complete program in the course was checked and run with that compiler, and every output and error message is copied from those runs. The same chapters are printed as a PDF by `course/src/build.py` in the repository.

**Who this is for.** You know how to program, and you want to write Aether: first for real-time systems (a satellite's onboard computer, a robot's controller, a small board), then for native servers on Linux and for web pages. The course starts at "hello" and ends with the programs in the repository's `examples/` folder, explained line by line.

**How it was made.** `SPEC.md` in the repository says what the compiler accepts, rejects and prints, and the course follows it. The [guide](../index.html) describes the whole language as designed. Where it describes something the compiler doesn't do yet, the course says so in one line, marked *planned*. Every listing with a file name (`examples/NN/name.ae`) is a complete program in the repository's `course/examples/` folder, and the output below it shows the exact command and what it printed. Short fragments without a file name are pieces of programs that were run.

**What the output shows.** Simulator output is deterministic: run the same program and you get the same lines. Output from programs run on Linux, or in Node, contains wall-clock times that will differ on your machine. Times in the simulator come from a cost model of a 100 MHz processor, not from a real processor. They say how the scheduler behaves, not how fast your hardware is.

**What the compiler doesn't promise.** The checks are strong, and they check what you declare. The schedule analysis rests on the execution times you write with `@wcet`. The stack check measures frames of the code LLVM builds, not the runtime's own. On Linux the analysis is advisory, because the operating system can delay any task. Nothing here is a guarantee of safety, or of hard real-time behaviour on real hardware.

**Issues found along the way.** While the course was written, six places were found where the compiler didn't do what `SPEC.md` says. All six have been fixed in the compiler, and the course teaches the fixed behaviour; Appendix B lists them.

## Contents

| | |
| --- | --- |
{{chapters}}

## What you will be able to do

| Chapter | You will be able to |
| --- | --- |
| 1 Getting started | build and run a program, use every command, read a diagnostic |
| 2 Values and types | use the numeric types, units and range types without fighting the checker |
| 3 Control flow and functions | write bounded loops and functions, and know why there is no recursion |
| 4 Data modelling | model data with structs, enums, generics, traits, closures and iterators |
| 5 Ownership and memory | move, borrow and budget memory: stacks, static memory, pools and heaps |
| 6 Errors and effects | choose between results and faults, and declare what functions do |
| 7 Real-time systems | build systems of tasks and channels, and read the schedule analysis |
| 8 Hardware and spacecraft | own peripherals, define CCSDS packets, and follow the OBC demo end to end |
| 9 Native servers | write async servers, use threads safely, and spread work over cores |
| 10 Web pages | build a page's program, call JavaScript, and connect to a server |
