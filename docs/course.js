// The course (course/ in the repository) as web pages in the guide's site:
// course/src/chapters/*.md -> book/course/*.html.
//
// The chapters are the same Markdown the PDF is printed from
// (course/src/build.py). This turns the book's own lines into the
// guide's Markdown before the guide renders them:
//
//   @code path [a-b]   a program from course/examples/, or some of its lines
//   @out name [i,j]    its recorded output, or some of its commands
//   @run path          both
//   @pair a b          two programs and their outputs
//   @fig name caption  a figure from course/src/figures/svg/
//   ::: kind [title]   a box, up to a line with only ":::"
//   ## Title           a numbered section, "2.3 Title", as in the PDF
const fs = require("fs");
const path = require("path");

const COURSE = path.join(__dirname, "..", "course");
const CHAPTERS = path.join(COURSE, "src", "chapters");
const EX = path.join(COURSE, "examples");
const FIGS = path.join(COURSE, "src", "figures", "svg");

const esc = (s) => String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
const fence = (lang, label, body) => {
  // A fence longer than any run of backticks in the body.
  const ticks = "`".repeat(Math.max(3, ...(body.match(/`+/g) || []).map((t) => t.length + 1)));
  return `\n${ticks}${lang}${label ? " " + label : ""}\n${body}\n${ticks}\n`;
};

const exampleLines = (rel) =>
  fs.readFileSync(path.join(EX, rel), "utf8").replace(/\n+$/, "").split("\n").filter((l) => !l.startsWith("//!"));

function outPath(name) {
  for (const c of [name + ".out", name + ".cmds.out", name.replace(/\.ae$/, ".out")]) {
    const p = path.join(EX, c);
    if (fs.existsSync(p)) return p;
  }
  throw new Error(`course: no recorded output for ${name}`);
}

function code(rel, range) {
  let lines = exampleLines(rel);
  let label = `examples/${rel}`;
  if (range) {
    const [a, b] = range;
    lines = lines.slice(a - 1, b);
    label += ` (lines ${a}–${b})`;
  }
  return fence("aether", label, lines.join("\n"));
}

function out(name, which) {
  let text = fs.readFileSync(outPath(name), "utf8").replace(/\n+$/, "");
  if (which) {
    const blocks = text.split(/^(?=\$ )/m).filter((b) => b.trim());
    text = which.map((i) => blocks[i - 1].replace(/\n+$/, "")).join("\n");
  }
  return fence("console", "output", text);
}

const BOX_NAMES = {
  note: "Note", mistake: "Common mistake", planned: "Planned", tip: "Tip",
  objectives: "In this chapter you will learn", warning: "Caution",
};

// One chapter's Markdown, in the guide's dialect.
function expand(md, label, figures) {
  let fig = 0, sec = 0;
  const lines = [];
  for (const line of md.split("\n")) {
    const s = line.trim();
    let m;
    if (s.startsWith("@code ")) {
      const [, p, r] = s.split(/\s+/);
      lines.push(code(p, r && r.split("-").map(Number)));
    } else if (s.startsWith("@out ")) {
      const [, n, w] = s.split(/\s+/);
      lines.push(out(n, w && w.split(",").map(Number)));
    } else if (s.startsWith("@run ")) {
      const p = s.split(/\s+/)[1];
      lines.push(code(p) + out(p.slice(0, -3)));
    } else if (s.startsWith("@pair ")) {
      const [, a, b] = s.split(/\s+/);
      lines.push(code(a) + out(a.slice(0, -3)) + code(b) + out(b.slice(0, -3)));
    } else if ((m = s.match(/^@fig (\S+) (.*)$/))) {
      const [, name, caption] = m;
      fig += 1;
      if (!fs.existsSync(path.join(FIGS, name + ".svg"))) throw new Error(`course: missing figure ${name}.svg`);
      figures.add(name);
      lines.push(`\n<figure class="course-fig" id="fig-${name}"><img src="figures/${name}.svg" alt="${esc(caption.replace(/[`*]/g, ""))}" loading="lazy">` +
        `<figcaption><b>Figure ${label}.${fig}.</b> ${inline(caption)}</figcaption></figure>\n`);
    } else if ((m = s.match(/^::: *(\w+) *(.*)$/))) {
      const [, kind, title] = m;
      lines.push(`\n<aside class="callout ${kind}"><p class="callout-title">${esc(title || BOX_NAMES[kind] || kind)}</p>\n`);
    } else if (s === ":::") {
      lines.push("\n</aside>\n");
    } else if ((m = line.match(/^## (.*)$/))) {
      sec += 1;
      lines.push(`## ${label}.${sec} ${m[1]}`);
    } else {
      lines.push(line);
    }
  }
  return lines.join("\n");
}

// `code` and *emphasis* in a caption.
function inline(s) {
  return esc(s).replace(/`([^`]+)`/g, "<code>$1</code>").replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>").replace(/\*([^*]+)\*/g, "<em>$1</em>");
}

// The chapters, in order: [{ file, label, kicker, title, body }].
function chapters() {
  if (!fs.existsSync(CHAPTERS)) return [];
  return fs.readdirSync(CHAPTERS).filter((f) => f.endsWith(".md")).sort().map((f) => {
    const text = fs.readFileSync(path.join(CHAPTERS, f), "utf8");
    const m = text.match(/^# (.*)$/m);
    const num = f.slice(0, 2);
    const appendix = !/^\d\d$/.test(num);
    const label = appendix ? f[0].toUpperCase() : String(+num);
    return {
      file: `course/${f}`,
      label,
      kicker: appendix ? `Appendix ${label}` : `Chapter ${label}`,
      title: m[1],
      body: text.slice(m.index + m[0].length),
    };
  });
}

// Builds the course into `out`/course. `render(md)` is the guide's Markdown
// renderer, and `page(opts)` its page template. Returns entries for the
// search index.
function buildCourse({ out, render, page }) {
  const list = chapters();
  if (!list.length) return [];
  const home = { file: "course/index.md", title: "Course home", depth: 0 };
  const guide = { file: "index.md", title: "Back to the guide", depth: 0 };
  const sections = [
    { title: null, pages: [guide, home] },
    { title: "Chapters", pages: list.filter((c) => /^\d/.test(c.label)).map((c) => ({ file: c.file, title: `${c.label}. ${c.title}`, depth: 0 })) },
    { title: "Appendices", pages: list.filter((c) => !/^\d/.test(c.label)).map((c) => ({ file: c.file, title: `${c.label}. ${c.title}`, depth: 0 })) },
  ];
  let n = 0;
  for (const s of sections) for (const p of s.pages) p.index = p === guide ? -1 : n++;
  const flat = sections.flatMap((s) => s.pages).filter((p) => p !== guide);
  const dir = path.join(out, "course");
  fs.mkdirSync(path.join(dir, "figures"), { recursive: true });
  const figures = new Set();
  const index = [];
  const write = (p, md, title, kicker) => {
    const { html, toc } = render(md);
    const body = (kicker ? `<p class="course-kicker">${esc(kicker)}</p>` : "") + html;
    fs.writeFileSync(path.join(out, p.file.replace(/\.md$/, ".html")),
      page({ sections, flat, p, body, toc, title, trail: ["Course", "course/index.html"],
        foot: "Aether: a course · every program and output here was run with aether 0.0.1." }));
    index.push({ t: title, u: p.file.replace(/\.md$/, ".html"), h: toc.map((x) => [x.text, x.id]), x: html.replace(/<[^>]+>/g, " ").replace(/\s+/g, " ").slice(0, 4000) });
  };
  const homeMd = fs.readFileSync(path.join(COURSE, "src", "web-home.md"), "utf8")
    .replace("{{chapters}}", list.map((c) => `| ${c.kicker} | [${c.title}](${path.basename(c.file)}) |`).join("\n"));
  write(home, homeMd, "Aether: a course");
  for (const c of list) {
    const p = flat.find((q) => q.file === c.file);
    write(p, `# ${c.title}\n` + expand(c.body, c.label, figures), `${c.kicker}: ${c.title}`, c.kicker);
  }
  for (const f of figures) fs.copyFileSync(path.join(FIGS, f + ".svg"), path.join(dir, "figures", f + ".svg"));
  return index;
}

module.exports = { buildCourse, COURSE };
