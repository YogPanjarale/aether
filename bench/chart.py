#!/usr/bin/env python3
"""Draws bench/time.svg and bench/memory.svg from the tables in
bench/RESULTS.md, as `run.py --write` saved them.

    python3 bench/chart.py

One panel per benchmark: horizontal bars on a linear axis, shortest first,
the measured value at the end of each bar. Aether's bar is blue, the
others grey. A bar more than CUT times the shortest is cut short with a
break mark, so a slow language doesn't flatten the rest.
"""

import math
import os
import re

HERE = os.path.dirname(os.path.abspath(__file__))

FONT = "font-family: -apple-system, 'Segoe UI', Helvetica, Arial, sans-serif"
STYLE = f"""
  text {{ {FONT}; fill: #24292f; font-size: 12px; }}
  .title {{ font-size: 15px; font-weight: 600; }}
  .panel {{ font-size: 13px; font-weight: 600; }}
  .tick, .note {{ fill: #57606a; font-size: 11px; }}
  .bold {{ font-weight: 600; }}
  .grid {{ stroke: #d0d7de; stroke-width: 1; stroke-dasharray: 2 3; }}
  .axis {{ stroke: #57606a; stroke-width: 1; }}
  .bar {{ fill: #8c959f; }}
  .bar.aether {{ fill: #0969da; }}
  .cut {{ stroke: #ffffff; stroke-width: 3; }}
"""

# A bar longer than this many times the shortest is cut short with a break
# mark, so one slow language doesn't flatten the rest; its label still
# gives the measured value.
CUT = 8


def ticks(v):
    """Round tick values from 0 to at least v: 3 to 5 steps of 1, 2, 2.5 or
    5 times a power of ten."""
    for p in (10 ** e for e in range(-2, 8)):
        for m in (1, 2, 2.5, 5):
            step = m * p
            if math.ceil(v / step) <= 5:
                return [step * i for i in range(math.ceil(v / step) + 1)]


def tables():
    """The tables in RESULTS.md: [(header, {benchmark: {language: text}})]."""
    found, current = [], None
    for line in open(os.path.join(HERE, "RESULTS.md")):
        line = line.strip()
        if not line.startswith("|"):
            current = None
            continue
        cells = [c.strip() for c in line.strip("|").split("|")]
        if current is None:
            current = (cells, {})
            found.append(current)
        elif not cells[0].startswith("---"):
            current[1][cells[0]] = dict(zip(current[0][1:], cells[1:]))
    return found


def number(text):
    """Milliseconds or MiB from a cell such as '1,229 ms', '11.1 s', '2.7 MiB'."""
    m = re.match(r"([\d.,]+)\s*(ms|s|MiB)", text)
    if not m:
        return None
    v = float(m[1].replace(",", ""))
    return v * 1000 if m[2] == "s" else v


def esc(s):
    return s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")


