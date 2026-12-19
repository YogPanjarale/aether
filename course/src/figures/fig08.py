"""Figures for chapter 8: the board, the OBC demo, CCSDS packets, the eclipse."""
from svg import *

# 1. Peripheral ownership tree ------------------------------------------------
s = Svg(760, 230)
s.title("board = SimSat.take(): every peripheral has one owner")
s.box(310, 40, 140, 36, "board: SimSat", fill=F_GREY, stroke=INK, mono=True, size=11)
kids = [("adc1: Adc", 40), ("uart1: Uart", 220), ("uart2: Uart", 400), ("pins: Gpio", 580)]
for name, x in kids:
    s.box(x, 110, 140, 34, name, fill=F_NAVY, stroke=NAVY, mono=True, size=10.5)
    s.arrow(380, 76, x + 70, 108)
for i, p in enumerate(["pa0", "…", "pa5", "…", "pb15"]):
    s.rect(560 + i * 38, 170, 34, 24, fill=F_TEAL if p == "pa5" else WHITE, stroke=TEAL, rx=0)
    s.text(577 + i * 38, 186, p, size=9.5, mono=True)
s.arrow(650, 144, 650, 168)
s.text(40, 175, "owns adc = board.adc1   → task sample", size=10.5, anchor="start", mono=True)
s.text(40, 195, "owns led = board.pins.pa5.into_output()", size=10.5, anchor="start", mono=True)
s.text(40, 218, "a second owner of the same path, or of a parent, is E0702", size=10.5, anchor="start", fill=RUST)
s.save("ownership-tree")

# 2. OBC architecture ------------------------------------------------------------
s = Svg(760, 400)
s.title("examples/obc: five tasks, four channels, one pool, three peripherals")
def task(x, y, name, sub, w=150):
    s.box(x, y, w, 50, name, sub=sub, fill=F_TEAL, stroke=TEAL, mono=True, size=11)
def chan(x, y, name, w=150):
    s.rect(x, y, w, 26, fill=F_OCHRE, stroke=OCHRE, rx=0)
    s.text(x + w / 2, y + 17, name, size=9.5, mono=True)
def per(x, y, name, w=100):
    s.box(x, y, w, 32, name, fill=F_GREY, stroke=INK, mono=True, size=10.5, dash="4 2")
per(30, 60, "adc1")
task(170, 50, "sample", "100 ms · D 20 ms · p3")
s.arrow(130, 76, 168, 76)
chan(370, 40, "readings (16, drop_oldest)", w=170)
chan(370, 88, "to_health (4, drop_oldest)", w=170)
s.arrow(320, 66, 368, 53)
s.arrow(320, 84, 368, 101)
task(590, 80, "health_check", "on to_health · D 50 ms · p4", w=160)
s.arrow(540, 101, 588, 105)
task(370, 160, "build_telemetry", "1 s · D 200 ms · p2", w=170)
s.path("M455,66 L560,66 L560,140 L470,140 L470,158", arrow=True)
s.box(600, 160, 150, 50, "frame_pool", sub="Pool<TelemetryFrame, 32>", fill=F_NAVY, stroke=NAVY, mono=True, size=10.5)
s.arrow(598, 185, 542, 185)
s.text(570, 178, "take", size=9, mono=True, fill=MUTED)
chan(370, 240, "frames (8, reject): Owned<…>", w=170)
s.arrow(455, 210, 455, 238)
task(370, 300, "downlink", "100 ms · p1", w=170)
s.arrow(455, 266, 455, 298)
per(600, 309, "uart1")
s.arrow(540, 325, 598, 325)
s.box(600, 352, 150, 34, "ground side", sub="decodes packets", fill=WHITE, stroke=INK, size=10.5)
s.arrow(650, 341, 650, 350)
per(30, 309, "uart2")
task(170, 300, "uplink", "100 ms · p1")
s.arrow(130, 325, 168, 325)
chan(170, 240, "modes (4)")
s.arrow(245, 298, 245, 268)
s.path("M320,253 L345,253 L345,185 L368,185", arrow=True)
s.text(80, 365, "ground sends SetMode up uart2", size=10, fill=MUTED)
s.save("obc-architecture")

