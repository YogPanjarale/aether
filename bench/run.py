#!/usr/bin/env python3
"""Builds each benchmark in Aether, C, Rust, Go, Java, JavaScript and
Python, checks that they print the same answer, and times them.

    python3 bench/run.py [--runs N] [--slow-runs N] [--langs Aether,C,...] [--benches sieve,kv,...] [--write]

Aether is built with `aether build --release`, C with `gcc -O2`, Rust with
`rustc -O`, Go with `go build`, Java with `javac`; JavaScript runs in
`node`, Python in the Python running this script. Languages whose tool
isn't installed are skipped. Each program runs `--runs` times (default 5)
after one warm-up run, the languages taking turns; JavaScript and Python,
the slow ones, run `--slow-runs` times (default 3) with no warm-up; the table shows the median wall time,
start-up included. Programs are built in `$BENCH_OUT` (default: the
system's temporary directory), not on a WSL drive mount. Each run's peak
resident memory comes from GNU `time` (`/usr/bin/time`), and a second
table shows the medians. `--write`
also saves the tables to bench/RESULTS.md.

The compiler is `$AETHER`, or `aether` on the path, or the newest debug
build in `$CARGO_TARGET_DIR`, `~/.cache/aether-target` or `target/`; the
runner prints which. Building Aether native programs needs the native
runtime, in its release build (`cargo build-os --release`), which release
builds prefer.
"""

import os
import signal
import platform
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
# Programs are built outside the repository, on the machine's own file
# system: under WSL, loading a program from the Windows drive (`/mnt/...`)
# added about 20 ms to each run of a 6.7 MB Aether program.
OUT = os.environ.get("BENCH_OUT", os.path.join(tempfile.gettempdir(), "aether-bench"))
BENCHES = ["sieve", "mandelbrot", "collatz", "hashmap", "appendlog", "echo-latency", "echo-bulk", "kv", "conns"]
# Server benchmarks: (the directory with the servers and `client.rs`, the
# client's arguments, port first). The client is built once and run
# against each language's server.
SERVERS = {
    "echo-latency": ("echo", ["7311", "20000", "latency"]),
    "echo-bulk": ("echo", ["7311", "20000", "bulk"]),
    "kv": ("kv", ["7312", "1000000", "256"]),
    "conns": ("conns", ["7313", "100", "1000"]),
}


def aether():
    """`$AETHER`, or `aether` on the path, or else the newest debug build in
    `$CARGO_TARGET_DIR`, `~/.cache/aether-target` (DEVELOPING.md) or the
    repository's `target/`: an old build there would time old code."""
    if os.environ.get("AETHER"):
        return os.environ["AETHER"]
    if shutil.which("aether"):
        return "aether"
    dirs = [os.environ.get("CARGO_TARGET_DIR"), os.path.expanduser("~/.cache/aether-target"), os.path.join(HERE, "..", "target")]
    builds = [os.path.join(d, "debug", "aether") for d in dirs if d]
    builds = [b for b in builds if os.path.exists(b)]
    return max(builds, key=os.path.getmtime) if builds else "aether"


def version(cmd):
    try:
        r = subprocess.run(cmd, capture_output=True, text=True)
        out = r.stdout or r.stderr  # `java -version` writes to stderr
        return out.splitlines()[0].strip() if out else "?"
    except OSError:
        return "?"


def javac():
    """`javac`, or the compiler inside a Java runtime that has no `javac`."""
    if shutil.which("javac"):
        return ["javac"]
    return ["java", "-m", "jdk.compiler/com.sun.tools.javac.Main"]


# (language, source file, build: (src, out dir) -> command to run it or None,
# slow). Slow languages run `--slow-runs` times, with no warm-up.
def build_aether(src, out):
    subprocess.run([aether(), "build", "--release", "--out-dir", out, src], check=True, capture_output=True)
    return [os.path.join(out, "main")]


def build_c(src, out):
    subprocess.run(["gcc", "-O2", "-o", os.path.join(out, "c"), src], check=True)
    return [os.path.join(out, "c")]


def build_rust(src, out):
    subprocess.run(["rustc", "-O", "--edition", "2021", "-o", os.path.join(out, "rs"), src], check=True, cwd=HERE)
    return [os.path.join(out, "rs")]


def build_go(src, out):
    subprocess.run(["go", "build", "-o", os.path.join(out, "go"), src], check=True)
    return [os.path.join(out, "go")]


def build_java(src, out):
    subprocess.run(javac() + ["-d", os.path.join(out, "java"), src], check=True)
    return ["java", "-cp", os.path.join(out, "java"), "Main"]


