"""Figures for chapter 6: faults and effects."""
from svg import *

# 1. What happens on a fault ------------------------------------------------
s = Svg(760, 270)
s.title("A fault ends the activation; the task's policy decides what's next")
s.box(20, 50, 170, 44, "raise F.X", sub="or a runtime fault", fill=F_RUST, stroke=RUST, mono=True)
s.box(240, 50, 220, 44, "activation ends", sub="its own values are dropped", fill=F_GREY, stroke=INK)
s.arrow(190, 72, 238, 72)
s.box(510, 50, 230, 44, "recorded in fault_log", sub="a `fault` line is printed", fill=F_GREY, stroke=INK)
s.arrow(460, 72, 508, 72)
s.arrow(625, 94, 625, 120)
s.path("M625,120 L150,120 L150,140", arrow=True)
s.path("M625,120 L400,120 L400,140", arrow=True)
s.path("M625,120 L650,120 L650,140", arrow=True)
s.box(60, 142, 180, 62, "on fault restart", sub="state reset to initial values", fill=F_TEAL, stroke=TEAL, mono=True, size=11)
s.box(310, 142, 180, 62, "on fault ignore", sub="state kept", fill=F_TEAL, stroke=TEAL, mono=True, size=11, dash="4 2")
s.box(560, 142, 180, 62, "no clause", sub="the program stops", fill=F_RUST, stroke=RUST, size=11, hatch="a")
s.text(150, 228, "next release runs fresh", size=10, fill=MUTED)
s.text(400, 228, "next release carries on", size=10, fill=MUTED)
s.text(650, 228, "user faults: E0901 at check;\nruntime faults: exit code 1", size=10, fill=MUTED)
s.save("fault-flow")

# 2. Effects through calls ----------------------------------------------------
s = Svg(760, 250)
s.title("Effects flow up the call graph; bounded blocking adds up")
s.box(40, 190, 170, 40, "adc.read(ch)", sub="hw, block(50 us)", fill=F_OCHRE, stroke=OCHRE, mono=True, size=11)
s.box(40, 110, 170, 40, "read_volts (private)", sub="inferred: hw, block(50 us)", fill=F_GREY, stroke=INK, mono=True, size=10.5)
s.box(300, 110, 200, 40, "pub fn read", sub="declares: hw, block(100 us)", fill=F_NAVY, stroke=NAVY, mono=True, size=11)
s.box(300, 30, 200, 40, "task sample", sub="own blocking 100 us", fill=F_TEAL, stroke=TEAL, mono=True, size=11)
s.arrow(125, 188, 125, 152)
s.path("M210,130 L298,130", arrow=True)
s.text(255, 122, "× 2 calls", size=10, fill=MUTED)
s.arrow(400, 108, 400, 72)
s.text(560, 60, "schedule analysis:\nR = C + S + interference", size=10.5, anchor="start", fill=TEAL)
s.text(560, 120, "a pub fn's clause is checked:\ninferred more → E0401", size=10.5, anchor="start", fill=NAVY)
s.text(560, 190, "unbounded block in a task → E0402\nloop without bound → E0504", size=10.5, anchor="start", fill=RUST)
s.save("effects-flow")

# 3. Result or fault -----------------------------------------------------------
s = Svg(760, 210)
s.title("Two ways to report a problem")
s.box(30, 50, 330, 130, "", fill=F_NAVY, stroke=NAVY)
s.text(195, 72, "Result<T, E> / T?", size=13, weight="600", mono=True)
for i, t in enumerate(["a value the caller must look at", "passed up with ?", "the caller decides (match, if let)", "for expected outcomes: a bad byte,", "a full channel, a missing element"]):
    s.text(45, 98 + i * 17, "• " + t, size=10.5, anchor="start")
s.box(400, 50, 330, 130, "", fill=F_RUST, stroke=RUST)
s.text(565, 72, "@fault enum + raise", size=13, weight="600", mono=True)
for i, t in enumerate(["ends the whole activation", "handled by the task's on fault clause", "counted in fault_log", "for what the task can't carry on from:", "an implausible sensor, a low battery"]):
    s.text(415, 98 + i * 17, "• " + t, size=10.5, anchor="start")
s.arrow(360, 115, 398, 115)
s.text(380, 200, ".or_raise(F.X) turns an Err or None into a fault", size=10.5, mono=True, fill=INK)
s.save("result-or-fault")
