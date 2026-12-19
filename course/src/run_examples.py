#!/usr/bin/env python3
"""Runs every example program of the course and records its real output.

Each example is a file `examples/NN/name.ae` whose first lines say how it is
run, one command per line, after `//!`:

    //! check                    aether check name.ae
    //! sim --for 1s             aether sim --for 1s name.ae
    //! report memory            aether report memory name.ae
    //! report schedule          aether report schedule name.ae
    //! report assumptions       aether report assumptions name.ae
    //! native --for 200ms       aether build name.ae, then build/name --for 200ms
    //! web                      aether build name.ae, then list build/
    //! explain E0503            aether explain E0503
    //! fmt                      aether fmt --check name.ae
    //! $ <shell command>        any command, run with bash in the example's folder

The output of every command, standard output and standard error together,
goes to `examples/NN/name.out`, after a `$ command` line, with
`(exit code N)` when it isn't 0. Programs run in a copy of the example's
folder under `scratch/run/`, so build output never lands in `examples/`.

Usage: run_examples.py [filter...]   (a filter is a substring of the path)
"""
import os
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
EXAMPLES = ROOT / "examples"
RUN = ROOT / "scratch" / "run"
AETHER = os.environ.get("AETHER", str(Path.home() / ".cache/aether-target/debug/aether"))


def sh(cmd, cwd, shown, timeout=180):
    """Runs `cmd` (a list, or a string for bash) and returns the block of text to record."""
    env = dict(os.environ)
    env["PATH"] = str(Path(AETHER).parent) + ":" + env["PATH"]
    env.pop("NO_COLOR", None)
    try:
        p = subprocess.run(cmd, cwd=cwd, shell=isinstance(cmd, str), executable="/bin/bash" if isinstance(cmd, str) else None,
                           stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=timeout, env=env)
        out = p.stdout.decode("utf-8", "replace")
        code = p.returncode
    except subprocess.TimeoutExpired as e:
        out = (e.stdout or b"").decode("utf-8", "replace")
        code = "timeout"
    text = f"$ {shown}\n{out}"
    if not text.endswith("\n"):
        text += "\n"
    if code != 0:
        text += f"(exit code {code})\n"
    return text, code


def run_one(src: Path):
    rel = src.relative_to(EXAMPLES)
    lines = src.read_text().splitlines()
    if src.suffix == ".cmds":
        # A file of shell commands, one per line; `#` lines are comments.
        cmds = ["$ " + l for l in lines if l.strip() and not l.startswith("#")]
    else:
        cmds = [l[3:].strip() for l in lines if l.startswith("//!")]
    if not cmds:
        return None
    work = RUN / rel.parent
    if work.exists():
        shutil.rmtree(work)
    shutil.copytree(src.parent, work, ignore=shutil.ignore_patterns("*.out", "build", "target", "hello_sat"))
    name = src.name
    stem = src.stem
    blocks = []
    codes = []
    for c in cmds:
        if c.startswith("$ "):
            t, code = sh(c[2:], work, c[2:], timeout=300)
        elif c.startswith("native"):
            rest = c[len("native"):].strip()
            t1, code = sh([AETHER, "build", name], work, f"aether build {name}")
            t = t1
            if code == 0:
                t2, code = sh(f"./build/{stem} {rest}".strip(), work, f"build/{stem} {rest}".strip())
                t += t2
        elif c == "web":
            t, code = sh([AETHER, "build", name], work, f"aether build {name}")
            if code == 0:
                t2, _ = sh("ls build | grep -v '\\.o$'", work, "ls build")
                t += t2
        elif c.startswith("explain"):
            t, code = sh([AETHER] + c.split(), work, "aether " + c)
        elif c == "fmt":
            t, code = sh([AETHER, "fmt", "--check", name], work, f"aether fmt --check {name}")
        else:
            args = c.split()
            t, code = sh([AETHER] + args + [name], work, "aether " + c + " " + name)
        blocks.append(t)
        codes.append(code)
    out = "".join(blocks)
    # Paths of the scratch copy never appear in the record.
    out = out.replace(str(work) + "/", "").replace(str(work), ".")
    Path(str(src) + ".out" if src.suffix == ".cmds" else src.with_suffix(".out")).write_text(out)
    return codes


def main():
    filters = sys.argv[1:]
    files = sorted(list(EXAMPLES.rglob("*.ae")) + list(EXAMPLES.rglob("*.cmds")))
    n = 0
    for f in files:
        if "/build/" in str(f) or "/target/" in str(f):
            continue
        if filters and not any(x in str(f) for x in filters):
            continue
        codes = run_one(f)
        if codes is None:
            continue
        n += 1
        print(f"{f.relative_to(EXAMPLES)}: {codes}", flush=True)
    print(f"{n} programs run")


if __name__ == "__main__":
    main()
