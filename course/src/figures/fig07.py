"""Figures for chapter 7: channels, schedules, response-time analysis, preemption."""
from svg import *

# 1. Channel dataflow ----------------------------------------------------------
s = Svg(760, 200)
s.title("A channel: one sending task, one receiving task, a fixed buffer")
s.box(30, 70, 150, 50, "produce", sub="every 100 ms", fill=F_TEAL, stroke=TEAL, mono=True)
s.box(580, 70, 150, 50, "consume", sub="every 300 ms", fill=F_TEAL, stroke=TEAL, mono=True)
for i in range(4):
    filled = i < 3
    s.rect(270 + i * 50, 75, 46, 40, fill=F_OCHRE if filled else WHITE, stroke=OCHRE, rx=0, dash=None if filled else "3 2")
    s.text(293 + i * 50, 100, ["2", "3", "4", ""][i], size=11, mono=True)
s.text(370, 62, "nums: capacity 4, overflow = drop_oldest", size=10.5, mono=True)
s.arrow(180, 95, 266, 95)
s.text(222, 88, "tx.send", size=10, mono=True, fill=MUTED)
s.arrow(472, 95, 576, 95)
s.text(525, 88, "rx.drain()", size=10, mono=True, fill=MUTED)
s.text(380, 150, "each endpoint belongs to one task (E0601); one type travels (E0602)", size=10.5, fill=INK)
s.text(380, 170, "static memory: N × size(T) + 16 B, here 4 × 4 + 16 = 32 B", size=10, fill=MUTED, italic=True)
s.save("channel")

# 2. Overflow policies ---------------------------------------------------------
s = Svg(760, 230)
s.title("When the buffer is full and a 5th item arrives")
def buf(x, y, items, note, color, newcome, refused=False):
    for i, it in enumerate(items):
        s.rect(x + i * 40, y, 36, 32, fill=F_OCHRE, stroke=OCHRE, rx=0)
        s.text(x + 18 + i * 40, y + 21, it, size=11, mono=True)
    s.text(x - 12, y + 21, newcome, size=11, anchor="end", mono=True, fill=color)
    s.text(x + 175, y + 21, note, size=10.5, anchor="start", fill=color)
s.text(120, 48, "drop_oldest", size=11.5, weight="600", mono=True, anchor="start")
buf(140, 58, ["2", "3", "4", "5"], "1 is dropped; send gives ()", TEAL, "5 →")
s.text(120, 118, "reject", size=11.5, weight="600", mono=True, anchor="start")
buf(140, 128, ["1", "2", "3", "4"], "send gives Err(Full(5)): the item comes back", OCHRE, "5 ✗")
s.text(120, 188, "block", size=11.5, weight="600", mono=True, anchor="start")
buf(140, 198, ["1", "2", "3", "4"], "send waits for room: effect `block` (E0402 in a task)", RUST, "5 …")
s.save("overflow")

# 3. Gantt chart for schedule.ae -------------------------------------------------
s = Svg(760, 260)
s.title("schedule.ae, worst case: all three released together at 0 (fixed priorities, preemptive)")
x0, x1 = 110, 730
def X(ms): return x0 + (x1 - x0) * ms / 20
rows = {"fast": 60, "middle": 110, "slow": 160}
for name, y in rows.items():
    s.text(100, y + 17, name, size=11, anchor="end", mono=True)
for ms in range(0, 21):
    s.line(X(ms), 50, X(ms), 195, stroke=RULE, sw=0.6)
    if ms % 2 == 0:
        s.text(X(ms), 212, f"{ms}", size=9.5, fill=MUTED)
s.text(420, 228, "time (ms)", size=10, fill=MUTED)
runs = [("fast", 0, 1), ("middle", 1, 3), ("slow", 3, 5), ("fast", 5, 6), ("slow", 6, 8), ("fast", 10, 11), ("middle", 11, 13), ("fast", 15, 16)]
style = {"fast": (F_TEAL, TEAL, None), "middle": (F_NAVY, NAVY, "b"), "slow": (F_OCHRE, OCHRE, "a")}
for name, a, b in runs:
    f, st, h = style[name]
    s.rect(X(a), rows[name], X(b) - X(a), 24, fill=f, stroke=st, rx=0, hatch=h)
