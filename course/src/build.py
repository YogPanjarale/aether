#!/usr/bin/env python3
"""Builds the course's PDFs from the Markdown chapters.

    python src/build.py            figures, HTML, the complete PDF, then one PDF per chapter
    python src/build.py --html     stop after the HTML (book.html in build/)

Steps:
 1. Runs each script in src/figures/ that is newer than its SVG output.
 2. Reads src/chapters/*.md in order and expands the directives below into
    HTML, with Aether code highlighted and figures numbered per chapter.
 3. Prints the whole book to one PDF with headless Chrome, finds the page
    each chapter and section starts on, fills in the contents page, and
    prints again.
 4. Stamps running headers, then splits the book into pdf/NN-title.pdf, one
    per chapter or appendix, keeping the book's page numbers, and writes
    pdf/aether-course-complete.pdf.

Directives (each on a line of its own):
    @code 03/name.ae [a-b]         a program from examples/, with line numbers (lines a to b)
    @out 03/name [n]               its recorded output (.out), or only the n-th command's
    @run 03/name.ae                the program and then its output
    @pair 03/a.ae 03/b.ae          two programs side by side, then their outputs
    @fig name Caption text         figure src/figures/svg/name.svg, numbered
    ```aether / ```text            fenced snippets
    ::: note|mistake|planned|tip|objectives Title   ...   :::   a box
"""
import html
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

import markdown

SRC = Path(__file__).resolve().parent
ROOT = SRC.parent
EX = ROOT / "examples"
FIGS = SRC / "figures"
BUILD = ROOT / "scratch" / "build"
PDF = ROOT / "pdf"
CHROME = "/mnt/c/Program Files/Google/Chrome/Application/chrome.exe"

KEYWORDS = set("""and as assert assume async await board bound break bus channel comptime const continue device dyn
else ensures enter enum extend extern false field fn for from if impl import in initial interrupt invariant let link
loop match message mode not or otherwise owns packet par pool protocol pub quantity raise reg requires return schema
select Self self service shared state static struct supervise system task test trait true type unit unsafe uses var
where while every deadline priority min_interval on restart ignore range per heap executor""".split())
UNITS = r"lbf\*s|kN\*s|N\*s|m/s\^2|km/s|m/s|ns|us|ms|s|min|h|Hz|kHz|MHz|mV|V|mA|A|mW|W|degC|K|mm|m|km|rad|deg|B|KiB|MiB|g|kg|N|kN|lbf|Pa|kPa"
TOKEN = re.compile(r"""
 (?P<comment>//[^\n]*)
|(?P<string>b?"(?:\\.|[^"\\])*")
|(?P<char>'(?:\\.|[^'\\])')
|(?P<attr>@[A-Za-z_]+)
|(?P<num>(?:0x[0-9A-Fa-f_]+|0b[01_]+|\d[\d_]*(?:\.\d+)?(?:[eE][-+]?\d+)?)(?:[ \t]*(?:""" + UNITS + r""")(?![A-Za-z0-9_]))?)
|(?P<word>[A-Za-z_][A-Za-z0-9_]*)
""", re.X)


def highlight_aether(code: str) -> str:
    out = []
    pos = 0
    for m in TOKEN.finditer(code):
        out.append(html.escape(code[pos:m.start()]))
        kind = m.lastgroup
        text = m.group()
        cls = None
        if kind == "comment":
            cls = "c"
        elif kind in ("string", "char"):
            cls = "s"
        elif kind == "attr":
            cls = "a"
        elif kind == "num":
            cls = "n"
        elif kind == "word":
            if text in KEYWORDS:
                cls = "k"
            elif text[0].isupper():
                cls = "t"
        out.append(f'<span class="{cls}">{html.escape(text)}</span>' if cls else html.escape(text))
        pos = m.end()
    out.append(html.escape(code[pos:]))
    return "".join(out)


DIAG = [
    (re.compile(r"^(error)(\[E\d+\])?(:.*)$"), r'<span class="de">\1\2</span>\3'),
    (re.compile(r"^(warning)(\[E\d+\])?(:.*)$"), r'<span class="dw">\1\2</span>\3'),
    (re.compile(r"^(\$ .*)$"), r'<span class="dp">\1</span>'),
    (re.compile(r"^(note|help)(:)"), r'<span class="dn">\1</span>\2'),
    (re.compile(r"^(\(exit code .*\))$"), r'<span class="dx">\1</span>'),
]