LANGUAGES = [
    ("Aether", "main.ae", build_aether, False, None),
    ("C", "main.c", build_c, False, "gcc"),
    ("Rust", "main.rs", build_rust, False, "rustc"),
    ("Go", "main.go", build_go, False, "go"),
    ("Java", "Main.java", build_java, False, "java"),
    ("JavaScript", "main.js", lambda src, out: ["node", src], True, "node"),
    ("Python", "main.py", lambda src, out: [sys.executable, src], True, None),
]


def build(bench, langs):
    """Builds what exists of `bench` in `langs`: {language: (command, slow)}."""
    src = os.path.join(HERE, SERVERS[bench][0] if bench in SERVERS else bench)
    out = os.path.join(OUT, bench)
    os.makedirs(out, exist_ok=True)
    programs = {}
    for lang, file, make, slow, tool in LANGUAGES:
        if lang not in langs or not os.path.exists(os.path.join(src, file)):
            continue
        if tool and not shutil.which(tool):
            print(f"{bench}: skipping {lang}, no `{tool}`", file=sys.stderr)
            continue
        programs[lang] = (make(os.path.join(src, file), out), slow)
    return programs


def answer(stdout):
    """The program's answer: its last line, without Aether's log prefix."""
    line = stdout.strip().splitlines()[-1]
    return re.sub(r"^\[[^\]]*\] info \w+: ", "", line)


# A child's peak memory, as `wait4` gives it, counts the parent it was
# forked from until it starts its program: from here that's this Python
# process, about 15 MiB. GNU `time` is a small process to fork from, so it
# measures each program instead.
TIME = "/usr/bin/time"


def run(cmd, cwd):
    """(seconds, stdout, peak resident memory in bytes, or None) of one run."""
    with tempfile.NamedTemporaryFile("r") as mem:
        measure = [TIME, "-f", "%M", "-o", mem.name] if os.path.exists(TIME) else []
        start = time.perf_counter()
        r = subprocess.run(measure + cmd, capture_output=True, text=True, cwd=cwd)
        elapsed = time.perf_counter() - start
        if r.returncode != 0:
            sys.exit(f"{cmd} exited with {r.returncode}: {r.stderr}")
        kib = mem.read().strip()
    return elapsed, r.stdout, int(kib.splitlines()[-1]) * 1024 if measure and kib else None


def tree_rss(pid, own=True):
    """The resident memory of `pid` (unless not `own`) and every process
    under it, in bytes."""
    total, todo = 0, [pid]
    while todo:
        p = todo.pop()
        try:
            if own or p != pid:
                for line in open(f"/proc/{p}/status"):
                    if line.startswith("VmRSS:"):
                        total += int(line.split()[1]) * 1024
            for t in os.listdir(f"/proc/{p}/task"):
                todo += [int(c) for c in open(f"/proc/{p}/task/{t}/children").read().split()]
        except (OSError, ValueError):
            pass
    return total


def run_server(cmd, cwd, client):
    """One run of a server benchmark: starts the server, runs `client`
    against it and waits for the server to exit. (the client's own time,
    the client's stdout, the server's peak memory or None)."""
    with tempfile.NamedTemporaryFile("r") as mem:
        measure = [TIME, "-f", "%M", "-o", mem.name] if os.path.exists(TIME) else []
        # In a group of its own, so that a server on several processes can
        # be stopped as one.
        server = subprocess.Popen(measure + cmd, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True, cwd=cwd,
                                  start_new_session=True)
        # GNU `time` gives the largest process's peak; a server on several
        # processes (Aether's `ThreadPerCore`) uses their sum, so the tree
        # is also sampled while the client runs, and the larger is kept.
        sampled = [0]
        done = threading.Event()

        def sample():
            while not done.wait(0.01):
                sampled[0] = max(sampled[0], tree_rss(server.pid, own=not measure))

        sampler = threading.Thread(target=sample)
        sampler.start()
        try:
            c = subprocess.run(client, capture_output=True, text=True, timeout=120)
            done.set()
            sampler.join()
            # Servers that run until they're stopped (`conns`) get SIGINT,
            # which GNU `time` ignores and passes on as the server's status.
            try:
                server.wait(timeout=0.5)
            except subprocess.TimeoutExpired:
                os.killpg(server.pid, signal.SIGINT)
                server.wait(timeout=10)
        finally:
            done.set()
            sampler.join()
            if server.poll() is None:
                server.kill()
                server.wait()
        if c.returncode != 0:
            sys.exit(f"the client against {cmd} failed: {c.stderr}{server.stderr.read()}")
        elapsed = int(c.stderr.split()[0]) / 1e9
        kib = mem.read().strip()
    peak = int(kib.splitlines()[-1]) * 1024 if measure and kib else None
    if peak is not None:
        peak = max(peak, sampled[0])
    return elapsed, c.stdout, peak


