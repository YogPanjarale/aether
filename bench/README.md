# Benchmarks: Aether against C, Rust, Go, Java, JavaScript and Python

Small programs, each written the same way in Aether, C, Rust, Go, Java, JavaScript and Python. They do the same work and print the same answer, and `run.py` checks that the answers agree before it reports any times. Languages whose tools aren't installed are skipped.

```sh
cargo build-os --release       # the runtime native Aether programs link with (its release build)
python3 bench/run.py           # build, check and time; add --write to save RESULTS.md
python3 bench/run.py --langs Aether,C,Rust --runs 5   # some languages only
python3 bench/run.py --benches conns,kv                # some benchmarks only
python3 bench/chart.py         # redraw time.svg and memory.svg from RESULTS.md
```

| Benchmark | What it does | What it exercises |
| --- | --- | --- |
| `sieve` | Counts the primes below 100,000 with the sieve of Eratosthenes, 200 times | Array indexing and loops |
| `mandelbrot` | Counts the points of a 1000 × 1000 grid that stay in the Mandelbrot set for 50 iterations | `Float64` arithmetic and a call per point |
| `collatz` | Finds the start below 3,000,000 with the longest Collatz chain | 64-bit integer division and multiplication |
| `hashmap` | Inserts 1,000,000 keys into a hash map, then looks each one up | The map and its allocator: each language's own map (Aether's `HashMap` in a declared heap; no C version) |
| `appendlog` | Appends 20,000 records of 64 bytes to a new file, with an `fsync` after every 100 | A database's write path: file writes and syncs (group commit). Most of the time is the disk's |
| `echo-latency` | A TCP server echoes one connection's 20,000 messages of 64 bytes, each sent once the last came back | The cost of a round trip. Mostly the network stack's: under WSL2 a round trip takes about 145 µs in every language |
| `echo-bulk` | The same servers echo 80 MiB in 4 KiB messages, sent without waiting | Each server's read and write loop. The kernel's copying through loopback takes most of the time |
| `kv` | A key-value server takes 1,000,000 SETs, then 1,000,000 GETs, as 16-byte binary requests streamed over one connection | Networking, request parsing and the map together, as in a cache or database server |
| `conns` | An echo server serves 100 connections at once, each sending 1,000 messages of 64 bytes, each once the last came back | Serving many clients at once: how a server shares its time between connections |

## What the numbers include

- **Builds:** Aether with `aether build --release` (LLVM's `default<O3>` pipeline for native programs), C with `gcc -O2`, Rust with `rustc -O`, Go with `go build`, Java with `javac` (or the compiler inside the Java runtime, if there's no `javac`). JavaScript runs in Node, Python in CPython.
- **Servers:** for `echo-latency`, `echo-bulk`, `kv` and `conns`, each language's program is a server, and one client, `client.rs` in Rust, drives all of them and checks every reply. Their time is the client's, from its first request to its last reply, so the server's start-up isn't in it; their memory is the server's. C's `kv` server uses a small hash table written for it, since C has no standard one.
- **Many connections (`conns`):** the client opens 100 connections, then a thread for each sends its messages, all at once. Each server uses every core in its language's usual way:
  - **Aether:** a `ThreadPerCore` executor (SPEC E.20), one process per core, each listening with `tcp.listen_reuse_port` and starting a task per connection with `TaskGroup.spawn`.
  - **C:** a thread per core, each with its own `SO_REUSEPORT` socket and `epoll`.
  - **Go, Rust and Java:** a goroutine or a thread per connection.
  - **JavaScript and Python (`asyncio`):** one thread, as they usually run.

  These servers run until they're stopped; `run.py` stops them with SIGINT once the client is done. The other server benchmarks serve one connection, and exit when it closes.
- **Memory:** the peak resident set of the whole process, from GNU `time` (`/usr/bin/time -f %M`), as the median over the same runs. GNU `time` gives the largest single process, so for servers `run.py` also adds up every process of the server every 10 ms while the client runs, and keeps the larger figure: Aether's `conns` server is 16 processes on a 16-core machine. It includes each language's runtime: Java's and Node's virtual machines, Go's garbage collector, Aether's scheduler and its declared heaps' use, not their limits.
- **Runs:** JavaScript and Python run 3 times, with no warm-up, as Python's `collatz` alone takes about 40 seconds.
- **Start-up:** Java's and Node's times include starting the virtual machine and compiling while running, which is about 40 to 80 ms of each result, more than the whole run of some C programs.
- **Language differences:** JavaScript's numbers are 64-bit floats, so `collatz`, whose values pass 2^31, runs on floats rather than integers there; its `hashmap` keeps the key sequence to 31 bits with `Math.imul`, which gives the same keys. Python's integers have no fixed size. Java's `HashMap` boxes its `Long` keys and values. These are the plain way to write each program in each language, not the fastest.
- **Times:** wall time of the whole process, start-up included, as the median of several runs after a warm-up, with the languages taking turns. Aether's runtime starts its scheduler before the task runs; C and Rust start nothing. Starting an Aether program and stopping it takes about 2 ms, as a Rust one does.
- **Where they're built:** in `$BENCH_OUT`, by default the system's temporary directory. Under WSL, a program run from the Windows drive (`/mnt/...`) loaded about 20 ms more slowly, which a first version of these numbers included.
- **Safety checks:** Aether checks integer overflow and array bounds at run time, always. Rust checks bounds but not overflow in a release build; C checks neither. Each Aether loop step also tests a flag, read once per function, that says whether the runtime needs a tick for deadlines (SPEC E.10).
- **Results:** `RESULTS.md` has the last saved run, with the machine and compiler versions. Small differences between runs are noise; the numbers are a rough guide to where Aether stands, not a ranking.
- **Not covered:** programs with real-time tasks. Their loops call into the runtime at each step, to preempt and check deadlines. These benchmarks run one async task with no deadline.
