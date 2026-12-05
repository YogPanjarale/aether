/* Placement mock-up: shows where the mascots would sit in the guide.
   Query: ?level=whisper|subtle|friendly&style=A|B|C&pal=logo|pastel&theme=dark&search=text&scroll=fails */
(function () {
  "use strict";
  const M = window.AetherMascots;
  const q = new URLSearchParams(location.search);
  const level = q.get("level") || "subtle";
  const pal = q.get("pal") || "pastel";
  const hand = q.get("hand") || "sketch";
  const wrapH = f => o => f({ hand, ...o });
  const ori = wrapH({ A: M.oriSprite, B: M.oriKid, C: M.oriGlyph }[q.get("style") || "A"]);
  const kid = wrapH(M.oriKid);
  const rank = { whisper: 0, subtle: 1, friendly: 2 }[level];
  if (q.get("theme")) document.documentElement.dataset.theme = q.get("theme");

  const css = `
    .mascot-ico { display:inline-flex; width:30px; height:30px; margin-right:8px; vertical-align:middle; }
    .mascot-ico svg, .mascot-hero svg, .mascot-card svg, .mascot-peek svg { display:block; width:100%; height:auto; }
    .code-head { align-items:center; }
    .code-head .mascot-wrap { display:flex; align-items:center; }
    .mascot-hero { float:right; width:136px; margin:-6px 0 6px 20px; }
    .foot { position:relative; }
    .mascot-peek { position:absolute; right:8px; top:-37px; width:60px; height:36px; overflow:hidden; }
    .card { position:relative; }
    .mascot-card { position:absolute; right:10px; bottom:8px; width:40px; opacity:.95; }
    .card.has-mascot > span { padding-right:46px; }
    .search-results .r-empty { display:flex; align-items:center; gap:12px; }
    .search-results .r-empty::before { content:""; width:64px; height:64px; flex:none; background:var(--sleepy) center/contain no-repeat; }
    @media print { .mascot-ico, .mascot-hero, .mascot-peek, .mascot-card { display:none; } }`;
  const style = document.createElement("style");
  style.textContent = css;
  document.head.appendChild(style);
  document.documentElement.style.setProperty("--sleepy", `url("data:image/svg+xml,${encodeURIComponent(ori({ palette: pal, expr: "sleepy" }))}")`);

  // Every level: failing code examples get the "doesn't compile" face, and Ori peeks over the footer rule.
  document.querySelectorAll(".code-block.fails .badge-fails").forEach(b => {
    const w = document.createElement("span");
    w.className = "mascot-wrap";
    b.replaceWith(w);
    w.innerHTML = `<span class="mascot-ico" title="Ori is confused: this example does not compile">${ori({ palette: pal, expr: "confused" })}</span>`;
    w.appendChild(b);
  });
  const foot = document.querySelector(".foot");
  if (foot) foot.insertAdjacentHTML("beforeend", `<span class="mascot-peek" aria-hidden="true">${ori({ palette: pal })}</span>`);

  // Subtle and up: Ori waves on the landing page.
  const isHome = /\/book\/index\.html$/.test(location.pathname) || /mock\/index\.html$/.test(location.pathname);
  if (rank >= 1 && isHome) {
    const h1 = document.querySelector("article h1");
    if (h1) h1.insertAdjacentHTML("afterend", `<div class="mascot-hero" aria-hidden="true">${kid({ palette: pal, expr: "wave" })}</div>`);
  }

  // Friendly: the sidekicks appear on the landing cards for their targets.
  if (rank >= 2) {
    const map = { "hardware/": wrapH(M.pico), "networking/": wrapH(M.wisp), "performance/": wrapH(M.forge), "databases/": wrapH(M.forge), "getting-started/": ori };
    document.querySelectorAll(".card").forEach(a => {
      const k = Object.keys(map).find(p => a.getAttribute("href").startsWith(p));
      if (!k) return;
      a.classList.add("has-mascot");
      a.insertAdjacentHTML("beforeend", `<i class="mascot-card" aria-hidden="true">${map[k]({ palette: pal, expr: k === "getting-started/" ? "wave" : "happy" })}</i>`);
    });
  }

  // Demo helpers for screenshots. Headless screenshots ignore scrolling, so pull the content up instead.
  function shift(el, keep) {
    const art = document.querySelector("article");
    const dy = el.getBoundingClientRect().top - art.getBoundingClientRect().top - keep;
    art.style.marginTop = -dy + "px";
  }
  if (q.get("search")) {
    const s = document.getElementById("search");
    s.value = q.get("search");
    s.dispatchEvent(new Event("input", { bubbles: true }));
    s.focus();
  }
  if (q.get("scroll") === "fails") {
    const f = document.querySelector(".code-block.fails");
    if (f) shift(f, 200);
  }
  if (q.get("scroll") === "cards") {
    const f = document.querySelector(".cards");
    if (f) shift(f, 150);
  }
})();
