// The Aether guide — client behaviour: theme toggle, mobile nav, search, TOC highlight.
(function () {
  const root = window.AETHER_ROOT || "./";
  const doc = document.documentElement;

  // ---- theme ----
  const themeBtn = document.getElementById("theme-btn");
  function currentTheme() {
    return doc.dataset.theme || (matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light");
  }
  themeBtn && themeBtn.addEventListener("click", () => {
    const next = currentTheme() === "dark" ? "light" : "dark";
    doc.dataset.theme = next;
    try { localStorage.setItem("aether-theme", next); } catch (e) {}
  });

  // ---- mobile nav ----
  const menuBtn = document.querySelector(".menu-btn");
  menuBtn && menuBtn.addEventListener("click", () => {
    const open = document.body.classList.toggle("nav-open");
    menuBtn.setAttribute("aria-expanded", String(open));
  });
  const sidebar = document.querySelector(".sidebar");
  const active = document.querySelector(".sidebar a.active");
  if (sidebar && active) sidebar.scrollTop = Math.max(0, active.offsetTop - sidebar.clientHeight / 2);

  // ---- search ----
  const input = document.getElementById("search");
  const box = document.getElementById("search-results");
  const data = window.AETHER_SEARCH || [];
  let sel = -1;
  const escHtml = (s) => s.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));
  const mark = (s, terms) => {
    let h = escHtml(s);
    for (const t of terms) if (t.length > 1) h = h.replace(new RegExp("(" + t.replace(/[.*+?^${}()|[\]\\]/g, "\\$&") + ")", "ig"), "<mark>$1</mark>");
    return h;
  };
  function search(q) {
    const terms = q.toLowerCase().split(/\s+/).filter(Boolean);
    if (!terms.length) return [];
    const results = [];
    for (const p of data) {
      const title = p.t.toLowerCase();
      const text = p.x.toLowerCase();
      let score = 0;
      let heading = null;
      let ok = true;
      for (const t of terms) {
        let s = 0;
        if (title.includes(t)) s += 10;
        for (const [h, id] of p.h) if (h.toLowerCase().includes(t)) { s += 5; heading = heading || [h, id]; }
        const c = text.split(t).length - 1;
        s += Math.min(c, 5);
        if (!s) { ok = false; break; }
        score += s;
      }
      if (!ok) continue;
      let snippet = "";
      const i = text.indexOf(terms[0]);
      if (i >= 0) snippet = (i > 40 ? "…" : "") + p.x.slice(Math.max(0, i - 40), i + 90) + "…";
      results.push({ p, score, heading, snippet });
    }
    return results.sort((a, b) => b.score - a.score).slice(0, 12).map((r) => ({ ...r, terms }));
  }
  function render(q) {
    const rs = search(q);
    sel = -1;
    if (!q.trim()) { box.hidden = true; return; }
    box.hidden = false;
    if (!rs.length) { box.innerHTML = `<div class="r-empty">No results for “${escHtml(q)}”</div>`; return; }
    box.innerHTML = rs
      .map((r) => {
        const href = root + r.p.u + (r.heading ? "#" + r.heading[1] : "");
        const sub = r.heading ? r.heading[0] : r.snippet;
        return `<a href="${href}"><div class="r-title">${mark(r.p.t, r.terms)}</div><div class="r-sub">${mark(sub, r.terms)}</div></a>`;
      })
      .join("");
  }
  if (input) {
    input.addEventListener("input", () => render(input.value));
    input.addEventListener("keydown", (e) => {
      const links = [...box.querySelectorAll("a")];
      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        sel = Math.max(0, Math.min(links.length - 1, sel + (e.key === "ArrowDown" ? 1 : -1)));
        links.forEach((l, i) => l.classList.toggle("sel", i === sel));
      } else if (e.key === "Enter") {
        const target = links[sel >= 0 ? sel : 0];
        if (target) location.href = target.href;
      } else if (e.key === "Escape") {
        input.value = ""; box.hidden = true; input.blur();
      }
    });
    document.addEventListener("keydown", (e) => {
      if (e.key === "/" && document.activeElement !== input && !/input|textarea/i.test(document.activeElement.tagName)) {
        e.preventDefault(); input.focus();
      }
    });
    document.addEventListener("click", (e) => { if (!e.target.closest(".search")) box.hidden = true; });
  }

  // ---- TOC highlight ----
  const tocLinks = [...document.querySelectorAll(".toc a")];
  if (tocLinks.length && "IntersectionObserver" in window) {
    const map = new Map(tocLinks.map((a) => [a.getAttribute("href").slice(1), a]));
    const obs = new IntersectionObserver((entries) => {
      for (const en of entries) {
        if (en.isIntersecting) {
          tocLinks.forEach((a) => a.classList.remove("active"));
          const a = map.get(en.target.id);
          if (a) a.classList.add("active");
        }
      }
    }, { rootMargin: "-70px 0px -70% 0px" });
    document.querySelectorAll("article h2[id], article h3[id]").forEach((h) => obs.observe(h));
  }
})();

// Keep copy controls outside the selectable text and its scrolling area.
document.querySelectorAll(".code-block pre").forEach((pre) => {
  const block = pre.parentElement;
  const button = document.createElement("button");
  button.type = "button";
  button.className = "copy-code";
  button.setAttribute("aria-live", "polite");
  const icons = {
    copy: '<rect x="8" y="8" width="13" height="13" rx="2"/><path d="M5 16a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2"/>',
    copied: '<path d="m4 12 5 5L20 6"/>',
    selected: '<rect x="3" y="3" width="18" height="18" rx="2" stroke-dasharray="4 2"/>',
  };
  function show(state, label) {
    button.dataset.state = state;
    button.title = label;
    button.setAttribute("aria-label", label);
    button.innerHTML = `<svg aria-hidden="true" viewBox="0 0 24 24">${icons[state]}</svg>`;
  }
  const reset = () => show("copy", "Copy code");
  let timer;
  reset();
  button.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(pre.textContent);
      show("copied", "Copied");
    } catch {
      getSelection().selectAllChildren(pre);
      show("selected", "Code selected. Use your device’s copy command.");
    }
    clearTimeout(timer);
    timer = setTimeout(reset, 1800);
  });
  (block.querySelector(".code-head") || block).append(button);
});