def highlight_output(text: str) -> str:
    lines = []
    for line in text.split("\n"):
        h = html.escape(line)
        for rx, rep in DIAG:
            h2 = rx.sub(rep, h)
            if h2 != h:
                h = h2
                break
        h = re.sub(r"(\^+)", r'<span class="de">\1</span>', h) if re.match(r"^\s*\d* *\|", line) else h
        lines.append(h)
    return "\n".join(lines)


def strip_directives(text: str) -> list:
    return [l for l in text.rstrip("\n").split("\n") if not l.startswith("//!")]


def code_block(path: str, rng=None, title=True, numbers=True) -> str:
    f = EX / path
    lines = strip_directives(f.read_text())
    start = 1
    if rng:
        a, b = rng
        lines = lines[a - 1:b]
        start = a
    body = highlight_aether("\n".join(lines))
    rows = body.split("\n")
    if numbers:
        width = len(str(start + len(rows) - 1))
        rows = [f'<span class="ln">{str(start + i).rjust(width)}</span>{r}' for i, r in enumerate(rows)]
    cap = f'<div class="file">examples/{html.escape(path)}' + (f' · lines {rng[0]}–{rng[1]}' if rng else '') + '</div>' if title else ""
    return f'<div class="listing">{cap}<pre class="code">' + "\n".join(rows) + "</pre></div>"


def out_path(name: str) -> Path:
    for cand in (EX / (name + ".out"), EX / (name + ".cmds.out"), EX / name.replace(".ae", ".out")):
        if cand.exists():
            return cand
    raise SystemExit(f"no recorded output for {name}")


def out_block(name: str, which=None) -> str:
    text = out_path(name).read_text().rstrip("\n")
    if which is not None:
        blocks = re.split(r"(?m)^(?=\$ )", text)
        blocks = [b for b in blocks if b.strip()]
        text = "\n".join(blocks[i - 1].rstrip("\n") for i in which)
    return f'<div class="output"><div class="otag">output</div><pre class="out">{highlight_output(text)}</pre></div>'


class Book:
    def __init__(self):
        self.chapter = 0
        self.fig = 0
        self.figures = []

    def expand(self, md: str, label: str) -> str:
        out = []
        for line in md.split("\n"):
            s = line.strip()
            if s.startswith("@code "):
                parts = s.split()
                rng = tuple(int(x) for x in parts[2].split("-")) if len(parts) > 2 else None
                out.append(code_block(parts[1], rng))
            elif s.startswith("@out "):
                parts = s.split()
                which = [int(x) for x in parts[2].split(",")] if len(parts) > 2 else None
                out.append(out_block(parts[1], which))
            elif s.startswith("@run "):
                p = s.split()[1]
                out.append(code_block(p) + out_block(p[:-3]))
            elif s.startswith("@pair "):
                _, a, b = s.split()
                out.append('<div class="pair"><div>' + code_block(a) + '</div><div>' + code_block(b) + '</div></div>')
                oa, ob = out_path(a[:-3]).read_text(), out_path(b[:-3]).read_text()
                wide = max(len(l) for l in (oa + ob).split("\n")) > 58
                if wide:
                    out.append(out_block(a[:-3]) + out_block(b[:-3]))
                else:
                    out.append('<div class="pair"><div>' + out_block(a[:-3]) + '</div><div>' + out_block(b[:-3]) + '</div></div>')
            elif s.startswith("@fig "):
                _, name, caption = s.split(" ", 2)
                self.fig += 1
                num = f"{label}.{self.fig}"
                svg = (FIGS / "svg" / f"{name}.svg")
                if not svg.exists():
                    raise SystemExit(f"missing figure {svg}")
                self.figures.append((num, caption))
                out.append(f'<figure id="fig-{name}"><img src="../../src/figures/svg/{name}.svg" alt="{html.escape(caption)}">'
                           f'<figcaption><b>Figure {num}.</b> {markdown.markdown(caption)[3:-4]}</figcaption></figure>')
            else:
                out.append(line)
        return "\n".join(out)


BOX = re.compile(r"^::: *(\w+) *(.*)$")


def boxes(md: str) -> str:
    out = []
    stack = []
    for line in md.split("\n"):
        m = BOX.match(line.strip())
        if m:
            kind, title = m.groups()
            names = {"note": "Note", "mistake": "Common mistake", "planned": "Planned", "tip": "Tip",
                     "objectives": "In this chapter you will learn", "warning": "Caution"}
            t = title or names.get(kind, kind.title())
            out.append(f'<div class="box {kind}" markdown="1">\n<div class="boxtitle">{html.escape(t)}</div>\n')
            stack.append(kind)
        elif line.strip() == ":::" and stack:
            stack.pop()
            out.append("\n</div>")
        else:
            out.append(line)
    return "\n".join(out)