for name, rel in (("fast", [0, 5, 10, 15]), ("middle", [0, 10]), ("slow", [0])):
    for r in rel:
        s.line(X(r), rows[name] - 6, X(r), rows[name] + 30, stroke=INK, sw=1.4)
s.path(f"M{X(5)},{rows['slow'] + 12} L{X(6)},{rows['slow'] + 12}", stroke=RUST, dash="3 2")
s.text(X(5.5), rows['slow'] + 42, "preempted", size=9.5, fill=RUST)
s.path(f"M{X(0)},{rows['slow'] + 34} L{X(8)},{rows['slow'] + 34}", stroke=INK, arrow=True)
s.text(X(4), 250, "slow's response R = 8 ms (deadline 20 ms)", size=10.5, weight="600", fill=INK)
s.text(X(13), 82, "| = release", size=9.5, fill=MUTED)
s.save("gantt")

# 4. Response-time iteration -----------------------------------------------------
s = Svg(760, 240)
s.title("Response-time analysis for `slow`: iterate until R stops changing")
s.text(380, 48, "R(n+1) = C + S + Σ over higher priority j of ⌈R(n) / Tj⌉ × (Cj + Sj)", size=11.5, mono=True)
hdr = ["n", "R(n)", "⌈R/5⌉ × 1 (fast)", "⌈R/10⌉ × 2 (middle)", "R(n+1)"]
data = [["0", "4", "1", "2", "7"], ["1", "7", "2", "2", "8"], ["2", "8", "2", "2", "8  (stable)"]]
xs = [80, 160, 300, 470, 620]
for x, h in zip(xs, hdr):
    s.text(x, 84, h, size=10.5, weight="600", fill=NAVY)
s.line(40, 92, 720, 92, stroke=NAVY)
for i, row in enumerate(data):
    for x, v in zip(xs, row):
        s.text(x, 116 + i * 26, v, size=11, mono=True, fill=GREEN if "stable" in v else INK)
s.text(380, 206, "C = 4 ms (@wcet), S = 0; fast: C 1 ms, T 5 ms; middle: C 2 ms, T 10 ms", size=10.5, fill=MUTED)
s.text(380, 226, "with deadline 6 ms instead, R = 8 ms > 6 ms → E0603 (deadline-miss.ae)", size=10.5, fill=RUST)
s.save("rta")

# 5. The preemption trace -----------------------------------------------------
s = Svg(760, 200)
s.title("preemption.ae under --trace: fast preempts slow at a loop iteration")
x0, x1 = 90, 730
def X(ms): return x0 + (x1 - x0) * ms / 6
s.text(80, 72, "fast", size=11, anchor="end", mono=True)
s.text(80, 122, "slow", size=11, anchor="end", mono=True)
for ms in range(0, 7):
    s.line(X(ms), 50, X(ms), 145, stroke=RULE, dash="2 2")
    s.text(X(ms), 162, f"{ms} ms", size=10, fill=MUTED)
for ms in (0, 2, 4):
    s.rect(X(ms), 58, 6, 22, fill=TEAL, stroke=TEAL, rx=0)
for a, b in ((0.0, 2.0), (2.0, 4.0), (4.0, 4.2)):
    s.rect(X(a) + 6, 108, X(b) - X(a) - 6, 22, fill=F_OCHRE, stroke=OCHRE, rx=0, hatch="a")
s.text(X(2) + 4, 100, "preempted / resumed", size=9.5, anchor="start", fill=RUST)
s.text(X(4.2) + 4, 124, "end, response 4.2 ms", size=9.5, anchor="start", fill=INK)
s.text(410, 186, "fast's activations take 20 ns in the cost model: drawn wider to be seen", size=9.5, fill=MUTED, italic=True)
s.save("preemption")