# 3. CCSDS Housekeeping packet -----------------------------------------------------
s = Svg(760, 330)
s.title("Housekeeping as encoded by packet.ae: 16 bytes, big-endian")
bts = [0, 66, 192, 0, 0, 9, 1, 8, 100, 15, 110, 10, 0, 0, 24, 54]
W = 44
x0 = 28
groups = [(0, 2, "id: version 000, type 0,\nsec. header 0, APID 0x042", F_GREY), (2, 2, "flags 11,\nsequence count", F_GREY), (4, 2, "data length\n= 9 (bytes after − 1)", F_GREY),
          (6, 1, "op_mode\n1 = Nominal", F_NAVY), (7, 2, "temp: 0x0864\n= 2148 × 0.01 °C", F_NAVY), (9, 2, "battery: 0x0F6E\n= 3950 × 1 mV", F_NAVY),
          (11, 1, "samples\n10", F_NAVY), (12, 2, "faults\n0", F_NAVY), (14, 2, "CRC-16/\nCCITT-FALSE", F_OCHRE)]
for i, b in enumerate(bts):
    s.text(x0 + i * W + W / 2, 52, str(i), size=9, fill=MUTED)
for a, n, label, fill in groups:
    s.rect(x0 + a * W, 58, n * W, 34, fill=fill, stroke=INK, rx=0)
    for k in range(n):
        s.text(x0 + (a + k) * W + W / 2, 80, f"{bts[a + k]:02X}", size=11, mono=True)
    lx = x0 + a * W + n * W / 2
    gi = [g[0] for g in groups].index(a)
    s.text(lx, 116 + (34 if gi % 2 else 0), label, size=8.8, fill=INK)
s.text(x0 + 3 * W, 200, "primary header (6 B)", size=10.5, weight="600", fill=MUTED)
s.text(x0 + 10 * W, 200, "fields, DATA_SIZE = 8", size=10.5, weight="600", fill=NAVY)
s.text(x0 + 15 * W, 200, "CRC", size=10.5, weight="600", fill=OCHRE)
# bit layout of the first word
s.text(28, 236, "bytes 0–1, bit by bit:", size=10.5, anchor="start", weight="600")
bits = "0000000001000010"
fields = [(0, 3, "version"), (3, 1, "type"), (4, 1, "sec"), (5, 11, "APID = 0x042")]
BW = 40
for i, b in enumerate(bits):
    s.rect(28 + i * BW, 246, BW, 26, fill=WHITE, stroke=RULE, rx=0)
    s.text(28 + i * BW + BW / 2, 264, b, size=11, mono=True)
for a, n, label in fields:
    s.rect(28 + a * BW, 246, n * BW, 26, fill="none", stroke=INK, rx=0, sw=1.4)
    s.text(28 + a * BW + n * BW / 2, 292, label, size=10, fill=INK)
s.text(380, 318, "the sequence count (bytes 2–3, low 14 bits) goes up by one per encode: the second run printed 192, 1", size=9.5, fill=MUTED, italic=True)
s.save("ccsds")

# 4. The eclipse script --------------------------------------------------------------
s = Svg(760, 250)
s.title("test/eclipse.sim against the OBC: events above, what the run printed below")
x0, x1 = 60, 730
def X(t): return x0 + (x1 - x0) * t / 10
s.line(x0, 120, x1, 120, stroke=INK, sw=1.4)
for t in range(11):
    s.line(X(t), 115, X(t), 125, stroke=INK)
    s.text(X(t), 140, f"{t} s", size=9.5, fill=MUTED)
s.path(f"M{X(0)},60 L{X(2)},60 L{X(6)},96 L{X(10)},96", stroke=NAVY, sw=2)
s.text(X(1), 52, "battery 3.95 V", size=9.5, fill=NAVY)
s.text(X(8), 88, "≈ 3.2 V", size=9.5, fill=NAVY)
s.rect(X(5), 100, X(6) - X(5), 14, fill=F_RUST, stroke=RUST, rx=0, hatch="a")
s.text(X(5.5), 96, "uart1 down", size=9, fill=RUST)
s.rect(X(7), 100, X(7.25) - X(7), 14, fill=F_OCHRE, stroke=OCHRE, rx=0)
s.text(X(7.4), 74, "adc1 fails\n250 ms", size=9, fill=OCHRE)
evs = [(1.0, "frames 2\nby 1.001 s"), (5.0, "downlink failed:\nDisconnected"), (5.6, "LowBattery\nfrom 5.6 s"), (7.0, "ReadFailed,\nrestarting ×3")]
for i, (t, label) in enumerate(evs):
    s.line(X(t), 125, X(t), 160 + (i % 2) * 34, stroke=MUTED, dash="2 2")
    s.text(X(t), 172 + (i % 2) * 34, label, size=9.5, fill=INK)
s.text(395, 244, "no packet seq=5 reaches the ground: it was written while the link was down", size=9.5, fill=MUTED, italic=True)
s.save("eclipse")