def fences(md: str) -> str:
    def rep(m):
        lang, body = m.group(1), m.group(2)
        if lang == "aether":
            return f'<pre class="code snippet">{highlight_aether(body)}</pre>'
        if lang == "output":
            return f'<div class="output"><div class="otag">output</div><pre class="out">{highlight_output(body)}</pre></div>'
        return f'<pre class="text">{html.escape(body)}</pre>'
    return re.sub(r"(?ms)^```(\w*)\n(.*?)\n```$", rep, md)


def chapter_files():
    return sorted((SRC / "chapters").glob("*.md"))


def build_html():
    BUILD.mkdir(parents=True, exist_ok=True)
    book = Book()
    parts = []
    toc_entries = []   # (level, label, title, marker)
    for f in chapter_files():
        text = f.read_text()
        m = re.match(r"^# (.*)$", text, re.M)
        title = m.group(1)
        num = f.name[:2]
        if num.isdigit():
            label = str(int(num))
            kicker = f"Chapter {label}"
        else:
            label = f.name[0].upper()   # A, B, C for appendices
            kicker = f"Appendix {label}"
        book.fig = 0
        body = text[m.end():]
        body = book.expand(body, label)
        body = boxes(body)
        body = fences(body)
        sec = 0
        def h2(mm):
            nonlocal sec
            sec += 1
            marker = f"zq{label}x{sec}zq"
            toc_entries.append((2, f"{label}.{sec}", mm.group(1), marker))
            return f'<h2 id="s{label}-{sec}"><span class="secnum">{label}.{sec}</span> {mm.group(1)}<span class="marker">{marker}</span></h2>'
        body = re.sub(r"(?m)^## (.*)$", h2, body)
        h = markdown.markdown(body, extensions=["tables", "md_in_html", "attr_list", "sane_lists"])
        marker = f"zq{label}x0zq"
        toc_entries.insert(len(toc_entries) - sec, (1, label, title, marker))
        slug = f.stem
        parts.append(f'<section class="chapter" data-slug="{slug}" data-title="{html.escape(kicker + " · " + title)}">'
                     f'<div class="kicker">{kicker}</div><h1>{html.escape(title)}<span class="marker">{marker}</span></h1>{h}</section>')
    return parts, toc_entries


def toc_html(entries, pages):
    rows = []
    for level, label, title, marker in entries:
        p = pages.get(marker, "")
        t = markdown.markdown(title)[3:-4]
        if level == 1:
            rows.append(f'<div class="toc1"><span class="tl">{label}</span><span class="tt">{t}</span><span class="tp">{p}</span></div>')
        else:
            rows.append(f'<div class="toc2"><span class="tl">{label}</span><span class="tt">{t}</span><span class="tp">{p}</span></div>')
    return "\n".join(rows)


def page_html(parts, toc):
    css = (SRC / "style.css").read_text()
    front = (SRC / "front.html").read_text()
    return f"""<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><title>Aether: a course</title>
<style>{css}</style></head><body>
{front}
<section class="toc"><h1 class="tochead">Contents</h1>{toc}</section>
{''.join(parts)}
</body></html>"""


def print_pdf(html_path: Path, pdf_path: Path):
    if pdf_path.exists():
        pdf_path.unlink()
    win = lambda p: subprocess.run(["wslpath", "-w", str(p)], capture_output=True, text=True).stdout.strip()
    subprocess.run([CHROME, "--headless", "--disable-gpu", "--no-pdf-header-footer",
                    "--virtual-time-budget=10000", f"--print-to-pdf={win(pdf_path)}", win(html_path)],
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=False, timeout=600)
    if not pdf_path.exists():
        raise SystemExit("Chrome wrote no PDF")


def find_markers(pdf_path: Path, entries):
    import pymupdf
    doc = pymupdf.open(pdf_path)
    pages = {}
    for i, page in enumerate(doc):
        text = page.get_text()
        for m in re.findall(r"zq\w+?zq", text):
            pages.setdefault(m, i + 1)
    return pages, len(doc)


def run_figures():
    out = FIGS / "svg"
    out.mkdir(parents=True, exist_ok=True)
    py = sys.executable
    for script in sorted(FIGS.glob("*.py")):
        if script.name == "svg.py":
            continue
        subprocess.run([py, str(script)], check=True, cwd=FIGS)


