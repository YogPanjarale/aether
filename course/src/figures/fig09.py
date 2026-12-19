"""Figures for chapter 9: the event loop, async frames, par, cores, the ground station."""
from svg import *

# 1. The event loop ------------------------------------------------------------------
s = Svg(760, 300)
s.title("A native program on Linux: one thread, one event loop")
s.box(280, 40, 200, 44, "pick what's ready", sub="highest priority, earliest release", fill=F_NAVY, stroke=NAVY, size=11.5)
s.box(520, 120, 220, 54, "run a real-time activation", sub="to completion (no preemption)", fill=F_TEAL, stroke=TEAL, size=11)
s.box(520, 200, 220, 54, "poll an async task", sub="until it awaits, returns or raises", fill=F_TEAL, stroke=TEAL, size=11, dash="4 2")
s.box(20, 156, 240, 72, "epoll_wait", sub="timerfd: next release · sockets ·\neventfd: other cores", fill=F_GREY, stroke=INK, mono=True, size=12)
s.arrow(480, 62, 600, 118)
s.arrow(480, 70, 560, 198)
s.path("M520,150 L400,150 L400,100 L380,86", arrow=True)
s.path("M520,228 L400,228 L400,150", stroke=INK)
s.path("M280,62 L140,62 L140,158", arrow=True)
s.text(150, 100, "nothing ready", size=10, anchor="start", fill=MUTED)
s.path("M260,200 L300,200 L300,86", arrow=True)
s.text(310, 180, "woken", size=10, anchor="start", fill=MUTED)
s.text(380, 284, "the same loop runs web pages (driven by setTimeout instead of epoll); on the simulator, tasks are preempted", size=9.5, fill=MUTED, italic=True)
s.save("event-loop")

# 2. Async frame --------------------------------------------------------------------------
s = Svg(760, 280)
s.title("An async function is a state machine; its frame lives inside its caller's")
s.rect(30, 50, 300, 200, fill=F_NAVY, stroke=NAVY)
s.text(180, 70, "task a's frame (static memory)", size=11, weight="600")
for i, t in enumerate(["state number", "live locals: i, buf[100]"]):
    s.rect(46, 82 + i * 30, 268, 24, fill=WHITE, stroke=RULE, rx=0)
    s.text(180, 99 + i * 30, t, size=10.5, mono=True)
s.rect(46, 150, 268, 86, fill=F_TEAL, stroke=TEAL)
s.text(180, 168, "settle's frame", size=10.5, weight="600")
for i, t in enumerate(["state number", "d, start"]):
    s.rect(62, 176 + i * 28, 236, 22, fill=WHITE, stroke=RULE, rx=0)
    s.text(180, 192 + i * 28, t, size=10, mono=True)
# states
states = [("0: start", 380, 60), ("1: wait_until(start + d)", 380, 130), ("2: return now − start", 380, 200)]
for name, x, y in states:
    s.box(x, y, 250, 38, name, fill=F_OCHRE, stroke=OCHRE, mono=True, size=10.5, weight="normal")
s.arrow(505, 98, 505, 128)
s.arrow(505, 168, 505, 198)
s.path("M630,149 L680,149 L680,120 L640,120 L640,138", stroke=INK, arrow=True)
s.text(700, 112, "not yet:\nSuspend", size=10, fill=MUTED)
s.text(380, 268, "frame sizes are known when building: report memory lists them as `async frame`", size=10, fill=MUTED, italic=True)
s.save("async-frame")

# 3. par for ------------------------------------------------------------------------------
s = Svg(760, 220)
s.title("par for x in &var xs: indices shared among threads; each changes its own element")
for i in range(8):
    s.rect(60 + i * 60, 60, 56, 32, fill=F_NAVY, stroke=NAVY, rx=0)
    s.text(88 + i * 60, 81, f"xs[{i}]", size=10.5, mono=True)
