"""Figures for chapter 4: struct and enum layout, dyn and vtables, slots."""
from svg import *

U = 34

def bytes_row(s, x, y, cells, label, total):
    """cells: list of (nbytes, text, kind) with kind field|pad|tag."""
    s.text(x - 10, y + 17, label, size=11, anchor="end", mono=True)
    cx = x
    for n, t, kind in cells:
        fill = {"field": F_NAVY, "pad": WHITE, "tag": F_OCHRE, "pay": F_TEAL}[kind]
        hatch = "a" if kind == "pad" else None
        for k in range(n):
            s.rect(cx + k * U, y, U, 26, fill=fill, stroke=RULE, rx=0, sw=0.6, hatch=hatch)
        s.rect(cx, y, n * U, 26, fill="none", stroke=INK, rx=0, sw=1.2)
        if t:
            s.text(cx + n * U / 2, y + 17, t, size=10.5, mono=True)
        cx += n * U
    s.text(cx + 8, y + 17, total, size=10.5, anchor="start", fill=MUTED)

# 1. Struct layout ---------------------------------------------------------
s = Svg(760, 230)
s.title("Fields stay in declaration order, aligned, with padding (hatched)")
for i in range(12):
    s.text(170 + i * U + U / 2, 46, str(i), size=9, fill=MUTED)
bytes_row(s, 170, 52, [(1, "a", "field"), (3, "", "pad"), (4, "b", "field"), (1, "c", "field"), (3, "", "pad")], "Mixed", "12 B")
bytes_row(s, 170, 96, [(4, "b", "field"), (1, "a", "field"), (1, "c", "field"), (2, "", "pad")], "Sorted", "8 B")
s.text(380, 160, "struct Mixed  { a: UInt8; b: UInt32; c: UInt8 }", size=11, mono=True)
s.text(380, 180, "struct Sorted { b: UInt32; a: UInt8; c: UInt8 }", size=11, mono=True)
s.text(380, 210, "sizes read from `aether report memory` (sizes.ae): channel of 1 = size + 16 B", size=10, fill=MUTED, italic=True)
s.save("struct-layout")

# 2. Enum layout -----------------------------------------------------------
s = Svg(760, 240)
s.title("An enum is a tag, then the largest payload at its alignment")
for i in range(16):
    s.text(170 + i * U / 1.5 + U / 3, 46, str(i), size=8.5, fill=MUTED)
U2 = U / 1.5
def row(y, cells, label, total):
    s.text(160, y + 17, label, size=10.5, anchor="end", mono=True)
    cx = 170
    for n, t, kind in cells:
        fill = {"pay": F_TEAL, "pad": WHITE, "tag": F_OCHRE}[kind]
        for k in range(n):
            s.rect(cx + k * U2, y, U2, 26, fill=fill, stroke=RULE, rx=0, sw=0.6, hatch="a" if kind == "pad" else None)
        s.rect(cx, y, n * U2, 26, fill="none", stroke=INK, rx=0, sw=1.2)
        if t:
            s.text(cx + n * U2 / 2, y + 17, t, size=10, mono=True)
        cx += n * U2
    s.text(cx + 8, y + 17, total, size=10, anchor="start", fill=MUTED)
row(52, [(1, "tag", "tag"), (7, "", "pad"), (8, "Turn(Float64)", "pay")], "Cmd", "16 B")
row(92, [(1, "tag", "tag"), (7, "", "pad"), (2, "Go", "pay"), (6, "", "pad")], "Cmd.Go(7)", "same 16 B")
row(132, [(1, "tag", "tag"), (3, "", "pad"), (4, "UInt32", "pay")], "UInt32?", "8 B")
s.text(380, 190, "enum Cmd { Stop; Go(UInt16); Turn(Float64) }", size=11, mono=True)
s.text(380, 212, "Option and Result are enums too, with a UInt8 tag", size=10, fill=MUTED, italic=True)
s.save("enum-layout")

# 3. Static and dynamic dispatch ------------------------------------------
s = Svg(760, 290)
s.title("Bounds are resolved when building; &dyn chooses at run time")
s.box(20, 50, 220, 40, "total<T: Shape>(xs: &[T])", fill=F_NAVY, stroke=NAVY, mono=True, size=10.5)
s.box(20, 130, 220, 34, "total<Square>", fill=F_GREY, stroke=INK, mono=True, size=10.5)
s.box(20, 180, 220, 34, "total<Rect>", fill=F_GREY, stroke=INK, mono=True, size=10.5)
s.arrow(130, 90, 130, 128)
s.path("M240,70 L270,70 L270,197 L242,197", arrow=True)
s.text(130, 240, "one copy per type argument;\ncalls go straight to Square.area", size=10, fill=MUTED)
# dyn
s.text(530, 46, "&dyn Shape = two addresses (16 B)", size=11, weight="600", fill=TEAL)
s.rect(400, 60, 90, 30, fill=F_TEAL, stroke=TEAL, rx=0)
s.text(445, 80, "data", size=10.5, mono=True)
s.rect(490, 60, 90, 30, fill=F_TEAL, stroke=TEAL, rx=0)
s.text(535, 80, "vtable", size=10.5, mono=True)
s.box(380, 140, 130, 34, "Square { side: 4 }", fill=F_NAVY, stroke=NAVY, mono=True, size=10)
s.arrow(445, 90, 445, 138)
s.rect(560, 130, 180, 110, fill=WHITE, stroke=INK)
s.text(650, 148, "vtable for Square as Shape", size=10, weight="600")
for i, t in enumerate(["drop, size, align", "area → Square.area", "name → Square.name"]):
    s.rect(568, 156 + i * 26, 164, 22, fill=F_OCHRE, stroke=OCHRE, rx=0)
    s.text(650, 171 + i * 26, t, size=10, mono=True)
s.path("M535,90 L535,110 L650,110 L650,128", arrow=True)
s.text(560, 262, "s.area() loads the method from the table", size=10, fill=MUTED)
s.save("dispatch")

# 4. Slot layout -----------------------------------------------------------
s = Svg(760, 170)
s.title("Slot<dyn Sensor, 16>: a vtable address and 16 bytes held in place (24 B)")
s.rect(120, 50, 120, 34, fill=F_OCHRE, stroke=OCHRE, rx=0)
s.text(180, 72, "vtable (8 B)", size=10.5, mono=True)
s.rect(240, 50, 240, 34, fill=F_TEAL, stroke=TEAL, rx=0)
s.text(360, 72, "value, up to 16 B", size=10.5, mono=True)
s.rect(240, 100, 100, 26, fill=F_NAVY, stroke=NAVY, rx=0)
s.text(290, 118, "Thermistor 4 B", size=9.5, mono=True)
s.rect(240, 132, 160, 26, fill=F_NAVY, stroke=NAVY, rx=0)
s.text(320, 150, "Counter 8 B", size=9.5, mono=True)
s.rect(500, 100, 240, 26, fill=F_RUST, stroke=RUST, rx=0, hatch="a")
s.text(620, 118, "Big 32 B → E0506", size=10, mono=True, fill=RUST)
s.text(620, 150, "no heap: works on every profile", size=10, fill=MUTED)
s.save("slot")
