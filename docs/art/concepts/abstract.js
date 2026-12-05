/* Abstract mascot directions: flat colour, one shadow tone, a confident silhouette, a minimal face. */
(function (g) {
  "use strict";
  const P = {
    line: "#16203D", navy: "#0B1430", amber: "#F2A541", amberLo: "#D9862A", amberHi: "#FFC874",
    cream: "#F4EBDD", creamLo: "#D9D0C2", slate: "#8C97B8", slateHi: "#C9D0E6",
    panel: "#4C6FCF", panelHi: "#8FB0FF", mint: "#6FD6B4"
  };
  const ln = (w = 3, c = P.line) => `stroke="${c}" stroke-width="${w}" stroke-linejoin="round" stroke-linecap="round"`;
  const svg = (body, label) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 200" role="img" aria-label="${label}">${body}</svg>`;

  /* Two-dot face. Expressions change only the eyes, plus one sign. */
  function dots(x1, x2, y, e, r = 1) {
    const L = P.line;
    if (e === "joy" || e === "wave")
      return `<path d="M${x1 - 7 * r} ${y + 3} Q${x1} ${y - 7 * r} ${x1 + 7 * r} ${y + 3} M${x2 - 7 * r} ${y + 3} Q${x2} ${y - 7 * r} ${x2 + 7 * r} ${y + 3}" fill="none" ${ln(4.2 * r)}/>`;
    if (e === "sleepy")
      return `<path d="M${x1 - 7 * r} ${y + 2} H${x1 + 7 * r} M${x2 - 7 * r} ${y + 2} H${x2 + 7 * r}" ${ln(4.2 * r)}/>`;
    if (e === "panic")
      return `<path d="M${x1 - 6 * r} ${y - 7 * r} L${x1 + 5 * r} ${y} L${x1 - 6 * r} ${y + 7 * r} M${x2 + 6 * r} ${y - 7 * r} L${x2 - 5 * r} ${y} L${x2 + 6 * r} ${y + 7 * r}" fill="none" ${ln(4.2 * r)}/>`;
    const small = e === "confused" ? 0.72 : 1;
    return `<ellipse cx="${x1}" cy="${y}" rx="${5 * r}" ry="${7.5 * r}" fill="${L}"/><ellipse cx="${x2}" cy="${y - (e === "confused" ? 2 : 0)}" rx="${5 * r * small}" ry="${7.5 * r * small}" fill="${L}"/>
      <circle cx="${x1 - 1.6 * r}" cy="${y - 3 * r}" r="${1.7 * r}" fill="#fff"/><circle cx="${x2 - 1.6 * r}" cy="${y - 3 * r - (e === "confused" ? 2 : 0)}" r="${1.7 * r * small}" fill="#fff"/>`;
  }

  /* One bold sign per expression, in the line colour. */
  function sign(e, x, y) {
    if (e === "confused") return `<path d="M${x} ${y} C${x} ${y - 10} ${x + 16} ${y - 10} ${x + 16} ${y} C${x + 16} ${y + 7} ${x + 8} ${y + 7} ${x + 8} ${y + 14}" fill="none" ${ln(4.5, P.amberLo)}/><circle cx="${x + 8}" cy="${y + 22}" r="2.8" fill="${P.amberLo}"/>`;
    if (e === "sleepy") return `<path d="M${x} ${y + 10} h9 l-9 9 h9 M${x + 14} ${y - 6} h12 l-12 12 h12" fill="none" ${ln(3.6, P.slate)}/>`;
    if (e === "panic") return `<path d="M${x} ${y + 12} l4 -16 M${x + 12} ${y + 14} l8 -14 M${x + 22} ${y + 20} l12 -10" fill="none" ${ln(3.6)}/>`;
    if (e === "joy") return `<path d="M${x + 8} ${y - 6} v16 M${x} ${y + 2} h16" ${ln(3.6, P.amberLo)}/><path d="M${x + 26} ${y + 14} v9 M${x + 21.5} ${y + 18.5} h9" ${ln(3, P.amberLo)}/>`;
    return "";
  }

  /* ---------- 1. Orbit: the logo's planet, given a face ---------- */
  function orbit(o = {}) {
    const e = o.expr || "happy";
    const tilt = e === "wave" ? 14 : -18;
    const ring = (front) => `<g transform="rotate(${tilt} 100 104)">${front
      ? `<path d="M14 104 A86 22 0 0 0 186 104" fill="none" ${ln(8, P.slate)}/><path d="M30 116 A86 22 0 0 0 100 126" fill="none" stroke="${P.slateHi}" stroke-width="2.5" stroke-linecap="round" opacity=".9"/>`
      : `<path d="M14 104 A86 22 0 0 1 186 104" fill="none" ${ln(6, P.slate)}/>`}</g>`;
    const moonX = e === "wave" ? 176 : 172, moonY = e === "wave" ? 136 : 92;
    return svg(`
      <ellipse cx="100" cy="182" rx="44" ry="6" fill="${P.navy}" opacity=".12"/>
      ${ring(false)}
      <path d="M100 46 C134 46 158 72 157 104 C156 138 132 160 100 160 C67 160 43 137 44 104 C45 71 67 46 100 46 Z" fill="${P.amber}"/>
      <path d="M157 100 C155 136 131 160 99 160 C78 160 60 150 50 134 C68 146 96 150 120 140 C140 131 152 116 157 100 Z" fill="${P.amberLo}"/>
      <path d="M100 46 C134 46 158 72 157 104 C156 138 132 160 100 160 C67 160 43 137 44 104 C45 71 67 46 100 46 Z" fill="none" ${ln(3.5)}/>
      <path d="M62 86 C67 70 80 60 96 58" fill="none" stroke="${P.amberHi}" stroke-width="6" stroke-linecap="round"/>
      ${dots(86, 118, 104, e)}
      ${ring(true)}
      <circle cx="${moonX}" cy="${moonY}" r="9" fill="${P.cream}" ${ln(3)}/>
      ${sign(e, 140, 26)}`, "Ori, the Aether mascot");
  }

  /* ---------- 2. Probe: a small satellite with one lens ---------- */
  function probe(o = {}) {
    const e = o.expr || "happy";
    let lens;
    if (e === "joy" || e === "wave") lens = `<path d="M86 96 Q100 114 114 96" fill="none" ${ln(5, P.amber)}/>`;
    else if (e === "sleepy") lens = `<path d="M86 102 H114" ${ln(5, P.amber)}/>`;
    else if (e === "panic") lens = `<circle cx="100" cy="100" r="7" fill="none" ${ln(3.5, P.amber)}/><circle cx="100" cy="100" r="2" fill="${P.amber}"/>`;
    else lens = `<circle cx="${e === "confused" ? 103 : 100}" cy="${e === "confused" ? 97 : 100}" r="10" fill="${P.amber}"/><circle cx="${e === "confused" ? 103 : 100}" cy="${e === "confused" ? 97 : 100}" r="4.5" fill="${P.navy}"/><circle cx="${e === "confused" ? 99 : 96}" cy="${e === "confused" ? 93 : 96}" r="2.4" fill="#fff"/>`;
    const tilt = e === "wave" ? -14 : -6;
    return svg(`
      <ellipse cx="100" cy="182" rx="40" ry="6" fill="${P.navy}" opacity=".12"/>
      <g transform="rotate(${tilt} 100 100)">
        <path d="M70 100 H40 M130 100 H160" ${ln(4)}/>
        <path d="M8 84 L40 84 L40 116 L8 116 Z" fill="${P.panel}" ${ln(3)}/><path d="M18.7 85 V115 M29.3 85 V115 M9 100 H39" stroke="${P.panelHi}" stroke-width="2"/>
        <path d="M160 84 L192 84 L192 116 L160 116 Z" fill="${P.panel}" ${ln(3)}/><path d="M170.7 85 V115 M181.3 85 V115 M161 100 H191" stroke="${P.panelHi}" stroke-width="2"/>
        <path d="M100 60 V44" ${ln(4)}/><path d="M88 44 C92 34 108 34 112 44 Z" fill="${P.cream}" ${ln(3)}/>
        <path d="M78 62 C90 58 110 58 122 62 C132 66 136 76 136 90 L136 116 C136 132 128 140 114 142 C104 143 96 143 86 142 C72 140 64 132 64 116 L64 90 C64 76 68 66 78 62 Z" fill="${P.cream}"/>
        <path d="M136 96 L136 116 C136 132 128 140 114 142 C104 143 96 143 86 142 C78 141 72 138 68 132 C84 136 110 134 124 124 C132 118 135 108 136 96 Z" fill="${P.creamLo}"/>
        <path d="M78 62 C90 58 110 58 122 62 C132 66 136 76 136 90 L136 116 C136 132 128 140 114 142 C104 143 96 143 86 142 C72 140 64 132 64 116 L64 90 C64 76 68 66 78 62 Z" fill="none" ${ln(3.5)}/>
        <circle cx="100" cy="100" r="22" fill="${P.navy}" ${ln(3)}/>
        ${lens}
        <path d="M74 124 H90" ${ln(3, P.slate)}/><circle cx="126" cy="124" r="3.5" fill="${P.mint}"/>
      </g>
      ${sign(e, 142, 22)}`, "Ori, the Aether mascot");
  }

  /* ---------- 3. Spark: a comet with a trail ---------- */
  function spark(o = {}) {
    const e = o.expr || "happy";
    return svg(`
      <ellipse cx="108" cy="182" rx="40" ry="6" fill="${P.navy}" opacity=".12"/>
      <path d="M20 150 C52 140 76 128 96 114" fill="none" stroke="${P.slateHi}" stroke-width="10" stroke-linecap="round"/>
      <path d="M34 172 C64 158 88 146 106 130" fill="none" stroke="${P.slate}" stroke-width="8" stroke-linecap="round"/>
      <path d="M12 124 C40 122 64 116 86 104" fill="none" stroke="${P.amberHi}" stroke-width="7" stroke-linecap="round"/>
      <path d="M128 50 C160 52 176 78 172 106 C168 136 142 152 116 150 C92 148 78 132 80 110 C82 86 98 48 128 50 Z" fill="${P.amber}"/>
      <path d="M172 104 C168 134 142 152 116 150 C100 149 88 142 82 130 C100 140 128 138 146 126 C160 116 168 110 172 104 Z" fill="${P.amberLo}"/>
      <path d="M128 50 C160 52 176 78 172 106 C168 136 142 152 116 150 C92 148 78 132 80 110 C82 86 98 48 128 50 Z" fill="none" ${ln(3.5)}/>
      <path d="M108 70 C114 62 122 60 130 60" fill="none" stroke="${P.amberHi}" stroke-width="6" stroke-linecap="round"/>
      ${dots(116, 146, 102, e)}
      ${sign(e, 150, 16)}`, "Ori, the Aether mascot");
  }

  g.AbstractMascots = { orbit, probe, spark };
})(typeof window !== "undefined" ? window : globalThis);
