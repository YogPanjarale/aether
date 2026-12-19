"""Figures for chapter 2: sizes, quantities, temperatures, range types."""
from svg import *

# 1. Sizes of the built-in types ----------------------------------------
s = Svg(760, 330)
s.title("Built-in types on the host (x86-64): one square = one byte")
rows = [
    ("Bool", [(1, "b", F_NAVY)]),
    ("UInt8 / Int8", [(1, "", F_NAVY)]),
    ("UInt16 / Int16", [(2, "", F_NAVY)]),
    ("Int (= Int32), Float32", [(4, "", F_NAVY)]),
    ("Char", [(4, "code", F_TEAL)]),
    ("Volt, Celsius, … (Float32)", [(4, "base unit", F_OCHRE)]),
    ("Duration, Instant (Int64 ns)", [(8, "nanoseconds", F_OCHRE)]),
    ("Size, Int64, UInt64, Float64", [(8, "", F_NAVY)]),
    ("Str", [(8, "pointer", F_GREEN), (8, "length", F_GREEN)]),
    ("[UInt16; 3]", [(2, "[0]", F_NAVY), (2, "[1]", F_NAVY), (2, "[2]", F_NAVY)]),
]
U = 24
for i, (name, parts) in enumerate(rows):
    y = 40 + i * 28
    s.text(220, y + 16, name, size=10.5, anchor="end", mono=True)
    x = 232
    for n, label, fill in parts:
        for k in range(n):
            s.rect(x + k * U, y, U, 22, fill=fill, stroke=MUTED, rx=0, sw=0.6)
        s.rect(x, y, n * U, 22, fill="none", stroke=INK, rx=0, sw=1.2)
        if label:
            s.text(x + n * U / 2, y + 15, label, size=9.5, fill=INK)
        x += n * U
    total = sum(p[0] for p in parts)
    s.text(x + 8, y + 16, f"{total} B", size=10, anchor="start", fill=MUTED)
s.save("type-sizes")

# 2. Dimensions -----------------------------------------------------------
s = Svg(760, 280)
s.title("Quantities: + and − need the same quantity; × and ÷ combine dimensions")
def q(x, y, name, unit, w=120, fill=F_OCHRE, stroke=OCHRE):
    s.box(x, y, w, 44, name, sub=unit, fill=fill, stroke=stroke, size=12)
q(40, 50, "Volt", "V, mV")
q(40, 150, "Ampere", "A, mA")
q(300, 100, "Watt", "W, mW")
s.text(200, 125, "×", size=26, fill=INK)
s.arrow(160, 72, 296, 115)
s.arrow(160, 172, 296, 130)
q(470, 50, "Meter", "mm, m, km")
q(470, 150, "Duration", "ns … h (Int64 ns)")
q(630, 100, "MeterPerSecond", "m/s, km/s", w=124)
s.arrow(590, 72, 626, 112)
s.arrow(590, 172, 626, 132)
s.text(612, 92, "÷", size=20, fill=INK)
q(300, 205, "Hertz", "Hz, kHz, MHz")
s.text(200, 232, "1.0 ÷ 10 Hz = 100 ms", size=11.5, mono=True, fill=INK)
s.arrow(424, 227, 520, 195)
s.text(600, 238, "Volt + Ampere → E0203", size=11, mono=True, fill=RUST)
s.text(600, 256, "Meter × Meter → E0190 (no named area yet)", size=11, mono=True, fill=RUST)
s.save("dimensions")

# 3. Affine temperatures --------------------------------------------------
s = Svg(760, 210)
s.title("Celsius is a point on a scale; TempDelta (K) is a distance between points")
x0, x1 = 60, 720
def X(c): return x0 + (x1 - x0) * (c - 10) / 20
s.line(x0, 110, x1, 110, stroke=INK, sw=1.5)
for c in range(10, 31, 2):
    s.line(X(c), 105, X(c), 115, stroke=INK)
    s.text(X(c), 132, f"{c} °C", size=9.5, fill=MUTED)
for c, label in ((18.5, "morning\n18.5 degC"), (24.0, "noon\n24.0 degC"), (20.5, "evening\n20.5 °C")):
    s.circle(X(c), 110, 6, fill=F_NAVY, stroke=NAVY, sw=1.5)
    s.text(X(c), 62, label, size=10.5, fill=NAVY)
s.path(f"M{X(18.5)},150 L{X(24.0)},150", stroke=TEAL, sw=2, arrow=True)
s.text((X(18.5) + X(24)) / 2, 168, "noon − morning = 5.5 K", size=10.5, mono=True, fill=TEAL)
s.path(f"M{X(24.0)},182 L{X(20.5)},182", stroke=TEAL, sw=2, arrow=True, dash="5 3")
s.text((X(24) + X(20.5)) / 2, 198, "noon − 3.5 K", size=10.5, mono=True, fill=TEAL)
s.text(640, 175, "point + point: E0203", size=11, mono=True, fill=RUST)
s.save("affine")

# 4. Range types ----------------------------------------------------------
s = Svg(760, 230)
s.title("A value converts into `UInt8 range 0..=100` only if its known interval fits")
x0, x1 = 230, 560
def X(v): return x0 + (x1 - x0) * v / 255
def bar(y, lo, hi, label, ok, note):
    s.text(220, y + 13, label, size=10.5, anchor="end", mono=True)
    s.rect(X(lo), y, X(hi) - X(lo), 18, fill=F_GREEN if ok else F_RUST, stroke=GREEN if ok else RUST, hatch=None if ok else "a", rx=1)
    s.text(X(hi) + 6, y + 13, note, size=10, anchor="start", fill=GREEN if ok else RUST)
s.rect(X(0), 36, X(100) - X(0), 160, fill=F_TEAL, stroke=TEAL, dash="4 3", opacity=0.5)
s.text(X(50), 50, "Percent: 0..=100", size=11, weight="600", fill=TEAL)
bar(62, 0, 255, "raw: UInt8", False, "0..255 → E0802")
bar(92, 0, 100, "raw % 101", True, "0..=100 → fits")
bar(122, 50, 50, "50", True, "constant → fits")
bar(152, 0, 255, "raw, inside if raw <= 100", False, "tests don't narrow → E0802")
for v in (0, 50, 100, 150, 200, 255):
    s.text(X(v), 214, str(v), size=9.5, fill=MUTED)
s.save("range-types")
