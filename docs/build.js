// Builds the Aether guide: docs/src/**/*.md  ->  docs/book/**/*.html
// Usage: node build.js [--watch]
const fs = require("fs");
const path = require("path");
const { Marked } = require("marked");
const { highlight, init: initHighlight } = require("./theme/highlight");
const { buildCourse, COURSE } = require("./course");

const ROOT = __dirname;
const SRC = path.join(ROOT, "src");
const OUT = path.join(ROOT, "book");
const THEME = path.join(ROOT, "theme");
const SITE_TITLE = "The Aether Programming Language";
const ART = path.join(ROOT, "art");

// ---------- mascots ----------
// Drawn by art/mascots.js; exported as SVG files at build time so pages stay small and cacheable.
require(path.join(ART, "mascots.js"));
const M = globalThis.AetherMascots;
function writeMascots(dir) {
  fs.mkdirSync(dir, { recursive: true });
  for (const expr of M.EXPRESSIONS) fs.writeFileSync(path.join(dir, `ori-${expr}.svg`), M.ori({ expr }));
}
function decorate(body, p, rel) {
  const img = (f, cls, w, h, extra = "") => `<img class="${cls}" src="${rel}assets/mascots/${f}.svg" alt="" width="${w}" height="${h}" loading="lazy"${extra}>`;
  body = body.replace(/<span class="badge-fails"/g,
    `${img("ori-confused", "mascot-code", 30, 30, ' title="Ori is puzzled: this example does not compile"')}<span class="badge-fails"`);
  // Ori stays in a few small, useful places only; see appendix/mascots.md.
  if (p.file === "getting-started/hello-satellite.md")
    body += `
<p class="mascot-done">${img("ori-joy", "", 72, 72)}<span>That's a working satellite. Ori is pleased.</span></p>`;
  return body;
}

