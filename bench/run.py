#!/usr/bin/env python3
"""Builds each benchmark in Aether, C and Rust, checks that they print the
same answer, and times them.

    python3 bench/run.py [--runs N] [--write]

Aether is built with `aether build --release`, C with `gcc -O2`, Rust with
`rustc -O`. Each program runs `--runs` times (default 5) after one warm-up
run, the languages taking turns; the table shows the median wall time,
start-up included. Programs are built in `$BENCH_OUT` (default: the
system's temporary directory), not on a WSL drive mount. `--write`
also saves the table to bench/RESULTS.md.

The compiler is `$AETHER`, or `aether` on the path, or the debug build in
`$CARGO_TARGET_DIR`. Building Aether native programs needs the native
runtime (`cargo build-os`).
"""

import os
import platform
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
# Programs are built outside the repository, on the machine's own file
# system: under WSL, loading a program from the Windows drive (`/mnt/...`)
# added about 20 ms to each run of a 6.7 MB Aether program.
OUT = os.environ.get("BENCH_OUT", os.path.join(tempfile.gettempdir(), "aether-bench"))
BENCHES = ["sieve", "mandelbrot", "collatz", "hashmap"]


def aether():
    if os.environ.get("AETHER"):
        return os.environ["AETHER"]
    if shutil.which("aether"):
        return "aether"
    target = os.environ.get("CARGO_TARGET_DIR", os.path.join(HERE, "..", "target"))
    return os.path.join(target, "debug", "aether")


def version(cmd):
    try:
        out = subprocess.run(cmd, capture_output=True, text=True).stdout
        return out.splitlines()[0].strip() if out else "?"
    except OSError:
        return "?"


def build(bench):
    """Builds what exists of `bench`: {language: program}."""
    src = os.path.join(HERE, bench)
    out = os.path.join(OUT, bench)
    os.makedirs(out, exist_ok=True)
    programs = {}
    if os.path.exists(os.path.join(src, "main.ae")):
        subprocess.run([aether(), "build", "--release", "--out-dir", out, os.path.join(src, "main.ae")],
                       check=True, capture_output=True)
        programs["Aether"] = os.path.join(out, "main")
    if os.path.exists(os.path.join(src, "main.c")):
        subprocess.run(["gcc", "-O2", "-o", os.path.join(out, "c"), os.path.join(src, "main.c")], check=True)
        programs["C"] = os.path.join(out, "c")
    if os.path.exists(os.path.join(src, "main.rs")):
        subprocess.run(["rustc", "-O", "-o", os.path.join(out, "rs"), os.path.join(src, "main.rs")], check=True)
        programs["Rust"] = os.path.join(out, "rs")
    return programs


def answer(stdout):
    """The program's answer: its last line, without Aether's log prefix."""
    line = stdout.strip().splitlines()[-1]
    return re.sub(r"^\[[^\]]*\] info \w+: ", "", line)


def timed(programs, runs):
    """{language: (median seconds, answer)}. The languages take turns, run
    by run, so a busy moment slows them all rather than one."""
    times = {lang: [] for lang in programs}
    answers = {}
    for lang, p in programs.items():  # warm-up
        answers[lang] = answer(subprocess.run([p], check=True, capture_output=True, text=True).stdout)
    for _ in range(runs):
        for lang, p in programs.items():
            start = time.perf_counter()
            subprocess.run([p], check=True, capture_output=True)
            times[lang].append(time.perf_counter() - start)
    return {lang: (statistics.median(times[lang]), answers[lang]) for lang in programs}


def main():
    runs = int(sys.argv[sys.argv.index("--runs") + 1]) if "--runs" in sys.argv else 5
    rows = []
    for bench in BENCHES:
        programs = build(bench)
        results = timed(programs, runs)
        answers = {a for _, a in results.values()}
        if len(answers) != 1:
            sys.exit(f"{bench}: the answers differ: {results}")
        rows.append((bench, results))
        print(f"{bench}: " + ", ".join(f"{l} {t * 1000:.0f} ms" for l, (t, _) in results.items()), file=sys.stderr)

    cpu = "?"
    try:
        cpu = next(l.split(":", 1)[1].strip() for l in open("/proc/cpuinfo") if l.startswith("model name"))
    except (OSError, StopIteration):
        pass
    lines = [
        "| Benchmark | Aether | C | Rust | Aether / C |",
        "| --- | --: | --: | --: | --: |",
    ]
    for bench, r in rows:
        cell = lambda l: f"{r[l][0] * 1000:.0f} ms" if l in r else "—"
        ratio = f"{r['Aether'][0] / r['C'][0]:.1f}×" if "Aether" in r and "C" in r else "—"
        lines.append(f"| {bench} | {cell('Aether')} | {cell('C')} | {cell('Rust')} | {ratio} |")
    table = "\n".join(lines)
    setup = (
        f"Median of {runs} runs, wall time including start-up, on {cpu} ({platform.system()} "
        f"{platform.release()}). {version([aether(), '--version'])}; {version(['gcc', '--version'])}; "
        f"{version(['rustc', '--version'])}."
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