thr = [(0, 3, F_TEAL, None), (3, 6, F_OCHRE, "a"), (6, 8, F_GREEN, "b")]
for k, (a, b, f, h) in enumerate(thr):
    s.rect(60 + a * 60, 120, (b - a) * 60 - 4, 30, fill=f, stroke=INK, rx=0, hatch=h)
    s.text(60 + (a + b) * 30, 140, f"thread {k}" + (" (the caller's)" if k == 0 else ""), size=10)
    for i in range(a, b):
        s.arrow(88 + i * 60, 120, 88 + i * 60, 94)
s.text(560, 75, "which thread runs which\nindex isn't defined", size=10, anchor="start", fill=MUTED)
s.text(380, 182, "allowed: read anything, change your own element or locals", size=10.5, fill=GREEN)
s.text(380, 202, "refused: sum += x (E1502) · channels (E1501) · .await (E1507) · return (E1506)", size=10.5, fill=RUST)
s.save("par")

# 4. Cores and PerCore channels ----------------------------------------------------------
s = Svg(760, 300)
s.title("ThreadPerCore<cores = 3>: a process per core, a channel per core in shared memory")
for i in range(3):
    x = 30 + i * 245
    s.rect(x, 50, 220, 150, fill=F_NAVY, stroke=NAVY, dash=None if i == 0 else "5 3")
    s.text(x + 110, 70, f"core {i}" + (" (first: watches the rest)" if i == 0 else " (forked)"), size=10.5, weight="600")
    s.box(x + 20, 84, 180, 34, "pass: own copy", fill=F_TEAL, stroke=TEAL, mono=True, size=10.5)
    s.text(x + 110, 140, "own heaps, own state", size=10, fill=MUTED)
    s.text(x + 110, 160, "event loop + eventfd", size=10, mono=True)
    s.rect(x + 40, 230, 140, 30, fill=F_OCHRE, stroke=OCHRE, rx=0)
    s.text(x + 110, 250, f"hops.of({i})", size=10.5, mono=True)
    s.arrow(x + 110, 228, x + 110, 202)
s.rect(20, 220, 720, 50, fill="none", stroke=OCHRE, dash="4 3")
s.text(380, 290, "shared memory mapped before the fork: items are copied in and out, so they must be plain data (E0407)", size=10, fill=MUTED, italic=True)
for i in range(3):
    j = (i + 1) % 3
    x = 30 + i * 245 + 200
    tx = 30 + j * 245 + 80
    if j > i:
        s.path(f"M{x},110 C{x + 30},110 {tx - 20},210 {tx},228", arrow=True, stroke=INK)
s.path("M520,110 C460,300 100,300 110,262", arrow=True, stroke=INK, dash="3 2")
s.save("cores")

# 5. The ground station ---------------------------------------------------------------------
s = Svg(760, 230)
s.title("examples/native/ground: between the simulated satellite and the dashboard")
s.box(20, 80, 150, 60, "aether sim", sub="--link 8091 (real time)", fill=F_TEAL, stroke=TEAL, mono=True)
s.rect(260, 60, 220, 100, fill=F_NAVY, stroke=NAVY)
s.text(370, 78, "ground (Linux)", size=12, weight="600", mono=True)
for i, t in enumerate(["downlink: frame, decode, store", "serve: pages on 8090", "forward: packets to the page"]):
    s.text(370, 102 + i * 18, t, size=9.5, mono=True)
s.box(570, 40, 170, 50, "telemetry.ccsds", sub="each packet synced (Durable)", fill=F_GREY, stroke=INK, mono=True, size=10.5)
s.box(570, 130, 170, 50, "dashboard page", sub="net.ws, web.dom", fill=F_OCHRE, stroke=OCHRE, mono=True, size=10.5)
s.arrow(170, 100, 258, 100)
s.text(214, 92, "bytes", size=9.5, fill=MUTED)
s.arrow(258, 122, 172, 122)
s.text(214, 136, "SetMode", size=9.5, fill=MUTED)
s.arrow(480, 80, 568, 65)
s.arrow(480, 140, 568, 150)
s.arrow(568, 166, 482, 152)
s.text(380, 205, "the packets are the satellite's own `Housekeeping`, imported through [dependencies]", size=10, fill=MUTED, italic=True)
s.save("ground")
