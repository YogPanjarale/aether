#!/usr/bin/env python3
"""Checks the Aether skill (skills/aether/) against a compiler.

    python3 skills/verify.py [path/to/aether]     (default: $AETHER, or `aether` on PATH)

- every program in examples/ passes `aether check`;
- every program in examples/mistakes/ is rejected, with exactly the output
  recorded beside it in its .stderr, whose code is the one in its name;
- every ```aether block in SKILL.md and reference.md is a run of lines of one
  of the examples (ignoring indentation and blank lines);
- every ```text block there that starts with `error[` is in a .stderr, and
  every one that starts with `$ aether` is what that command prints;
- every code in SKILL.md's table of mistakes has a program in mistakes/.
"""
import os
import re
import subprocess
import sys
from pathlib import Path

SKILL = Path(__file__).resolve().parent / "aether"
EXAMPLES = SKILL / "examples"
MISTAKES = EXAMPLES / "mistakes"
AETHER = sys.argv[1] if len(sys.argv) > 1 else os.environ.get("AETHER", "aether")

failures = []
counts = {}


def note(kind, ok, what):
    good, total = counts.get(kind, (0, 0))
    counts[kind] = (good + ok, total + 1)
    if not ok:
        failures.append(f"{kind}: {what}")


def run(args, cwd):
    r = subprocess.run([AETHER, *args], cwd=cwd, capture_output=True, text=True)
    return r.returncode, r.stdout, r.stderr


def lines(text):
    return [line.strip() for line in text.splitlines() if line.strip()]


def contains(whole, part):
    return any(whole[i : i + len(part)] == part for i in range(len(whole) - len(part) + 1))


programs = sorted(EXAMPLES.glob("*.ae")) + [EXAMPLES / "modules" / "main.ae"]
for p in programs:
    code, _, err = run(["check", p.name], p.parent)
    note("programs that check", code == 0 and not err, f"{p.name}\n{err}")

for p in sorted(MISTAKES.glob("*.ae")):
    code, _, err = run(["check", p.name], MISTAKES)
    want = p.with_suffix(".stderr").read_text(encoding="utf-8")
    named = p.name.split("-")[0].upper()
    codes = set(re.findall(r"^error\[(E\d+)\]", err, re.M))
    note("mistakes rejected as recorded", code == 1 and err == want and codes == {named}, p.name)

sources = [lines(p.read_text(encoding="utf-8")) for p in EXAMPLES.rglob("*.ae")]
errors = [lines(p.read_text(encoding="utf-8")) for p in MISTAKES.glob("*.stderr")]

for name in ("SKILL.md", "reference.md"):
    text = (SKILL / name).read_text(encoding="utf-8")
    for lang, body in re.findall(r"^```(\w+)\n(.*?)^```", text, re.M | re.S):
        first = body.splitlines()[0]
        where = f"{name}: block starting {first!r}"
        if lang == "aether":
            note("code blocks found in an example", any(contains(s, lines(body)) for s in sources), where)
        elif lang == "text" and first.startswith("error["):
            note("error blocks that are real output", any(contains(e, lines(body)) for e in errors), where)
        elif lang == "text" and first.startswith("$ aether "):
            _, out, err = run(first.split()[2:], EXAMPLES)
            note("command blocks that are real output", lines(out + err) == lines(body)[1:], f"{where}\n{out}{err}")

table = (SKILL / "SKILL.md").read_text(encoding="utf-8").split("## Common mistakes")[1].split("\n## ")[0]
have = {p.name.split("-")[0].upper() for p in MISTAKES.glob("*.ae")}
for code in sorted(set(re.findall(r"E\d{4}", table))):
    note("codes in the table with a program", code in have, code)

for kind, (good, total) in counts.items():
    print(f"{good}/{total} {kind}")
for f in failures:
    print(f"FAILED {f}")
sys.exit(1 if failures else 0)