// ---------- SUMMARY.md -> navigation ----------
function parseSummary() {
  const lines = fs.readFileSync(path.join(SRC, "SUMMARY.md"), "utf8").split(/\r?\n/);
  const sections = [];
  let cur = { title: null, pages: [] };
  sections.push(cur);
  for (const line of lines) {
    let m;
    if ((m = line.match(/^#\s+(.+)/))) {
      if (m[1].trim().toLowerCase() === "summary") continue;
      cur = { title: m[1].trim(), pages: [] };
      sections.push(cur);
    } else if ((m = line.match(/^(\s*)-\s+\[(.+?)\]\((.+?)\)/))) {
      cur.pages.push({ title: m[2], file: m[3], depth: m[1].length > 0 ? 1 : 0 });
    }
  }
  const out = sections.filter((s) => s.pages.length);
  let n = 0;
  for (const s of out) for (const p of s.pages) p.index = n++;
  return out;
}

const esc = (s) => String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
const slug = (s) => s.toLowerCase().replace(/<[^>]+>/g, "").replace(/&[a-z]+;/g, "").replace(/[^a-z0-9\s-]/g, "").trim().replace(/\s+/g, "-");
const stripTags = (s) => s.replace(/<[^>]+>/g, " ").replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&amp;/g, "&").replace(/&quot;/g, '"').replace(/&#39;/g, "'").replace(/\s+/g, " ").trim();

// ---------- includes ----------
// `{{#include path}}` is replaced by the file's text, the path relative to
// the page. The live demos use it to show the examples' real source.
function includes(src, file) {
  return src.replace(/\{\{#include\s+([^}\s]+)\s*\}\}/g, (_, rel) => {
    const f = path.resolve(path.dirname(file), rel);
    if (!fs.existsSync(f)) {
      console.warn(`${path.relative(ROOT, file)}: can't include ${rel}`);
      return `(missing: ${rel})`;
    }
    return fs.readFileSync(f, "utf8").replace(/\n$/, "");
  });
}

// ---------- live demos ----------
// docs/live/<name>/ holds a demo's page; the program is the web example
// examples/web/<name>, compiled for release by the Aether compiler into
// docs/.live/<name>/ (git-ignored) and copied beside the page. Without a
// compiler the pages are copied anyway and say the demo isn't built.
const LIVE = path.join(ROOT, "live");
const LIVE_CACHE = path.join(ROOT, ".live");
const EXAMPLES = path.join(ROOT, "..", "examples", "web");
function findCompiler() {
  const { execFileSync } = require("child_process");
  const candidates = [
    process.env.AETHER,
    process.env.CARGO_TARGET_DIR && path.join(process.env.CARGO_TARGET_DIR, "debug", "aether"),
    path.join(ROOT, "..", "target", "debug", "aether"),
    "aether",
  ].filter(Boolean);
  for (const c of candidates) {
    try {
      execFileSync(c, ["--version"], { stdio: "ignore" });
      return c;
    } catch {}
  }
  return null;
}
function newest(dir) {
  let t = 0;
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, e.name);
    t = Math.max(t, e.isDirectory() ? newest(p) : fs.statSync(p).mtimeMs);
  }
  return t;
}
let compiler;
function buildLive() {
  if (!fs.existsSync(LIVE)) return;
  if (compiler === undefined) compiler = findCompiler();
  const { execFileSync } = require("child_process");
  const built = [];
  for (const name of fs.readdirSync(LIVE)) {
    const page = path.join(LIVE, name);
    if (!fs.statSync(page).isDirectory()) continue;
    const example = path.join(EXAMPLES, name);
    const cache = path.join(LIVE_CACHE, name);
    const wasm = path.join(cache, `${name}.wasm`);
    if (compiler && fs.existsSync(example)) {
      const sources = Math.max(newest(path.join(example, "src")), fs.statSync(path.join(example, "aether.toml")).mtimeMs);
      const stale = !fs.existsSync(wasm) || fs.statSync(wasm).mtimeMs < Math.max(sources, fs.statSync(compiler === "aether" ? __filename : compiler).mtimeMs);
      if (stale) {
        fs.rmSync(cache, { recursive: true, force: true });
        try {
          execFileSync(compiler, ["build", "--release", "--out-dir", cache], { cwd: example, stdio: "pipe" });
        } catch (e) {
          console.warn(`live demo ${name}: the build failed\n${String(e.stderr || e.message).trim()}`);
        }
      }
    }
    const out = path.join(OUT, "live", name);
    fs.cpSync(page, out, { recursive: true, filter: (f) => !f.endsWith(".mjs") });
    if (fs.existsSync(wasm)) {
      for (const f of fs.readdirSync(cache)) {
        if (f.endsWith(".o") || f.endsWith(".d.ts")) continue;
        fs.cpSync(path.join(cache, f), path.join(out, f), { recursive: true });
      }
      built.push(name);
    }
  }
  for (const f of fs.readdirSync(LIVE)) {
    if (!fs.statSync(path.join(LIVE, f)).isDirectory()) fs.copyFileSync(path.join(LIVE, f), path.join(OUT, "live", f));
  }
  if (!compiler) console.warn("live demos: no Aether compiler found (set AETHER); the demo pages say they aren't built");
  else console.log(`live demos: ${built.join(", ") || "none"}`);
}

// ---------- markdown ----------
function renderMarkdown(src) {
  const toc = [];
  const used = new Map();
  let title = null;

  // ::: callouts -> placeholders (rendered separately so blank lines inside are safe)
  const callouts = [];
  src = src.replace(/^:::(note|tip|warning|design|planned)[ \t]*(.*)\r?\n([\s\S]*?)\r?\n:::[ \t]*$/gm, (_, kind, label, body) => {
    callouts.push({ kind, label: label.trim(), body });
    return `\n@@CALLOUT_${callouts.length - 1}@@\n`;
  });

  const md = new Marked({ gfm: true });
  md.use({
    renderer: {
      heading(text, level, raw) {
        if (level === 1) {
          title = title || stripTags(text);
          return `<h1>${text}</h1>\n`;
        }
        let id = slug(raw);
        const k = used.get(id) || 0;
        used.set(id, k + 1);
        if (k) id += "-" + k;
        if (level <= 3) toc.push({ level, id, text: stripTags(text) });
        return `<h${level} id="${id}"><a class="anchor" href="#${id}" aria-hidden="true">#</a>${text}</h${level}>\n`;
      },
      code(code, info) {
        const parts = (info || "").trim().split(/\s+/).filter(Boolean);
        const lang = parts[0] || "text";
        const flags = parts.slice(1);
        const fails = flags.includes("fails");
        const file = flags.filter((f) => f !== "fails").join(" ");
        const head = file || fails
          ? `<div class="code-head">${file ? `<span class="code-file">${esc(file)}</span>` : "<span></span>"}${fails ? `<span class="badge-fails" title="This example is rejected by the compiler">Does not compile</span>` : ""}</div>`
          : "";
        return `<div class="code-block lang-${esc(lang)}${fails ? " fails" : ""}">${head}<pre><code>${highlight(code.replace(/\n$/, ""), lang)}</code></pre></div>\n`;
      },
      link(href, t, text) {
        if (href && !/^[a-z]+:/i.test(href) && !href.startsWith("#")) href = href.replace(/\.md(#|$)/, ".html$1");
        const ext = /^https?:/i.test(href) ? ' rel="noopener"' : "";
        return `<a href="${href}"${t ? ` title="${esc(t)}"` : ""}${ext}>${text}</a>`;
      },
      table(header, body) {
        return `<div class="table-wrap"><table><thead>${header}</thead><tbody>${body}</tbody></table></div>\n`;
      },
    },
  });

  let html = md.parse(src);
  const labels = { note: "Note", tip: "Tip", warning: "Warning", design: "Design note", planned: "Planned" };
  html = html.replace(/<p>@@CALLOUT_(\d+)@@<\/p>/g, (_, i) => {
    const c = callouts[+i];
    return `<aside class="callout ${c.kind}"><p class="callout-title">${esc(c.label || labels[c.kind])}</p>${md.parse(c.body)}</aside>`;
  });
  return { html, toc, title };
}

// ---------- page template ----------
function navHtml(sections, current, rel) {
  const icons = {
    "index.md": "M12 6Q7 3 2 5V19Q7 17 12 20Q17 17 22 19V5Q17 3 12 6V20",
    "tour.md": "M22 12A10 10 0 1 1 2 12A10 10 0 1 1 22 12M16 8L13.5 13.5L8 16L10.5 10.5Z",
  };
  return sections
    .map((s) => {
      const items = s.pages
        .map((p) => {
          const href = rel + p.file.replace(/\.md$/, ".html");
          const active = p.index === current.index ? ' class="active" aria-current="page"' : "";
          const icon = icons[p.file]
            ? `<svg aria-hidden="true" viewBox="0 0 24 24"><path d="${icons[p.file]}"/></svg>`
            : "";
          return `<li class="depth-${p.depth}"><a href="${href}"${active}>${icon}${esc(p.title)}</a></li>`;
        })
        .join("");
      if (!s.title) return `<ul class="guide-links">${items}</ul>`;
      const selected = s.pages.some(p => p.index === current.index);
      const expanded = selected || (sections[0].pages.includes(current) && s === sections[1]);
      return `<details${expanded ? " open" : ""}>
        <summary>${esc(s.title)}</summary>
        <ul>${items}</ul>
      </details>`;
    })
    .join("");
}

function page({ sections, flat, p, body, toc, title, trail, foot }) {
  const depth = p.file.split("/").length - 1;
  const rel = depth ? "../".repeat(depth) : "./";
  const prev = flat[p.index - 1];
  const next = flat[p.index + 1];
  const link = (q, dir) =>
    q
      ? `<a class="pager-${dir}" href="${rel}${q.file.replace(/\.md$/, ".html")}"><span>${dir === "prev" ? "Previous" : "Next"}</span>${esc(q.title)}</a>`
      : "<span></span>";
  const tocHtml = toc.length
    ? `<nav class="toc" aria-label="On this page"><p>On this page</p><ul>${toc
        .map((t) => `<li class="l${t.level}"><a href="#${t.id}">${esc(t.text)}</a></li>`)
        .join("")}</ul></nav>`
    : "";
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${esc(title)} · Aether</title>
<link rel="icon" href="${rel}assets/logo.svg" type="image/svg+xml">
<link rel="stylesheet" href="${rel}assets/style.css">
<script>try{var t=localStorage.getItem("aether-theme");if(t)document.documentElement.dataset.theme=t;}catch(e){}</script>
</head>
<body class="${p.file === "index.md" ? "home" : "chapter"}">
<a class="skip" href="#main">Skip to content</a>
<header class="topbar">
  <button class="menu-btn" aria-label="Toggle navigation" aria-expanded="false"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 6h18M3 12h18M3 18h18"/></svg></button>
  <div class="identity">
  <a class="brand" aria-label="Aether documentation" href="${rel}index.html"><img src="${rel}assets/logo.svg" alt="" width="32" height="32"><span>Aether</span> <small>Docs</small></a>
  <span class="status-chip" title="The guide includes planned features beyond the current compiler.">Design draft</span>
  </div>
  <div class="search">
    <svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="10" cy="10" r="7"/><path d="m15 15 6 6"/></svg>
    <kbd aria-hidden="true">/</kbd>
    <input type="search" id="search" placeholder="Search docs" autocomplete="off" aria-label="Search the guide">
    <div class="search-results" id="search-results" hidden></div>
  </div>
  <nav class="quick-links" aria-label="Quick links">
    <a href="${rel}tour.html">Language tour</a>
    <a href="${rel}course/index.html">Course</a>
    <a href="${rel}getting-started/in-the-browser.html">Browser demos <span aria-hidden="true">↗</span></a>
  </nav>
  <button class="theme-btn" id="theme-btn" aria-label="Toggle dark mode">
    <svg class="moon" viewBox="0 0 24 24" aria-hidden="true"><path d="M20.8 14A9 9 0 0 1 10 3.2 9 9 0 1 0 20.8 14Z"/></svg>
    <svg class="sun" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="4"/><path d="M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5"/></svg>
  </button>
</header>
<div class="layout">
  <nav class="sidebar" aria-label="Chapters">${navHtml(sections, p, rel)}</nav>
  <main class="content" id="main">
    ${p.file === "index.md" ? "" : `<div class="trail"><a href="${rel}${trail ? trail[1] : "index.html"}">${trail ? trail[0] : "Guide"}</a> / ${esc(sections.find(s => s.pages.includes(p))?.title || p.title)}</div>`}
    <article>${decorate(body, p, rel)}</article>
    <nav class="pager">${link(prev, "prev")}${link(next, "next")}</nav>
    <footer class="foot">${foot || `${SITE_TITLE} · design draft. Syntax, diagnostics and outputs are illustrative and may change.`}<img class="mascot-peek" src="${rel}assets/mascots/ori-happy.svg" alt="" width="60" height="60" loading="lazy"></footer>
  </main>
  ${tocHtml}
</div>
<script>window.AETHER_ROOT=${JSON.stringify(rel)};</script>
<script src="${rel}assets/search-index.js"></script>
<script src="${rel}assets/app.js"></script>
</body>
</html>
`;
}

// ---------- build ----------
function build() {
  const t0 = Date.now();
  const sections = parseSummary();
  const flat = sections.flatMap((s) => s.pages);
  // Empty the output folder rather than deleting it, so a shell or server sitting in it keeps working.
  fs.mkdirSync(OUT, { recursive: true });
  for (const entry of fs.readdirSync(OUT)) fs.rmSync(path.join(OUT, entry), { recursive: true, force: true });
  fs.mkdirSync(path.join(OUT, "assets"), { recursive: true });
  const index = [];
  for (const p of flat) {
    const srcFile = path.join(SRC, p.file);
    if (!fs.existsSync(srcFile)) {
      console.warn("missing page:", p.file);
      continue;
    }
    const { html, toc, title } = renderMarkdown(includes(fs.readFileSync(srcFile, "utf8"), srcFile));
    const outFile = path.join(OUT, p.file.replace(/\.md$/, ".html"));
    fs.mkdirSync(path.dirname(outFile), { recursive: true });
    fs.writeFileSync(outFile, page({ sections, flat, p, body: html, toc, title: title || p.title }));
    index.push({
      t: title || p.title,
      u: p.file.replace(/\.md$/, ".html"),
      h: toc.map((x) => [x.text, x.id]),
      x: stripTags(html).slice(0, 4000),
    });
  }
  for (const f of ["style.css", "app.js", "logo.svg", "orbit.svg"]) fs.copyFileSync(path.join(THEME, f), path.join(OUT, "assets", f));
  writeMascots(path.join(OUT, "assets", "mascots"));
  fs.mkdirSync(path.join(OUT, "live"), { recursive: true });
  buildLive();
  // The course (course/ in the repository), with the same template.
  const courseIndex = buildCourse({ out: OUT, render: renderMarkdown, page });
  index.push(...courseIndex);
  // 404 page for static hosts (GitHub Pages, Netlify). Uses root-relative paths, since it is served at any depth.
  const lost = { file: "404.md", index: -100, title: "Page not found" };
  const lostBody = `<h1>This page drifted out of orbit</h1>
<p class="mascot-lost"><img src="/assets/mascots/ori-sleepy.svg" alt="" width="160" height="160"></p>
<p>The page you asked for isn't in the guide. It may have moved when the chapters were reorganised. Try the search box above, or start again from the <a href="/index.html">introduction</a>.</p>`;
  fs.writeFileSync(path.join(OUT, "404.html"), page({ sections, flat, p: lost, body: lostBody, toc: [], title: lost.title }).replace(/(href|src)="\.\/(?!\/)/g, '$1="/').replace('window.AETHER_ROOT="./"', 'window.AETHER_ROOT="/"'));
  fs.writeFileSync(path.join(OUT, "assets", "search-index.js"), "window.AETHER_SEARCH=" + JSON.stringify(index) + ";");
  if (courseIndex.length) console.log(`course: ${courseIndex.length} pages`);
  console.log(`built ${index.length} pages into ${path.relative(process.cwd(), OUT) || OUT} in ${Date.now() - t0} ms`);
}

initHighlight().then(() => {
  build();
  if (process.argv.includes("--watch")) {
    let timer = null;
    for (const dir of [SRC, THEME, ART, LIVE, COURSE]) {
      fs.watch(dir, { recursive: true }, () => {
        clearTimeout(timer);
        timer = setTimeout(() => {
          try { build(); } catch (e) { console.error(e.message); }
        }, 150);
      });
    }
    console.log("watching src/ and theme/ ...");
  }
});
