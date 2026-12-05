/* Ori, the Aether mascot: a small satellite with a dark visor and two amber pixel eyes.
   Flat colour, one shadow tone, a navy line. Expressions change only the eyes, plus one small sign.
   Earlier explorations are in art/archive and art/concepts. */
(function (g) {
  "use strict";

  const COLORS = {
    line: "#16203D", navy: "#0B1430", amber: "#F2A541", amberLo: "#D9862A",
    cream: "#F4EBDD", creamLo: "#D9D0C2", slate: "#8C97B8",
    panel: "#4C6FCF", panelHi: "#8FB0FF", mint: "#6FD6B4"
  };
  const P = COLORS;
  const EXPRESSIONS = ["happy", "wave", "confused", "sleepy", "joy", "panic"];
  const ln = (w = 3, c = P.line) => `stroke="${c}" stroke-width="${w}" stroke-linejoin="round" stroke-linecap="round"`;

  /* The eyes: two amber pixels behind dark glass. */
  function eyes(e) {
    if (e === "joy" || e === "wave")
      return `<path d="M84 93 Q91 102 98 93 M102 93 Q109 102 116 93" fill="none" ${ln(4, P.amber)}/>`;
    if (e === "sleepy")
      return `<path d="M84 97 H97 M103 97 H116" ${ln(4, P.amber)}/>`;
    if (e === "panic")
      return `<path d="M85 91 L94 96 L85 101 M115 91 L106 96 L115 101" fill="none" ${ln(3.5, P.amber)}/>`;
    if (e === "confused")
      return `<rect x="85" y="88" width="10" height="10" rx="3" fill="${P.amber}"/><rect x="105" y="90" width="8" height="8" rx="2.5" fill="${P.amber}"/>`;
    return `<rect x="85" y="91" width="10" height="10" rx="3" fill="${P.amber}"/><rect x="105" y="91" width="10" height="10" rx="3" fill="${P.amber}"/>`;
  }

  /* One sign per expression, above the right wing. */
  function sign(e) {
    const x = 146, y = 20;
    if (e === "confused") return `<path d="M${x} ${y} C${x} ${y - 10} ${x + 16} ${y - 10} ${x + 16} ${y} C${x + 16} ${y + 7} ${x + 8} ${y + 7} ${x + 8} ${y + 14}" fill="none" ${ln(4.5, P.amberLo)}/><circle cx="${x + 8}" cy="${y + 22}" r="2.8" fill="${P.amberLo}"/>`;
    if (e === "sleepy") return `<path d="M${x} ${y + 10} h9 l-9 9 h9 M${x + 14} ${y - 6} h12 l-12 12 h12" fill="none" ${ln(3.6, P.slate)}/>`;
    if (e === "panic") return `<path d="M${x} ${y + 12} l4 -16 M${x + 12} ${y + 14} l8 -14 M${x + 22} ${y + 20} l12 -10" fill="none" ${ln(3.6)}/>`;
    if (e === "joy") return `<path d="M${x + 8} ${y - 6} v16 M${x} ${y + 2} h16" ${ln(3.6, P.amberLo)}/><path d="M${x + 26} ${y + 14} v9 M${x + 21.5} ${y + 18.5} h9" ${ln(3, P.amberLo)}/>`;
    return "";
  }

  const wing = (x) => `<path d="M${x} 66 H${x + 30} V134 H${x} Z" fill="${P.panel}" ${ln(3)}/>
    <path d="M${x + 15} 67 V133 M${x + 1} 89 H${x + 29} M${x + 1} 111 H${x + 29}" stroke="${P.panelHi}" stroke-width="2" stroke-linecap="round"/>`;

  function ori(o = {}) {
    const e = o.expr || "happy";
    const tilt = e === "wave" ? -12 : e === "panic" ? 4 : -4;
    const body = "M66 64 C76 58 124 58 134 64 C142 68 144 78 144 92 L144 120 C144 134 136 142 122 143 C108 144 92 144 78 143 C64 142 56 134 56 120 L56 92 C56 78 58 68 66 64 Z";
    return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 200" role="img" aria-label="Ori, the Aether mascot">
      <ellipse cx="100" cy="184" rx="44" ry="6" fill="${P.navy}" opacity=".12"/>
      <g transform="rotate(${tilt} 100 100)">
        <path d="M56 100 H44 M144 100 H156" ${ln(4)}/>
        ${wing(14)}${wing(156)}
        <path d="M100 58 V42" ${ln(4)}/><circle cx="100" cy="38" r="5" fill="${P.amber}" ${ln(2.5)}/>
        <path d="${body}" fill="${P.cream}"/>
        <path d="M144 100 L144 120 C144 134 136 142 122 143 C108 144 92 144 78 143 C70 142 64 139 60 133 C88 138 128 132 144 100 Z" fill="${P.creamLo}"/>
        <path d="${body}" fill="none" ${ln(3.5)}/>
        <rect x="67" y="82" width="66" height="28" rx="14" fill="${P.navy}" ${ln(3)}/>
        <path d="M75 87 H89" stroke="#fff" stroke-width="2.5" stroke-linecap="round" opacity=".25"/>
        ${eyes(e)}
        <path d="M70 126 H84" ${ln(3, P.slate)}/><circle cx="128" cy="126" r="3.5" fill="${P.mint}"/>
      </g>
      ${sign(e)}
    </svg>`;
  }

  g.AetherMascots = { ori, EXPRESSIONS, COLORS };
})(typeof window !== "undefined" ? window : globalThis);
