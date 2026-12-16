# Sitting 131: benchmarks against C and Rust

The owner: "work on the benchmarking and stuff ... do profiling and stuff too". They asked for benchmarks against C and Rust for the README after the dev tooling, and were away for this sitting.

**Done when:** a few programs in all three languages give the same answers, a runner times them, and the README shows the numbers with how they were measured.

## Done

- **`bench/`:** `sieve`, `mandelbrot`, `collatz` and `hashmap`, each as `main.ae`, `main.c` and `main.rs` (no C `hashmap`).
  - **The runner:** `run.py` builds them (`aether build --release`, `gcc -O2`, `rustc -O`), checks that every language prints the same answer, and reports the median wall time of N runs after a warm-up. `--write` saves `RESULTS.md` with the machine and compiler versions.
  - **The README:** `bench/README.md` says what each benchmark exercises and what the numbers include: start-up, Aether's overflow and bounds checks, and what isn't covered.
- **The finding:** the first run had Aether 77× slower than C on `sieve`, 11× on `mandelbrot` and 17× on `collatz`. The disassembly showed every loop step called `aether_rt_tick`, the preemption and deadline check, across the static library boundary. That's a call LLVM can't see through, so no loop could be vectorised, unrolled or unswitched. In a task without a deadline the call did nothing.
  - **perf** doesn't work under WSL2's kernel without installing its tools, which needs `sudo`, so the profiling was by `objdump` of the release objects.
- **The fix** (SPEC E.10):
  - **The flag:** the runtime exports `aether_rt_ticking`, a count of the activations running with a deadline. On the simulator and the RP2040 it's always 1.
  - **Linux:** a function reads the flag once as it starts (an unordered atomic load in its entry block) and calls the tick only when it isn't 0. One thread runs every task to completion, so the flag can't change during a call, and a `par` worker's ticks do nothing.
  - **Web pages:** they have no deadlines, so their loops don't tick at all. Their module got 0.3 KiB smaller, and the web demo's recording is updated.
  - **Simulator and RP2040:** they still call the tick at every step, since it preempts there. A first version used the flag on the RP2040 too, and the Cortex-M0+ build needed `__atomic_load_4`, which doesn't exist there; the tests caught it.
  - **O3:** native release builds use LLVM's `default<O3>`, whose loop unswitching makes a copy of a loop without the tick test. Other targets keep O2 for size.
- **First results,** in the first commit (medians of 10 runs, built on `/mnt/d`; see below): sieve 73 ms (C 44, Rust 43), mandelbrot 81 ms (61, 71), collatz 901 ms (867, 641), hashmap 730 ms (Rust 251).
  - **Before the fix,** the same programs took 2.3 s, 0.55 s and 14.6 s in single runs. Separate runs in this WSL2 session vary by 10 to 40%, so the table is a rough guide.
- **Two more findings, after the first commit:**
  - **Start-up:** Aether's numbers carried about 20 ms that weren't Aether's. An Aether hello world took 22 ms from start to exit, against 1.6 ms for Rust's. A preloaded library stamping the clock at the first constructor and the last destructor put the time before the program started: loading the 6.7 MB binary from `/mnt/d`, WSL's mount of the Windows drive. From `/tmp` it takes about 2 ms, as Rust's does. `run.py` now builds in the system's temporary directory (`$BENCH_OUT`).
  - **`HashMap`:** probing stopped at 7/8 full. Growing at half full made `bench/hashmap` about 30% faster in interleaved runs (median 730 → 496 ms) and costs a larger index (4 bytes per slot, twice the slots). SPEC E.6 says so.
  - **The runner** now alternates languages run by run, so a busy moment slows them all. Separate runs of the runner still differ by 10 to 30%, the hashmap most.
- **The map's index, after the owner's "optimise more":** timing the phases inside the program put Aether's inserts at 470 to 640 ms against Rust's 280 to 350, and lookups at 170 to 210 against 90. An insert of a new key looked at about 1.5 occupied slots at half full, each one reading the entry (another array) and calling `eq`. Growing re-hashed every key through the callback, and an insert hashed twice.
  - **The change:** each slot is now 8 bytes, the entry's position and 32 bits of the mixed hash. Probes compare the hashes in the index; growing moves the slots without hashing; an insert hashes once and writes the slot its probe ended at, unless the index grew meanwhile; removing finds homes from the stored hashes.
  - **Results:** inserts 280 to 350 ms, level with Rust's; lookups about 150 ms. Half full stayed best: at 3/4 and 7/8, inserts took about 335 ms and lookups 195 ms.
  - **The cost:** about 16 bytes of index per entry. `tests/ui/native/map.ae`'s 256-byte heap now fills at 4 entries instead of 8, and the recording is updated. SPEC E.6 says so.
- **Earlier numbers** (medians of 15 runs, before the map's index changed): sieve 47 ms (C 33, Rust 28), mandelbrot 56 ms (54, 55), collatz 860 ms (877, 627), hashmap 679 ms (Rust 282).
- **Last numbers** (medians of 15 runs, `bench/RESULTS.md`, on a busier machine than the earlier run): sieve 56 ms (C 37, Rust 29), mandelbrot 71 ms (72, 74), collatz 896 ms (940, 654), hashmap 542 ms (Rust 297).
- **More languages and memory, at the owner's request:** Go, Java, JavaScript (Node) and Python versions of all four programs, and each run's peak memory from GNU `time`. A first try read it from `wait4`, which counted the forking Python runner (15.6 MiB for every small program). The runner also used a stale compiler from `target/` when `CARGO_TARGET_DIR` wasn't set, so it now takes the newest build and prints its path. Results are in `bench/RESULTS.md` and the README: Aether is level with Go on time; it uses about 1 MiB more than C on small programs, and the least memory of all on `hashmap` (34 MiB, against Rust's 53 and Go's 79).
- **Tests:** the whole suite (555) passes. A debug build's stack report for one native test grew from 64 to 80 bytes, with the extra block per tick; the recording is updated.

## Decided

- **A flag in the runtime, not a per-target compiler switch.** The compiler can't know whether a task has a deadline at a loop deep in a called function; the runtime does, at the activation.
- **Read once per function.** The flag can't change while the function runs, so a plain load in the loop would only have stopped LLVM from hoisting it. A field in the function's codegen state keeps the one load.

## Not done

- **`HashMap`** is about 1.8× slower than Rust's (542 against 297 ms in the last run). Timed inside the programs, inserts were now level with Rust's and lookups about 1.6× slower; whole runs on this machine vary too much to split the rest reliably. Each hash and comparison is a call through a function pointer from the runtime into compiled code, and the runtime can't be inlined. Generating each map type's probing code in the compiler would fix it.
- **The sieve's remaining gap** (1.4× C): at O3 every loop has a copy without ticks (the fill became a `memset`), but `count += 1` keeps its overflow check, a branch to `aether_rt_raise` per element. That keeps LLVM from vectorising the count, which C's compiler does. The check can't fail there, since the loop runs 100,000 times, but proving that needs range analysis in the compiler.
- **Real-time tasks on Linux** with a deadline still call the tick at every loop step, which keeps their loops from being vectorised. Checking every N steps, or a timer that sets the flag, would bound that cost.
- **A C `hashmap`** would need a hand-written table, which wouldn't compare like for like.
