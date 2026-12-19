"""Figures for chapter 5: moves, borrows, pools, memory regions, list growth."""
from svg import *

# 1. Copy and move timeline ----------------------------------------------
s = Svg(760, 230)
s.title("Copy gives two values; a move hands one value on")
lines = ["let a = Frame {…}", "let b = a", "log b", "log a"]
for i, l in enumerate(lines):
    s.text(20, 70 + i * 36, f"{i + 1}  {l}", size=11, anchor="start", mono=True)
def life(x, y0, y1, label, color, fill, dash=None):
    s.rect(x, y0, 26, y1 - y0, fill=fill, stroke=color, dash=dash, rx=2)
    s.text(x + 13, y0 - 8, label, size=11, mono=True, fill=color, weight="600")
# move (right)
s.text(470, 34, "Frame (not Copy): a move", size=11.5, weight="600", fill=NAVY)
life(400, 58, 92, "a", NAVY, F_NAVY)
s.rect(400, 92, 26, 90, fill=WHITE, stroke=RULE, dash="3 3", rx=2)
s.text(432, 128, "moved\nout of a", size=10, anchor="start", fill=MUTED)
s.arrow(426, 88, 474, 100)
life(476, 94, 182, "b", NAVY, F_NAVY)
s.text(380, 178, "✗", size=16, fill=RUST)
s.text(520, 180, "line 4: E0301 use of moved value `a`", size=10.5, anchor="start", fill=RUST)
# copy (left)
s.text(230, 34, "Reading (Copy)", size=11.5, weight="600", fill=TEAL)
life(210, 58, 196, "a", TEAL, F_TEAL)
life(250, 94, 196, "b", TEAL, F_TEAL, dash="4 2")
s.text(230, 214, "both usable", size=10, fill=TEAL)
s.save("move-copy")

# 2. Lexical borrows ---------------------------------------------------------
s = Svg(760, 240)
s.title("A borrow bound with `let` lasts to the end of its block (M1 borrows are lexical)")
code = ["var xs = [1, 2, 3]", "let view = &xs", "xs[0] = 10", 'log.info("{view:?}")', "}"]
for i, l in enumerate(code):
    s.text(30, 64 + i * 32, l, size=11.5, anchor="start", mono=True)
s.rect(300, 76, 30, 120, fill=F_TEAL, stroke=TEAL)
s.text(315, 68, "&xs", size=10.5, mono=True, fill=TEAL)
s.text(345, 120, "shared borrow lives\nfrom here to the }", size=10.5, anchor="start", fill=TEAL)
s.rect(296, 114, 38, 22, fill=F_RUST, stroke=RUST, hatch="a")
s.text(520, 130, "assignment while borrowed → E0302", size=10.5, anchor="start", fill=RUST)
s.line(334, 125, 515, 125, stroke=RUST, dash="3 2")
s.text(380, 226, "rules: one &var, or any number of &; a borrowed value can't move or be assigned", size=10, fill=MUTED, italic=True)
s.save("borrow-lexical")

# 3. Pool slots ---------------------------------------------------------------
s = Svg(760, 230)
s.title("Pool<Frame, 4>: fixed slots, a free-slot bitmap, and Owned<Frame> handles")
s.rect(40, 50, 90, 120, fill=F_GREY, stroke=INK)
s.text(85, 68, "bitmap", size=10.5, weight="600")
for i, b in enumerate([1, 1, 0, 0]):
    s.rect(60, 78 + i * 22, 50, 18, fill=F_OCHRE if b else WHITE, stroke=OCHRE, rx=0)
    s.text(85, 91 + i * 22, str(b), size=10, mono=True)
for i in range(4):
    used = i < 2
    s.rect(180 + i * 130, 60, 120, 60, fill=F_NAVY if used else WHITE, stroke=NAVY, dash=None if used else "4 3", hatch=None)
    s.text(240 + i * 130, 85, f"slot {i}", size=10.5, weight="600")
    s.text(240 + i * 130, 104, "Frame" if used else "free", size=10, mono=True, fill=INK if used else MUTED)
for i, name in enumerate(["a: Owned<Frame>", "b: Owned<Frame>"]):
    s.box(180 + i * 130, 160, 120, 30, name, fill=F_TEAL, stroke=TEAL, mono=True, size=9.5, weight="normal")
    s.arrow(240 + i * 130, 160, 240 + i * 130, 122)
s.text(500, 175, "take(x) → Some(Owned) or None\ndrop(Owned) → the slot is free again", size=10.5, anchor="start", fill=INK)
s.text(380, 218, "size = N × size(T) + 8 × ⌈N / 64⌉ bytes, counted against @budget(pool = …)", size=10, fill=MUTED, italic=True)
s.save("pool")

# 4. Where memory lives -------------------------------------------------------
s = Svg(760, 280)
s.title("Where a program's memory is, and which report or budget counts it")
cols = [
    ("stack", "one per task (realtime)", ["each task's deepest call path", "locals, temporaries"], F_NAVY, NAVY, "@budget(stack) · E0501\nmeasured from LLVM frames"),
    ("static", "fixed at build time", ["channel buffers: N×size+16", "task state", "async frames"], F_TEAL, TEAL, "@budget(static) · E0505"),
    ("pools", "fixed slots", ["N × size(T)", "+ free-slot bitmap"], F_OCHRE, OCHRE, "@budget(pool) · E0502"),
    ("heaps", "native and web only", ["List, Text, HashMap, Box", "grows to its limit"], F_RUST, RUST, "limit per heap; no worst case\nMemoryFault.Exhausted / OutOfMemory"),
]
for i, (name, sub, items, fill, stroke, budget) in enumerate(cols):
    x = 20 + i * 185
    s.rect(x, 40, 175, 150, fill=fill, stroke=stroke, dash="5 3" if name == "heaps" else None)
    s.text(x + 87, 62, name, size=13, weight="600")
    s.text(x + 87, 80, sub, size=10, fill=MUTED)
    for k, it in enumerate(items):
        s.text(x + 87, 112 + k * 20, it, size=10, mono=False)
    s.text(x + 87, 216, budget, size=9.5, fill=stroke)
s.text(380, 268, "aether report memory prints the first three as tables, and lists heaps with their limits", size=10, fill=MUTED, italic=True)
s.save("memory-regions")

# 5. List growth ---------------------------------------------------------------
s = Svg(760, 200)
s.title("List<UInt64, in tiny>, limit 256 B: capacity doubles from 4")
caps = [4, 8, 16, 32, 64]
for i, c in enumerate(caps):
    y = 40 + i * 30
    w = c * 4.4
    ok = c * 8 <= 256
    s.rect(140, y, w, 22, fill=F_TEAL if ok else F_RUST, stroke=TEAL if ok else RUST, rx=0, hatch=None if ok else "a", dash=None if ok else "4 2")
    s.text(130, y + 16, f"cap {c}", size=10.5, anchor="end", mono=True)
    s.text(140 + w + 8, y + 16, f"{c * 8} B" + ("" if ok else "  > 256 B: MemoryFault.Exhausted (raise)"), size=10, anchor="start", fill=INK if ok else RUST)
s.save("list-growth")