def timed(programs, runs, slow_runs, cwd, client=None):
    """{language: (median seconds, answer, median peak memory)}. The languages take turns, run
    by run, so a busy moment slows them all rather than one. Programs run
    in `cwd`, where those that write files write them. With a `client`
    command, each program is a server it runs against."""
    once = (lambda cmd: run_server(cmd, cwd, client)) if client else (lambda cmd: run(cmd, cwd))
    times = {lang: [] for lang in programs}
    memory = {lang: [] for lang in programs}
    answers = {}
    for lang, (cmd, slow) in programs.items():  # warm-up, which also gets the answer
        if not slow:
            answers[lang] = answer(once(cmd)[1])
    for i in range(max(runs, slow_runs)):
        for lang, (cmd, slow) in programs.items():
            if i >= (slow_runs if slow else runs):
                continue
            elapsed, out, peak = once(cmd)
            times[lang].append(elapsed)
            memory[lang].append(peak)
            answers.setdefault(lang, answer(out))
    return {
        lang: (statistics.median(times[lang]), answers[lang], statistics.median(memory[lang]) if None not in memory[lang] else None)
        for lang in programs
    }


def arg(name, default):
    return sys.argv[sys.argv.index(name) + 1] if name in sys.argv else default


def main():
    runs = int(arg("--runs", 5))
    slow_runs = int(arg("--slow-runs", 3))
    langs = arg("--langs", ",".join(l[0] for l in LANGUAGES)).split(",")
    benches = arg("--benches", ",".join(BENCHES)).split(",")
    print(f"aether: {aether()}", file=sys.stderr)
    rows = []
    for bench in benches:
        programs = build(bench, langs)
        client = None
        if bench in SERVERS:
            folder, args = SERVERS[bench]
            exe = os.path.join(OUT, bench, "client")
            subprocess.run(["rustc", "-O", "--edition", "2021", "-o", exe, os.path.join(HERE, folder, "client.rs")],
                           check=True, cwd=HERE)
            client = [exe] + args
        results = timed(programs, runs, slow_runs, os.path.join(OUT, bench), client)
        answers = {a for _, a, _ in results.values()}
        if len(answers) != 1:
            sys.exit(f"{bench}: the answers differ: {results}")
        rows.append((bench, results))
        print(f"{bench}: " + ", ".join(
            f"{l} {t * 1000:.0f} ms {(m or 0) / 2**20:.1f} MiB" for l, (t, _, m) in results.items()
        ), file=sys.stderr)

    cpu = "?"
    try:
        cpu = next(l.split(":", 1)[1].strip() for l in open("/proc/cpuinfo") if l.startswith("model name"))
    except (OSError, StopIteration):
        pass
    shown = [l for l, *_ in LANGUAGES if any(l in r for _, r in rows)]
    lines = [
        "| Benchmark | " + " | ".join(shown) + " | Aether / C |",
        "| --- |" + " --: |" * (len(shown) + 1),
    ]

    def cell(r, l):
        if l not in r:
            return "—"
        ms = r[l][0] * 1000
        return f"{ms:,.0f} ms" if ms < 10_000 else f"{ms / 1000:.1f} s"

    for bench, r in rows:
        ratio = f"{r['Aether'][0] / r['C'][0]:.1f}×" if "Aether" in r and "C" in r else "—"
        lines.append(f"| {bench} | " + " | ".join(cell(r, l) for l in shown) + f" | {ratio} |")
    lines += [
        "",
        "Peak memory (resident set):",
        "",
        "| Benchmark | " + " | ".join(shown) + " |",
        "| --- |" + " --: |" * len(shown),
    ]
    for bench, r in rows:
        mem = lambda l: f"{r[l][2] / 2**20:.1f} MiB" if l in r and r[l][2] else "—"
        lines.append(f"| {bench} | " + " | ".join(mem(l) for l in shown) + " |")
    table = "\n".join(lines)
    tools = {
        "Aether": [aether(), "--version"],
        "C": ["gcc", "--version"],
        "Rust": ["rustc", "--version"],
        "Go": ["go", "version"],
        "Java": ["java", "-version"],
        "JavaScript": ["node", "--version"],
        "Python": [sys.executable, "--version"],
    }
    versions = "; ".join(f"{l}: {version(tools[l])}" for l in shown)
    slow = ", ".join(l for l, _, _, s, _ in LANGUAGES if s and l in shown)
    setup = (
        f"Median of {runs} runs{f' ({slow_runs} for {slow})' if slow else ''}, wall time including start-up (for the servers, the "
        f"client's time from its first request to its last reply), on {cpu} "
        f"({platform.system()} {platform.release()}). {versions}."
    )
    print(table)
    print()
    print(setup)
    if "--write" in sys.argv:
        with open(os.path.join(HERE, "RESULTS.md"), "w") as f:
            f.write("# Benchmark results\n\nMade by `python3 bench/run.py --write`; see `bench/README.md` for what "
                    "each benchmark does and what the numbers include.\n\n" + table + "\n\n" + setup + "\n")


if __name__ == "__main__":
    main()