def stamp_and_split(pdf_path: Path, entries, pages):
    import pymupdf
    doc = pymupdf.open(pdf_path)
    chapters = [(label, title, pages[marker]) for level, label, title, marker in entries if level == 1]
    n = len(doc)
    font = pymupdf.Font(fontfile="/mnt/c/Windows/Fonts/segoeui.ttf")
    plain = lambda s: re.sub(r"[`*]", "", s)
    for idx, (label, title, start) in enumerate(chapters):
        end = chapters[idx + 1][2] - 1 if idx + 1 < len(chapters) else n
        kicker = ("Chapter " if label.isdigit() else "Appendix ") + label
        for p in range(start, end):   # not the chapter's first page
            page = doc[p]
            w = page.rect.width
            text = f"{kicker} · {plain(title)}"
            size = 8
            tl = font.text_length(text, fontsize=size)
            page.insert_text((w - 56.7 - tl, 36), text, fontname="hdr", fontfile="/mnt/c/Windows/Fonts/segoeui.ttf",
                             fontsize=size, color=(0.42, 0.45, 0.5))
            page.draw_line((56.7, 42), (w - 56.7, 42), color=(0.8, 0.82, 0.85), width=0.5)
    # Take out the markers used to find pages, so they can't be copied or searched.
    for page in doc:
        hits = []
        for m in set(re.findall(r"zq\w+?zq", page.get_text())):
            hits += page.search_for(m)
        for r in hits:
            page.add_redact_annot(r)
        if hits:
            page.apply_redactions(images=0, graphics=0)
    doc.set_metadata({"title": "Aether: a course in the language and its uses", "author": "Written for the language's owner",
                      "subject": "The Aether programming language, compiler 0.0.1"})
    PDF.mkdir(exist_ok=True)
    for old in PDF.glob("*.pdf"):
        old.unlink()
    complete = PDF / "aether-course-complete.pdf"
    doc.save(complete, garbage=3, deflate=True)
    # One PDF per chapter, with the book's page numbers.
    files = []
    for idx, (label, title, start) in enumerate(chapters):
        end = chapters[idx + 1][2] - 1 if idx + 1 < len(chapters) else n
        part = pymupdf.open()
        part.insert_pdf(doc, from_page=start - 1, to_page=end - 1)
        slug = re.sub(r"[^a-z0-9]+", "-", plain(title).lower()).strip("-")
        name = (f"{int(label):02d}" if label.isdigit() else f"appendix-{label.lower()}") + f"-{slug}.pdf"
        toc = [[1, f"{label}. {plain(title)}", 1]]
        for lv, lb, t, mk in entries:
            if lv == 2 and lb.split(".")[0] == label and mk in pages:
                toc.append([2, f"{lb} {plain(t)}", pages[mk] - start + 1])
        part.set_toc(toc)
        part.set_metadata({"title": f"Aether course · {('Chapter ' if label.isdigit() else 'Appendix ')}{label}: {plain(title)}"})
        part.save(PDF / name, garbage=3, deflate=True)
        files.append((name, end - start + 1))
    # The complete book's outline: chapters and sections.
    toc = [[1, "Contents", 2]]
    for lv, lb, t, mk in entries:
        if mk in pages:
            toc.append([lv, f"{lb}{'.' if lv == 1 else ''} {plain(t)}", pages[mk]])
    doc2 = pymupdf.open(complete)
    doc2.set_toc(toc)
    doc2.saveIncr()
    return files, n


def main():
    run_figures()
    parts, entries = build_html()
    html_path = BUILD / "book.html"
    html_path.write_text(page_html(parts, toc_html(entries, {})))
    if "--html" in sys.argv:
        print(html_path)
        return
    pdf1 = BUILD / "book-pass1.pdf"
    print_pdf(html_path, pdf1)
    pages, n = find_markers(pdf1, entries)
    html_path.write_text(page_html(parts, toc_html(entries, pages)))
    pdf2 = BUILD / "book.pdf"
    print_pdf(html_path, pdf2)
    pages2, n2 = find_markers(pdf2, entries)
    if pages2 != pages:
        html_path.write_text(page_html(parts, toc_html(entries, pages2)))
        print_pdf(html_path, pdf2)
        pages2, n2 = find_markers(pdf2, entries)
    files, total = stamp_and_split(pdf2, entries, pages2)
    for name, count in files:
        print(f"{name}: {count} pages")
    print(f"aether-course-complete.pdf: {total} pages")


if __name__ == "__main__":
    main()
