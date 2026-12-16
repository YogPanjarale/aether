#!/usr/bin/env python3
"""Draws bench/time.svg and bench/memory.svg from the tables in
bench/RESULTS.md, as `run.py --write` saved them.

    python3 bench/chart.py

One panel per benchmark, a row per language, a dot on a logarithmic axis
(the results span three orders of magnitude, so bars would mislead).
Aether is the blue dot; the other languages are grey. Time is shown
relative to the fastest language in that benchmark, with the measured
time beside each dot; memory in MiB.
"""

import math
import os
import re

HERE = os.path.dirname(os.path.abspath(__file__))

STYLE = """
  .surface { fill: #ffffff; }
  .title { fill: #191919; font: 600 16px system-ui, -apple-system, 'Segoe UI', sans-serif; }
  .subtitle, .tick, .lang, .value, .note { fill: #666666; font: 12px system-ui, -apple-system, 'Segoe UI', sans-serif; }
  .panel { fill: #191919; font: 600 13px system-ui, -apple-system, 'Segoe UI', sans-serif; }
  .lang.aether, .value.aether { fill: #191919; font-weight: 600; }
  .grid { stroke: #e7e7e7; stroke-width: 1; }
  .axis { stroke: #c2c2c2; stroke-width: 1; }
  .dot { fill: #a3a3a3; stroke: #ffffff; stroke-width: 2; }
  .dot.aether { fill: #257de0; }
  @media (prefers-color-scheme: dark) {
    .surface { fill: #191919; }
    .title, .panel, .lang.aether, .value.aether { fill: #efefef; }
    .subtitle, .tick, .lang, .value, .note { fill: #9c9c9c; }
    .grid { stroke: #303030; }
    .axis { stroke: #474747; }
    .dot { fill: #6b6b6b; stroke: #191919; }
    .dot.aether { fill: #338ced; }
  }
"""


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


def chart(name, title, subtitle, rows, langs, ticks, place, label, tip):
    """rows: [(benchmark, {language: value or None})]. place(value, row)
    gives the dot's position on the axis's scale; label gives its text."""
    lo, hi = math.log(ticks[0]), math.log(ticks[-1])
    width, cols = 960, 2
    pad, gap = 24, 36
    panel_w = (width - 2 * pad - gap) / cols
    lang_w, value_w = 78, 66
    plot_w = panel_w - lang_w - value_w
    row_h, head_h, axis_h = 22, 26, 26
    panel_h = head_h + row_h * len(langs) + axis_h
    top = 72
    height = top + panel_h * math.ceil(len(rows) / cols) + 20 * (math.ceil(len(rows) / cols) - 1) + 34
    x_of = lambda v: lang_w + (math.log(v) - lo) / (hi - lo) * plot_w

    out = [
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height:.0f}" '
        f'viewBox="0 0 {width} {height:.0f}" role="img" aria-labelledby="t d">',
        f"<title id=\"t\">{esc(title)}</title><desc id=\"d\">{esc(subtitle)}</desc>",
        f"<style>{STYLE}</style>",
        f'<rect class="surface" width="{width}" height="{height:.0f}" rx="8"/>',
        f'<text class="title" x="{pad}" y="32">{esc(title)}</text>',
        f'<text class="subtitle" x="{pad}" y="52">{esc(subtitle)}</text>',
    ]
    for k, (bench, values) in enumerate(rows):
        ox = pad + (k % cols) * (panel_w + gap)
        oy = top + (k // cols) * (panel_h + 20)
        out.append(f'<g transform="translate({ox:.1f},{oy:.1f})">')
        out.append(f'<text class="panel" x="0" y="14">{esc(bench)}</text>')
        y_axis = head_h + row_h * len(langs)
        for t in ticks:
            x = x_of(t)
            out.append(f'<line class="grid" x1="{x:.1f}" y1="{head_h - 4}" x2="{x:.1f}" y2="{y_axis}"/>')
            if math.log10(t).is_integer():  # label powers of ten; the rest are gridlines only
                out.append(f'<text class="tick" x="{x:.1f}" y="{y_axis + 16}" text-anchor="middle">{esc(place.tick(t))}</text>')
        out.append(f'<line class="axis" x1="{lang_w}" y1="{y_axis}" x2="{lang_w + plot_w:.1f}" y2="{y_axis}"/>')
        for i, lang in enumerate(langs):
            y = head_h + row_h * i + row_h / 2
            cls = " aether" if lang == "Aether" else ""
            out.append(f'<text class="lang{cls}" x="0" y="{y + 4:.1f}">{esc(lang)}</text>')
            v = values.get(lang)
            if v is None:
                out.append(f'<text class="value" x="{lang_w}" y="{y + 4:.1f}">no {esc(lang)} version</text>')
                continue
            x = x_of(place(v, values))
            out.append(
                f'<circle class="dot{cls}" cx="{x:.1f}" cy="{y:.1f}" r="6">'
                f"<title>{esc(tip(bench, lang, v, values))}</title></circle>"
            )
            out.append(f'<text class="value{cls}" x="{x + 11:.1f}" y="{y + 4:.1f}">{esc(label(v))}</text>')
        out.append("</g>")
    out.append(
        f'<text class="note" x="{pad}" y="{height - 14:.0f}">Logarithmic axis. Median of 15 runs (3 for JavaScript and '
        f"Python), AMD Ryzen 7 8845HS under WSL2. Source: bench/RESULTS.md</text>"
    )
    out.append("</svg>")
    with open(os.path.join(HERE, name), "w", newline="\n") as f:
        f.write("\n".join(out) + "\n")


def ms(v):
    return f"{v / 1000:.1f} s" if v >= 10_000 else f"{v:,.0f} ms"


def mib(v):
    return f"{v:.1f} MiB" if v < 10 else f"{v:.0f} MiB"


def main():
    (time_head, time_rows), (mem_head, mem_rows) = tables()[:2]
    langs = [l for l in time_head[1:] if l != "Aether / C"]
    as_numbers = lambda rows: [(b, {l: number(r.get(l, "")) for l in langs}) for b, r in rows.items()]

    def relative(v, values):
        return v / min(x for x in values.values() if x)

    relative.tick = lambda t: f"{t:g}×"
    chart(
        "time.svg",
        "Run time, relative to the fastest language",
        "Lower is better. Each dot is a language; the label is its measured time.",
        as_numbers(time_rows),
        langs,
        [1, 2, 5, 10, 20, 50, 100, 200],
        relative,
        ms,
        lambda b, l, v, vals: f"{b}, {l}: {ms(v)}, {relative(v, vals):.1f}× the fastest",
    )

    def absolute(v, values):
        return v

    absolute.tick = lambda t: f"{t:g} MiB"
    chart(
        "memory.svg",
        "Peak memory of the whole process",
        "Lower is better. The resident set at its largest, runtime included.",
        as_numbers(mem_rows),
        langs,
        [1, 2, 5, 10, 20, 50, 100, 200],
        absolute,
        mib,
        lambda b, l, v, vals: f"{b}, {l}: {mib(v)}",
    )


if __name__ == "__main__":
    main()