def chart(name, title, rows, langs, unit, label, note):
    """rows: [(benchmark, {language: value or None})]. Horizontal bars,
    shortest first; unit(v) formats an axis tick."""
    width, cols, pad, gap = 900, 2, 20, 40
    panel_w = (width - 2 * pad - gap) / cols
    lang_w, value_w = 80, 64
    plot_w = panel_w - lang_w - value_w
    bar_h, row_h, head_h, axis_h = 14, 20, 24, 22
    panel_h = head_h + row_h * len(langs) + axis_h
    top = 44
    grid_rows = math.ceil(len(rows) / cols)
    height = top + grid_rows * panel_h + (grid_rows - 1) * 16 + 44

    out = [
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height:.0f}" '
        f'viewBox="0 0 {width} {height:.0f}" role="img" aria-labelledby="t">',
        f'<title id="t">{esc(title)}</title>',
        f"<style>{STYLE}</style>",
        f'<rect width="{width}" height="{height:.0f}" fill="#ffffff"/>',
        f'<text class="title" x="{pad}" y="28">{esc(title)}</text>',
    ]
    for k, (bench, values) in enumerate(rows):
        ox = pad + (k % cols) * (panel_w + gap)
        oy = top + (k // cols) * (panel_h + 16)
        present = sorted((v, l) for l, v in values.items() if v is not None)
        missing = [l for l in langs if values.get(l) is None]
        fastest = present[0][0]
        fits = [v for v, _ in present if v <= fastest * CUT]
        marks = ticks(max(fits) * 1.05)
        end = marks[-1]
        scale = plot_w / end
        y_axis = head_h + row_h * len(langs)
        out.append(f'<g transform="translate({ox:.1f},{oy:.1f})">')
        out.append(f'<text class="panel" x="0" y="14">{esc(bench)}</text>')
        for t in marks:
            x = lang_w + t * scale
            if t:
                out.append(f'<line class="grid" x1="{x:.1f}" y1="{head_h - 2}" x2="{x:.1f}" y2="{y_axis}"/>')
            out.append(f'<text class="tick" x="{x:.1f}" y="{y_axis + 15}" text-anchor="middle">{esc(unit(t))}</text>')
        out.append(f'<line class="axis" x1="{lang_w}" y1="{head_h - 2}" x2="{lang_w}" y2="{y_axis}"/>')
        out.append(f'<line class="axis" x1="{lang_w}" y1="{y_axis}" x2="{lang_w + plot_w:.1f}" y2="{y_axis}"/>')
        order = [l for _, l in present] + missing
        for i, lang in enumerate(order):
            y = head_h + row_h * i + (row_h - bar_h) / 2
            cls = " aether" if lang == "Aether" else ""
            bold = ' class="bold"' if lang == "Aether" else ""
            out.append(f'<text{bold} x="0" y="{y + 11:.1f}">{esc(lang)}</text>')
            v = values.get(lang)
            if v is None:
                out.append(f'<text class="tick" x="{lang_w + 6}" y="{y + 11:.1f}">no {esc(lang)} version</text>')
                continue
            cut = v > end
            w = plot_w if cut else max(v * scale, 1)
            out.append(f'<rect class="bar{cls}" x="{lang_w}" y="{y:.1f}" width="{w:.1f}" height="{bar_h}"/>')
            if cut:
                cx = lang_w + w - 18
                out.append(f'<line class="cut" x1="{cx - 3:.1f}" y1="{y + bar_h + 1:.1f}" x2="{cx + 3:.1f}" y2="{y - 1:.1f}"/>')
                out.append(f'<line class="cut" x1="{cx + 3:.1f}" y1="{y + bar_h + 1:.1f}" x2="{cx + 9:.1f}" y2="{y - 1:.1f}"/>')
            out.append(f'<text{bold} x="{lang_w + w + 5:.1f}" y="{y + 11:.1f}">{esc(label(v))}</text>')
        out.append("</g>")
    for i, line in enumerate(note):
        out.append(f'<text class="note" x="{pad}" y="{height - 26 + 15 * i:.0f}">{esc(line)}</text>')
    out.append("</svg>")
    with open(os.path.join(HERE, name), "w", newline="\n") as f:
        f.write("\n".join(out) + "\n")


def ms(v):
    return f"{v / 1000:.1f} s" if v >= 10_000 else f"{v:,.0f} ms"


def mib(v):
    return f"{v:.1f} MiB" if v < 10 else f"{v:.0f} MiB"


def main():
    (time_head, time_rows), (_, mem_rows) = tables()[:2]
    langs = [l for l in time_head[1:] if l != "Aether / C"]
    as_numbers = lambda rows: [(b, {l: number(r.get(l, "")) for l in langs}) for b, r in rows.items()]
    setup = "Median of 15 runs (3 for JavaScript and Python), AMD Ryzen 7 8845HS under WSL2. Source: bench/RESULTS.md."
    chart(
        "time.svg",
        "Run time (lower is better)",
        as_numbers(time_rows),
        langs,
        lambda t: "0" if t == 0 else (f"{t / 1000:g} s" if t >= 1000 else f"{t:g} ms"),
        ms,
        ["Bars with a break mark are cut short; the label is the measured time.", setup],
    )
    chart(
        "memory.svg",
        "Peak memory (lower is better)",
        as_numbers(mem_rows),
        langs,
        lambda t: "0" if t == 0 else f"{t:g} MiB",
        mib,
        ["The process's peak resident set, runtime included. Bars with a break mark are cut short.", setup],
    )


if __name__ == "__main__":
    main()
