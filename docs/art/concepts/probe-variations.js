/* Variations on the Probe direction: a small satellite whose lens is its only face. */
(function (g) {
  "use strict";
  const P = {
    line: "#16203D", navy: "#0B1430", amber: "#F2A541", amberLo: "#D9862A", amberHi: "#FFC874",
    cream: "#F4EBDD", creamHi: "#FBF6EE", creamLo: "#D9D0C2", slate: "#8C97B8", slateHi: "#C9D0E6",
    panel: "#4C6FCF", panelHi: "#8FB0FF", mint: "#6FD6B4"
  };
  const ln = (w = 3, c = P.line) => `stroke="${c}" stroke-width="${w}" stroke-linejoin="round" stroke-linecap="round"`;
  const svg = (body) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 200" role="img" aria-label="Aether probe mascot">${body}</svg>`;
  const shadow = (rx = 40) => `<ellipse cx="100" cy="184" rx="${rx}" ry="6" fill="${P.navy}" opacity=".12"/>`;

  /* The lens: the probe's only expression. */
  function lens(e, x, y, r, iris = P.amber) {
    const bezel = `<circle cx="${x}" cy="${y}" r="${r}" fill="${P.navy}" ${ln(3)}/>`;
    if (e === "joy" || e === "wave") return bezel + `<path d="M${x - r * 0.6} ${y - r * 0.15} Q${x} ${y + r * 0.75} ${x + r * 0.6} ${y - r * 0.15}" fill="none" ${ln(r * 0.24, iris)}/>`;
    if (e === "sleepy") return bezel + `<path d="M${x - r * 0.6} ${y + r * 0.1} H${x + r * 0.6}" ${ln(r * 0.24, iris)}/>`;
    if (e === "panic") return bezel + `<circle cx="${x}" cy="${y}" r="${r * 0.32}" fill="none" ${ln(r * 0.16, iris)}/><circle cx="${x}" cy="${y}" r="${r * 0.09}" fill="${iris}"/>`;
    const dx = e === "confused" ? r * 0.16 : 0, dy = e === "confused" ? -r * 0.16 : 0, k = e === "confused" ? 0.82 : 1;
    return bezel + `<circle cx="${x + dx}" cy="${y + dy}" r="${r * 0.46 * k}" fill="${iris}"/><circle cx="${x + dx}" cy="${y + dy}" r="${r * 0.2 * k}" fill="${P.navy}"/><circle cx="${x + dx - r * 0.18}" cy="${y + dy - r * 0.18}" r="${r * 0.1}" fill="#fff"/>`;
  }

  /* A visor eye: one amber bar behind dark glass. */
  function visor(e, x, y, w, h) {
    const glass = `<rect x="${x - w / 2}" y="${y - h / 2}" width="${w}" height="${h}" rx="${h / 2}" fill="${P.navy}" ${ln(3)}/>
      <path d="M${x - w / 2 + 8} ${y - h / 2 + 5} H${x - w / 2 + 22}" stroke="#fff" stroke-width="2.5" stroke-linecap="round" opacity=".25"/>`;
    if (e === "joy" || e === "wave") return glass + `<path d="M${x - 16} ${y - 3} Q${x - 9} ${y + 6} ${x - 2} ${y - 3} M${x + 2} ${y - 3} Q${x + 9} ${y + 6} ${x + 16} ${y - 3}" fill="none" ${ln(4, P.amber)}/>`;
    if (e === "sleepy") return glass + `<path d="M${x - 16} ${y + 1} H${x - 3} M${x + 3} ${y + 1} H${x + 16}" ${ln(4, P.amber)}/>`;
    if (e === "panic") return glass + `<path d="M${x - 15} ${y - 5} L${x - 6} ${y} L${x - 15} ${y + 5} M${x + 15} ${y - 5} L${x + 6} ${y} L${x + 15} ${y + 5}" fill="none" ${ln(3.5, P.amber)}/>`;
    const tilt = e === "confused" ? 3 : 0;
    return glass + `<rect x="${x - 15}" y="${y - 5 - tilt}" width="10" height="10" rx="3" fill="${P.amber}"/><rect x="${x + 5}" y="${y - 5 + (tilt ? -1 : 0)}" width="${tilt ? 8 : 10}" height="${tilt ? 8 : 10}" rx="3" fill="${P.amber}"/>`;
  }

  function sign(e, x, y) {
    if (e === "confused") return `<path d="M${x} ${y} C${x} ${y - 10} ${x + 16} ${y - 10} ${x + 16} ${y} C${x + 16} ${y + 7} ${x + 8} ${y + 7} ${x + 8} ${y + 14}" fill="none" ${ln(4.5, P.amberLo)}/><circle cx="${x + 8}" cy="${y + 22}" r="2.8" fill="${P.amberLo}"/>`;
    if (e === "sleepy") return `<path d="M${x} ${y + 10} h9 l-9 9 h9 M${x + 14} ${y - 6} h12 l-12 12 h12" fill="none" ${ln(3.6, P.slate)}/>`;
    if (e === "panic") return `<path d="M${x} ${y + 12} l4 -16 M${x + 12} ${y + 14} l8 -14 M${x + 22} ${y + 20} l12 -10" fill="none" ${ln(3.6)}/>`;
    if (e === "joy") return `<path d="M${x + 8} ${y - 6} v16 M${x} ${y + 2} h16" ${ln(3.6, P.amberLo)}/><path d="M${x + 26} ${y + 14} v9 M${x + 21.5} ${y + 18.5} h9" ${ln(3, P.amberLo)}/>`;
    return "";
  }

  const panel = (pts, cells) => `<path d="M${pts.map((p) => p.join(" ")).join(" L")} Z" fill="${P.panel}" ${ln(3)}/><path d="${cells}" stroke="${P.panelHi}" stroke-width="2" stroke-linecap="round"/>`;

  /* A. The original: rounded box, two square wings, a dish. */
  function classic(o = {}) {
    const e = o.expr || "happy", t = e === "wave" ? -14 : -6;
    const body = "M78 62 C90 58 110 58 122 62 C132 66 136 76 136 90 L136 116 C136 132 128 140 114 142 C104 143 96 143 86 142 C72 140 64 132 64 116 L64 90 C64 76 68 66 78 62 Z";
    return svg(`${shadow()}<g transform="rotate(${t} 100 100)">
      <path d="M70 100 H40 M130 100 H160" ${ln(4)}/>
      ${panel([[8, 84], [40, 84], [40, 116], [8, 116]], "M18.7 85 V115 M29.3 85 V115 M9 100 H39")}
      ${panel([[160, 84], [192, 84], [192, 116], [160, 116]], "M170.7 85 V115 M181.3 85 V115 M161 100 H191")}
      <path d="M100 60 V44" ${ln(4)}/><path d="M88 44 C92 34 108 34 112 44 Z" fill="${P.cream}" ${ln(3)}/>
      <path d="${body}" fill="${P.cream}"/>
      <path d="M136 96 L136 116 C136 132 128 140 114 142 C104 143 96 143 86 142 C78 141 72 138 68 132 C84 136 110 134 124 124 C132 118 135 108 136 96 Z" fill="${P.creamLo}"/>
      <path d="${body}" fill="none" ${ln(3.5)}/>
      ${lens(e, 100, 100, 22)}
      <path d="M74 126 H88" ${ln(3, P.slate)}/><circle cx="126" cy="126" r="3.5" fill="${P.mint}"/>
    </g>${sign(e, 142, 22)}`);
  }

  /* B. CubeSat: a true cube seen from above, long deployed wings, a whip antenna. */
  function cubesat(o = {}) {
    const e = o.expr || "happy", t = e === "wave" ? -10 : 0;
    return svg(`${shadow(46)}<g transform="rotate(${t} 100 100)">
      <path d="M62 102 H44 M156 92 H170" ${ln(4)}/>
      ${panel([[4, 88], [44, 92], [44, 114], [4, 118]], "M17.3 89.5 V116.5 M30.7 90.8 V115.2 M5 103 H43")}
      ${panel([[170, 78], [198, 74], [198, 100], [170, 104]], "M184 76 V102 M171 89 H197")}
      <path d="M128 60 C130 46 134 36 140 28" fill="none" ${ln(3)}/><circle cx="141" cy="26" r="5" fill="${P.amber}" ${ln(2.5)}/>
      <path d="M62 70 L84 54 L158 54 L136 70 Z" fill="${P.creamHi}" ${ln(3.5)}/>
      <path d="M136 70 L158 54 L158 126 L136 142 Z" fill="${P.creamLo}" ${ln(3.5)}/>
      <path d="M62 70 H136 V142 H62 Z" fill="${P.cream}" ${ln(3.5)}/>
      <path d="M70 78 H128 V134 H70 Z" fill="none" stroke="${P.creamLo}" stroke-width="2"/>
      ${lens(e, 99, 106, 20)}
      <circle cx="144" cy="80" r="3" fill="${P.mint}"/>
    </g>${sign(e, 150, 8)}`);
  }

  /* C. Capsule: an upright pill with panel "ears" and a thruster. */
  function capsule(o = {}) {
    const e = o.expr || "happy", t = e === "wave" ? -12 : -4;
    return svg(`${shadow(36)}<g transform="rotate(${t} 100 100)">
      <path d="M76 70 L58 58 M124 70 L142 58" ${ln(4)}/>
      <g transform="rotate(-32 44 48)">${panel([[24, 38], [64, 38], [64, 58], [24, 58]], "M37.3 39 V57 M50.7 39 V57 M25 48 H63")}</g>
      <g transform="rotate(32 156 48)">${panel([[136, 38], [176, 38], [176, 58], [136, 58]], "M149.3 39 V57 M162.7 39 V57 M137 48 H175")}</g>
      <path d="M88 150 H112 L118 164 H82 Z" fill="${P.slate}" ${ln(3)}/>
      <rect x="70" y="48" width="60" height="106" rx="30" fill="${P.cream}"/>
      <path d="M130 88 V124 C130 141 117 154 100 154 C90 154 82 150 77 143 C98 146 122 132 130 88 Z" fill="${P.creamLo}"/>
      <rect x="70" y="48" width="60" height="106" rx="30" fill="none" ${ln(3.5)}/>
      <circle cx="100" cy="46" r="5" fill="${P.amber}" ${ln(2.5)}/>
      ${lens(e, 100, 92, 19)}
      <path d="M86 126 H114" ${ln(3, P.slate)}/><path d="M86 136 H104" ${ln(3, P.slate)}/>
    </g>${sign(e, 144, 18)}`);
  }

  /* D. Round: a small sphere with an equator band and swept-back whips. */
  function round(o = {}) {
    const e = o.expr || "happy", t = e === "wave" ? -12 : 0;
    return svg(`${shadow(38)}<g transform="rotate(${t} 100 100)">
      <path d="M72 78 L30 38 M82 68 L58 20" ${ln(3)}/><circle cx="30" cy="38" r="4" fill="${P.amber}" ${ln(2.2)}/><circle cx="58" cy="20" r="4" fill="${P.amber}" ${ln(2.2)}/>
      ${panel([[150, 118], [186, 104], [192, 124], [156, 138]], "M168 111 L174 131 M153 128 L189 114")}
      <path d="M138 116 L152 124" ${ln(4)}/>
      <circle cx="100" cy="106" r="44" fill="${P.cream}"/>
      <path d="M144 104 C142 132 122 150 98 150 C80 150 66 142 59 128 C80 140 118 136 144 104 Z" fill="${P.creamLo}"/>
      <path d="M57 112 C78 124 122 124 143 110" fill="none" stroke="${P.slate}" stroke-width="5" stroke-linecap="round"/>
      <circle cx="100" cy="106" r="44" fill="none" ${ln(3.5)}/>
      ${lens(e, 106, 96, 19)}
    </g>${sign(e, 140, 14)}`);
  }

  /* E. Visor: a wide box with dark glass and two amber pixels for eyes. */
  function visorBot(o = {}) {
    const e = o.expr || "happy", t = e === "wave" ? -12 : -4;
    const body = "M66 64 C76 58 124 58 134 64 C142 68 144 78 144 92 L144 120 C144 134 136 142 122 143 C108 144 92 144 78 143 C64 142 56 134 56 120 L56 92 C56 78 58 68 66 64 Z";
    return svg(`${shadow(44)}<g transform="rotate(${t} 100 100)">
      <path d="M56 100 H44 M144 100 H156" ${ln(4)}/>
      ${panel([[14, 66], [44, 66], [44, 134], [14, 134]], "M29 67 V133 M15 89 H43 M15 111 H43")}
      ${panel([[156, 66], [186, 66], [186, 134], [156, 134]], "M171 67 V133 M157 89 H185 M157 111 H185")}
      <path d="M100 58 V42" ${ln(4)}/><circle cx="100" cy="38" r="5" fill="${P.amber}" ${ln(2.5)}/>
      <path d="${body}" fill="${P.cream}"/>
      <path d="M144 100 L144 120 C144 134 136 142 122 143 C108 144 92 144 78 143 C70 142 64 139 60 133 C88 138 128 132 144 100 Z" fill="${P.creamLo}"/>
      <path d="${body}" fill="none" ${ln(3.5)}/>
      ${visor(e, 100, 96, 66, 28)}
      <path d="M70 126 H84" ${ln(3, P.slate)}/><circle cx="128" cy="126" r="3.5" fill="${P.mint}"/>
    </g>${sign(e, 146, 20)}`);
  }

  /* F. Warm: the classic shapes in amber, with a navy lens and a blue glint. */
  function warm(o = {}) {
    const e = o.expr || "happy", t = e === "wave" ? -14 : -6;
    const body = "M78 62 C90 58 110 58 122 62 C132 66 136 76 136 90 L136 116 C136 132 128 140 114 142 C104 143 96 143 86 142 C72 140 64 132 64 116 L64 90 C64 76 68 66 78 62 Z";
    return svg(`${shadow()}<g transform="rotate(${t} 100 100)">
      <path d="M70 100 H40 M130 100 H160" ${ln(4)}/>
      ${panel([[8, 84], [40, 84], [40, 116], [8, 116]], "M18.7 85 V115 M29.3 85 V115 M9 100 H39")}
      ${panel([[160, 84], [192, 84], [192, 116], [160, 116]], "M170.7 85 V115 M181.3 85 V115 M161 100 H191")}
      <path d="M100 60 V40" ${ln(4)}/><path d="M84 40 C90 26 110 26 116 40 Z" fill="${P.cream}" ${ln(3)}/>
      <path d="${body}" fill="${P.amber}"/>
      <path d="M136 96 L136 116 C136 132 128 140 114 142 C104 143 96 143 86 142 C78 141 72 138 68 132 C84 136 110 134 124 124 C132 118 135 108 136 96 Z" fill="${P.amberLo}"/>
      <path d="M74 80 C76 70 82 66 92 65" fill="none" stroke="${P.amberHi}" stroke-width="5" stroke-linecap="round"/>
      <path d="${body}" fill="none" ${ln(3.5)}/>
      ${lens(e, 100, 102, 22, P.panelHi)}
    </g>${sign(e, 142, 18)}`);
  }

  g.ProbeVariations = { classic, cubesat, capsule, round, visorBot, warm };
})(typeof window !== "undefined" ? window : globalThis);
