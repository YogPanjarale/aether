"""A small SVG drawing helper for the course's figures.

Every figure is drawn by a script in this folder (fig01.py, fig02.py, ...),
which writes svg/<name>.svg. The palette is restrained, and shapes also
differ by outline (solid, dashed) or hatching, so colour is never the only
way to tell things apart.
"""
from html import escape
from pathlib import Path

OUT = Path(__file__).resolve().parent / "svg"

INK = "#1d2430"
MUTED = "#5b6472"
NAVY = "#1f3a5f"
TEAL = "#23727f"
OCHRE = "#a66a12"
RUST = "#a23b2a"
GREEN = "#2a6f55"
RULE = "#c4cbd4"
# Light fills that go with each colour.
F_NAVY = "#e6edf5"
F_TEAL = "#e1f0f1"
F_OCHRE = "#f8eedb"
F_RUST = "#f7e4df"
F_GREEN = "#e3f0ea"
F_GREY = "#f0f1f3"
WHITE = "#ffffff"

SANS = "Segoe UI, sans-serif"
MONO = "Cascadia Mono, Consolas, monospace"


class Svg:
    def __init__(self, w, h):
        self.w, self.h = w, h
        self.items = []

    # --- primitives -------------------------------------------------
    def rect(self, x, y, w, h, fill=F_GREY, stroke=INK, sw=1, rx=3, dash=None, hatch=None, opacity=None):
        d = f' stroke-dasharray="{dash}"' if dash else ""
        o = f' fill-opacity="{opacity}"' if opacity is not None else ""
        self.items.append(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{rx}" fill="{fill}" stroke="{stroke}" stroke-width="{sw}"{d}{o}/>')
        if hatch:
            self.items.append(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{rx}" fill="url(#hatch-{hatch})" stroke="none"/>')

    def text(self, x, y, s, size=12, anchor="middle", weight="normal", fill=INK, mono=False, italic=False, rotate=None):
        fam = MONO if mono else SANS
        st = ' font-style="italic"' if italic else ""
        rot = f' transform="rotate({rotate} {x} {y})"' if rotate else ""
        lines = str(s).split("\n")
        if len(lines) == 1:
            self.items.append(f'<text x="{x}" y="{y}" font-family="{fam}" font-size="{size}" text-anchor="{anchor}" font-weight="{weight}" fill="{fill}"{st}{rot}>{escape(str(s))}</text>')
        else:
            lh = size * 1.25
            y0 = y - (len(lines) - 1) * lh / 2
            for i, line in enumerate(lines):
                self.items.append(f'<text x="{x}" y="{y0 + i * lh}" font-family="{fam}" font-size="{size}" text-anchor="{anchor}" font-weight="{weight}" fill="{fill}"{st}{rot}>{escape(line)}</text>')

    def line(self, x1, y1, x2, y2, stroke=INK, sw=1.2, dash=None, arrow=False, start_arrow=False):
        d = f' stroke-dasharray="{dash}"' if dash else ""
        m = ' marker-end="url(#arr)"' if arrow else ""
        ms = ' marker-start="url(#arrs)"' if start_arrow else ""
        self.items.append(f'<line x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" stroke="{stroke}" stroke-width="{sw}"{d}{m}{ms}/>')

    def arrow(self, x1, y1, x2, y2, **kw):
        self.line(x1, y1, x2, y2, arrow=True, **kw)

    def path(self, d, stroke=INK, sw=1.2, fill="none", dash=None, arrow=False):
        da = f' stroke-dasharray="{dash}"' if dash else ""
        m = ' marker-end="url(#arr)"' if arrow else ""
        self.items.append(f'<path d="{d}" stroke="{stroke}" stroke-width="{sw}" fill="{fill}"{da}{m}/>')

    def circle(self, x, y, r, fill=WHITE, stroke=INK, sw=1):
        self.items.append(f'<circle cx="{x}" cy="{y}" r="{r}" fill="{fill}" stroke="{stroke}" stroke-width="{sw}"/>')

    def poly(self, pts, fill=WHITE, stroke=INK, sw=1):
        p = " ".join(f"{x},{y}" for x, y in pts)
        self.items.append(f'<polygon points="{p}" fill="{fill}" stroke="{stroke}" stroke-width="{sw}"/>')

    # --- composites -------------------------------------------------
    def box(self, x, y, w, h, label, fill=F_NAVY, stroke=NAVY, size=12, weight="600", mono=False, sub=None, dash=None, hatch=None, sw=1.2, tcol=INK):
        self.rect(x, y, w, h, fill=fill, stroke=stroke, dash=dash, hatch=hatch, sw=sw)
        if sub:
            n = sub.count("\n") + 1
            lh = size * 0.78 * 1.25
            ly = y + h / 2 - (n * lh) / 2 + size * 0.3        # label baseline, block centred
            sy = ly + size * 0.95 + (n - 1) * lh / 2           # centre of the sub lines
            self.text(x + w / 2, ly, label, size=size, weight=weight, mono=mono, fill=tcol)
            self.text(x + w / 2, sy, sub, size=size * 0.78, fill=MUTED, mono=False)
        else:
            self.text(x + w / 2, y + h / 2 + size * 0.36, label, size=size, weight=weight, mono=mono, fill=tcol)

    def title(self, s, size=13):
        self.text(self.w / 2, 18, s, size=size, weight="600", fill=NAVY)

    def save(self, name):
        OUT.mkdir(exist_ok=True)
        defs = f"""<defs>
<marker id="arr" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M0,0 L10,5 L0,10 z" fill="{INK}"/></marker>
<marker id="arrs" viewBox="0 0 10 10" refX="1" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M0,0 L10,5 L0,10 z" fill="{INK}"/></marker>
<pattern id="hatch-a" width="6" height="6" patternUnits="userSpaceOnUse" patternTransform="rotate(45)"><line x1="0" y1="0" x2="0" y2="6" stroke="{MUTED}" stroke-width="1" stroke-opacity="0.45"/></pattern>
<pattern id="hatch-b" width="5" height="5" patternUnits="userSpaceOnUse"><circle cx="2.5" cy="2.5" r="0.8" fill="{MUTED}" fill-opacity="0.55"/></pattern>
<pattern id="hatch-c" width="6" height="6" patternUnits="userSpaceOnUse" patternTransform="rotate(-45)"><line x1="0" y1="0" x2="0" y2="6" stroke="{MUTED}" stroke-width="1" stroke-opacity="0.45"/></pattern>
</defs>"""
        body = "\n".join(self.items)
        svg = f'<svg xmlns="http://www.w3.org/2000/svg" width="{self.w}" height="{self.h}" viewBox="0 0 {self.w} {self.h}">{defs}<rect width="100%" height="100%" fill="white"/>\n{body}\n</svg>\n'
        (OUT / f"{name}.svg").write_text(svg)
