"""Figures for chapter 10: the page's runtime, the JavaScript boundary, the dashboard."""
from svg import *

# 1. A page's program --------------------------------------------------------------
s = Svg(760, 290)
s.title("aether build for a web page: a module, its loader, and their types")
s.box(20, 50, 170, 50, "clock.ae", sub="@profile(wasm_browser)", fill=F_GREY, stroke=INK, mono=True)
s.arrow(190, 75, 238, 75)
s.text(214, 66, "build", size=9.5, fill=MUTED)
s.box(240, 40, 150, 34, "clock.wasm", fill=F_NAVY, stroke=NAVY, mono=True, size=11)
s.box(240, 82, 150, 34, "clock.js (loader)", fill=F_TEAL, stroke=TEAL, mono=True, size=11)
s.box(240, 124, 150, 34, "clock.d.ts", fill=F_GREY, stroke=INK, mono=True, size=11, dash="4 2")
s.rect(450, 40, 290, 190, fill=WHITE, stroke=INK)
s.text(595, 60, "in the page (or in Node)", size=11, weight="600")
s.box(470, 72, 250, 40, "start(options)", sub="instantiate · call main", fill=F_TEAL, stroke=TEAL, mono=True, size=11)
s.box(470, 126, 250, 40, "aether_step()", sub="run released tasks; ms to the next", fill=F_NAVY, stroke=NAVY, mono=True, size=11)
s.box(470, 180, 250, 36, "setTimeout(step, ms)", fill=F_GREY, stroke=INK, mono=True, size=11)
s.arrow(595, 112, 595, 124)
s.arrow(595, 166, 595, 178)
s.path("M720,198 L735,198 L735,146 L722,146", arrow=True)
s.arrow(390, 99, 468, 92)
s.text(380, 262, "imports: aether.now(), aether.write(ptr, len), js.* functions   ·   exports: memory, main, aether_step, @export(js) functions", size=9.5, fill=MUTED, italic=True)
s.save("page-runtime")

# 2. The boundary -------------------------------------------------------------------------
s = Svg(760, 280)
s.title("What crosses between Aether and JavaScript")
rows = [("Int8 … Int32, UInt8 … UInt32", "number", True), ("Int64, UInt64", "bigint", True), ("Float32, Float64", "number", True),
        ("Bool", "boolean", True), ("Str", "string (copied)", True), ("&[T] of numbers (parameter)", "typed array", True),
        ("Volt and other quantities", "E1201: pass x.value_in(mV)", False), ("&var T, Owned<T>, Size", "E1201", False),
        ("structs, enums, Option, tuples", "E0190: not yet", False)]
for i, (a, j, ok) in enumerate(rows):
    y = 40 + i * 26
    s.rect(40, y, 300, 22, fill=F_NAVY if ok else F_RUST, stroke=NAVY if ok else RUST, rx=0, hatch=None if ok else "a")
    s.text(52, y + 15, a, size=10.5, anchor="start", mono=True)
    s.arrow(342, y + 11, 418, y + 11) if ok else s.text(380, y + 16, "✗", size=13, fill=RUST)
    s.rect(420, y, 300, 22, fill=F_OCHRE if ok else WHITE, stroke=OCHRE if ok else RUST, rx=0)
    s.text(432, y + 15, j, size=10.5, anchor="start", mono=True, fill=INK if ok else RUST)
s.text(190, 30, "Aether", size=11, weight="600", fill=NAVY)
s.text(570, 30, "JavaScript", size=11, weight="600", fill=OCHRE)
s.save("boundary")

# 3. The dashboard ---------------------------------------------------------------------------
s = Svg(760, 220)
s.title("examples/web/dashboard: the satellite's packets in a page")
s.box(20, 70, 170, 60, "aether sim", sub="--bridge 8090 (examples/obc)", fill=F_TEAL, stroke=TEAL, mono=True)
s.rect(300, 50, 200, 100, fill=F_NAVY, stroke=NAVY)
s.text(400, 70, "dashboard.wasm", size=12, weight="600", mono=True)
for i, t in enumerate(["task 1: net.ws, decode,", "show with web.dom", "task 2: Send → SetMode"]):
    s.text(400, 96 + i * 18, t, size=10)
s.box(590, 70, 150, 60, "the page", sub="#mode, #temp, #battery …", fill=F_OCHRE, stroke=OCHRE, size=11)
s.arrow(190, 90, 298, 90)
s.text(244, 82, "packets", size=9.5, fill=MUTED)
s.arrow(298, 118, 192, 118)
s.text(244, 134, "SetMode", size=9.5, fill=MUTED)
s.arrow(500, 100, 588, 100)
s.text(380, 190, "Housekeeping.decode is the satellite's own code, imported from obc through [dependencies]", size=10, fill=MUTED, italic=True)
s.save("dashboard")
