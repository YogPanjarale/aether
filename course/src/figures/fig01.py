"""Figures for chapter 1: the pipeline, a diagnostic's anatomy, the commands."""
from svg import *

# 1. The compile pipeline -------------------------------------------------
s = Svg(760, 330)
s.title("From source to a running program")
stages = [("source", ".ae files", F_GREY, MUTED), ("tokens", "lexer", F_NAVY, NAVY), ("AST", "parser", F_NAVY, NAVY),
          ("resolved", "modules, names", F_NAVY, NAVY), ("typed AST", "type checker", F_TEAL, TEAL),
          ("analyses", "moves, effects,\nbudgets, schedule", F_TEAL, TEAL), ("AIR", "lowering", F_OCHRE, OCHRE),
          ("LLVM IR", "inkwell", F_OCHRE, OCHRE)]
x = 14
for i, (name, sub, fill, stroke) in enumerate(stages):
    s.box(x, 50, 80, 56, name, fill=fill, stroke=stroke, size=11.5)
    s.text(x + 40, 124, sub, size=9.5, fill=MUTED)
    if i < len(stages) - 1:
        s.arrow(x + 80, 78, x + 93, 78)
    x += 93
s.text(14, 160, "aether check stops after the analyses: it never runs LLVM (so it can't measure stacks)", size=10, anchor="start", fill=INK, italic=True)
s.line(14 + 93 * 0, 168, 14 + 93 * 6 - 13, 168, stroke=TEAL, sw=2)
s.text(14 + 93 * 3, 182, "aether check", size=10, weight="600", fill=TEAL, mono=True)
s.line(14, 194, 14 + 93 * 8 - 13, 194, stroke=OCHRE, sw=2, dash="5 3")
s.text(14 + 93 * 4, 208, "aether build · aether sim · aether report memory (stack sizes come from LLVM's frames)", size=10, fill=OCHRE, mono=False)
# outputs
s.arrow(14 + 93 * 7 + 40, 106, 14 + 93 * 7 + 40, 235)
s.box(560, 235, 186, 34, "object file + runtime (lld)", fill=F_GREY, stroke=INK, size=10.5, weight="normal")
outs = [("simulator program", "SimSat, realtime"), ("Linux program", "@profile(native)"), (".elf / .uf2", "Shrike-Lite"), (".wasm + .js + .d.ts", "@profile(wasm_browser)")]
x = 14
for name, sub in outs:
    s.box(x, 282, 128, 40, name, sub=sub, fill=WHITE, stroke=NAVY, size=10.5)
    x += 136
s.line(560, 252, 300, 252, stroke=INK)
for i in range(4):
    s.arrow(78 + 136 * i, 252, 78 + 136 * i, 281)
s.line(78, 252, 560, 252, stroke=INK)
s.save("pipeline")

# 2. Anatomy of a diagnostic ---------------------------------------------
s = Svg(760, 250)
s.title("Reading a diagnostic")
lines = [
    ("error[E0111]: cannot find `totl` in this scope", RUST),
    (" --> typo.ae:7:9", INK),
    ("  |", MUTED),
    ("7 |         totl += 1", INK),
    ("  |         ^^^^ not found", RUST),
    ("  |", MUTED),
    ("help: a similar name exists: `total`", TEAL),
]
s.rect(20, 34, 380, 170, fill="#fbfaf4", stroke=RULE)
for i, (t, c) in enumerate(lines):
    s.text(32, 58 + i * 21, t, size=11.5, anchor="start", mono=True, fill=c)
notes = [(58, "headline: severity, code, message"), (79, "file : line : column (from 1)"),
         (121, "the source line, with its number"), (142, "^ marks the primary label; - marks a secondary one"),
         (184, "note: and help: lines come last")]
for y, t in notes:
    s.line(404, y - 4, 440, y - 4, stroke=MUTED, dash="3 2")
    s.text(446, y, t, size=11, anchor="start", fill=INK)
s.text(380, 232, "aether explain E0111 prints a longer explanation of any code", size=10.5, fill=MUTED, italic=True)
s.save("diagnostic")

# 3. The commands --------------------------------------------------------
s = Svg(760, 300)
s.title("The aether commands, and what each gives you")
cmds = [
    ("aether check", "errors only, fast", NAVY),
    ("aether sim", "run on the simulator", TEAL),
    ("aether build", "a program, module or image", TEAL),
    ("aether report memory", "stack, pools, static", OCHRE),
    ("aether report schedule", "response times", OCHRE),
    ("aether report assumptions", "what's taken on trust", OCHRE),
    ("aether report size", "a page's download", OCHRE),
    ("aether explain E0702", "what a code means", NAVY),
    ("aether fmt", "one layout for every file", NAVY),
    ("aether new name", "a project skeleton", NAVY),
    ("aether query …", "for editors (JSON)", NAVY),
    ("aether flash / monitor", "the Shrike-Lite board", MUTED),
]
for i, (c, d, col) in enumerate(cmds):
    col_x = 20 + (i // 6) * 370
    y = 44 + (i % 6) * 40
    fill = {NAVY: F_NAVY, TEAL: F_TEAL, OCHRE: F_OCHRE, MUTED: F_GREY}[col]
    s.rect(col_x, y, 190, 30, fill=fill, stroke=col, dash="4 2" if col == MUTED else None)
    s.text(col_x + 8, y + 19, c, size=11, anchor="start", mono=True, fill=INK)
    s.text(col_x + 200, y + 19, d, size=11, anchor="start", fill=INK)
s.text(380, 290, "outline: dashed = needs the board (not run in this course)", size=9.5, fill=MUTED, italic=True)
s.save("commands")

# 4. Two tasks on a timeline ---------------------------------------------
s = Svg(760, 170)
s.title("two-tasks.ae: releases on simulated time (1 s run)")
x0, x1 = 90, 730
def X(ms): return x0 + (x1 - x0) * ms / 1000
for ms in range(0, 1001, 250):
    s.line(X(ms), 40, X(ms), 130, stroke=RULE, dash="2 2")
    s.text(X(ms), 148, f"{ms} ms", size=10, fill=MUTED)
s.text(80, 72, "fast", size=11, anchor="end", mono=True)
s.text(80, 112, "slow", size=11, anchor="end", mono=True)
for ms in (0, 250, 500, 750):
    s.rect(X(ms), 58, 10, 22, fill=F_TEAL, stroke=TEAL)
    s.text(X(ms) + 14, 74, "tick", size=10, anchor="start", fill=TEAL)
for ms in (0, 500):
    s.rect(X(ms) + 3, 98, 10, 22, fill=F_OCHRE, stroke=OCHRE, hatch="a")
    s.text(X(ms) + 17, 114, "tock", size=10, anchor="start", fill=OCHRE)
s.text(400, 164, "each activation is a few tens of nanoseconds in the cost model; bars are not to scale", size=9.5, fill=MUTED, italic=True)
s.save("two-tasks")
