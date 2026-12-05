/* Aether mascots: concept drawings.
   Every function returns an SVG string, so the same art works in the concept board,
   the gallery and the docs site. Original characters; no shapes from other mascots. */
(function (g) {
  "use strict";

  const PALETTES = {
    logo: {
      ink: "#1B2547", navy: "#0B1430", amber: "#F2A541", amberL: "#FFD596", amberD: "#D9861A",
      cream: "#FFF4DF", panel: "#3C6FD8", panelL: "#9CBBFF", mint: "#6FD6B4", blush: "#FF8FAB",
      ring: "#5E6A87", skin: "#FFE6D4", hair: "#24305E", steel: "#9AA6C4", steelD: "#5E6A87",
      chip: "#2B3556", chipL: "#3E4B78", wisp: "#EEF4FF", white: "#FFFFFF", drop: "#9BD3FF"
    },
    pastel: {
      ink: "#47507A", navy: "#2E3658", amber: "#FFC27A", amberL: "#FFE3BC", amberD: "#F0A050",
      cream: "#FFF8EC", panel: "#7FA6F0", panelL: "#C6D8FF", mint: "#9FE3CF", blush: "#FFB3C6",
      ring: "#A3ADCB", skin: "#FFEDE2", hair: "#6A6FA8", steel: "#C3CBE0", steelD: "#8F9AB8",
      chip: "#6A7398", chipL: "#8790B5", wisp: "#F6F9FF", white: "#FFFFFF", drop: "#BFE4FF"
    }
  };

  const DEFAULT_PAL = "pastel";
  const DEFAULT_HAND = "sketch";

  /* Hand-drawn finish. Every drawing is built from clean shapes, then rendered as:
     a wobble filter (lines and edges drift like a pen line), paper grain,
     hatched shading, a faint second pencil pass and, for crayon, colour that bleeds past the line. */
  const HANDS = {
    none: null,
    light:  { wob: 2.2, freq: 0.04,  over: 0,    grain: 0.16, hatch: false, bleed: 0 },
    sketch: { wob: 3.2, freq: 0.035, over: 0.45, grain: 0.26, hatch: true,  bleed: 0 },
    crayon: { wob: 4.2, freq: 0.03,  over: 0.55, grain: 0.42, hatch: true,  bleed: 0.5 }
  };

  let n = 0, cur = {};
  const uid = () => "m" + (++n);
  const hand = () => HANDS[cur.hand || DEFAULT_HAND];

  function svg(vb, body, label) {
    const h = hand(), c = PALETTES[cur.palette || DEFAULT_PAL], id = cur.sid;
    let defs = "";
    body = body.replace(/<defs>([\s\S]*?)<\/defs>/g, (_, d) => { defs += d; return ""; });
    const open = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${vb}" role="img" aria-label="${label}">`;
    if (!h) return `${open}<defs>${defs}</defs>${body}</svg>`;
    const seed = (n * 13) % 89 + 1;
    const hex = (x) => [1, 3, 5].map((i) => (parseInt(x.slice(i, i + 2), 16) / 255).toFixed(3));
    const [ir, ig, ib] = hex(c.ink);
    // The second pencil pass copies only the visible dark lines of the finished drawing
    // (alpha from darkness), so hidden shapes never show through.
    const over = h.over ? `
      <feColorMatrix in="d" type="matrix" values="0 0 0 0 ${ir}  0 0 0 0 ${ig}  0 0 0 0 ${ib}  ${(-6 * 0.2126 * h.over).toFixed(3)} ${(-6 * 0.7152 * h.over).toFixed(3)} ${(-6 * 0.0722 * h.over).toFixed(3)} 0 ${(3 * h.over).toFixed(3)}" result="l"/>
      <feComposite in="l" in2="d" operator="in" result="li"/>
      <feOffset in="li" dx="1.5" dy="-1.3" result="lo"/>
      <feTurbulence type="fractalNoise" baseFrequency="${h.freq * 1.3}" numOctaves="2" seed="${seed + 31}" result="n2"/>
      <feDisplacementMap in="lo" in2="n2" scale="${h.wob * 1.4}" xChannelSelector="G" yChannelSelector="R" result="od"/>` : "";
    defs += `<filter id="w${id}" x="-8%" y="-8%" width="116%" height="116%" color-interpolation-filters="sRGB">
      <feTurbulence type="fractalNoise" baseFrequency="${h.freq}" numOctaves="2" seed="${seed}" result="n"/>
      <feDisplacementMap in="SourceGraphic" in2="n" scale="${h.wob}" xChannelSelector="R" yChannelSelector="G" result="d"/>
      <feTurbulence type="fractalNoise" baseFrequency="1.1" numOctaves="1" seed="${seed + 7}" result="g"/>
      <feColorMatrix in="g" type="matrix" values="0 0 0 0 0  0 0 0 0 0  0 0 0 0 0  ${h.grain} 0 0 0 ${(-h.grain * 0.3).toFixed(3)}" result="ga"/>
      <feComposite in="ga" in2="d" operator="in" result="gm"/>
      <feComposite in="gm" in2="d" operator="over" result="main"/>${over}
      <feMerge><feMergeNode in="main"/>${h.over ? '<feMergeNode in="od"/>' : ""}</feMerge></filter>
      <filter id="v${id}" x="-8%" y="-8%" width="116%" height="116%">
      <feTurbulence type="fractalNoise" baseFrequency="${h.freq}" numOctaves="2" seed="${seed + 50}" result="n"/>
      <feDisplacementMap in="SourceGraphic" in2="n" scale="${h.wob * 1.6}" xChannelSelector="R" yChannelSelector="G"/></filter>
      <pattern id="h${id}" width="5" height="5" patternUnits="userSpaceOnUse" patternTransform="rotate(-35)"><path d="M0 0V5" stroke="${c.ink}" stroke-width="1.1" opacity=".3"/></pattern>`;
    const style = `<style>.ae-fo *{stroke:none!important}</style>`;
    const layers = [];
    if (h.bleed) layers.push(`<g class="ae-fo" transform="translate(3.5 3)" opacity="${h.bleed}" filter="url(#v${id})">${body}</g>`);
    layers.push(`<g filter="url(#w${id})">${body}</g>`);
    return `${open}${style}<defs>${defs}</defs>${layers.join("")}</svg>`;
  }

  /* Hatched shading: the part of shadeShape that lies inside clipShape. */
  let k = 0;
  function shade(clipShape, shadeShape) {
    if (!hand() || !hand().hatch) return "";
    const cid = "k" + cur.sid + "_" + (++k);
    return `<clipPath id="${cid}">${clipShape}</clipPath><g clip-path="url(#${cid})">${shadeShape.replace("/>", ` fill="url(#h${cur.sid})"/>`)}</g>`;
  }
  const stroke = (c, w = 3.5) => `stroke="${c.ink}" stroke-width="${w}" stroke-linejoin="round" stroke-linecap="round"`;

  /* Eyes shared by the whole cast: big anime eyes with two highlights. */
  function eyes(c, pts, rx, ry, expr) {
    return pts.map(([x, y], i) => {
      if (expr === "sleepy")
        return `<path d="M${x - rx} ${y} Q${x} ${y + ry * 0.7} ${x + rx} ${y}" fill="none" ${stroke(c, 3)}/>`;
      if (expr === "joy")
        return `<path d="M${x - rx} ${y + 3} Q${x} ${y - ry * 0.9} ${x + rx} ${y + 3}" fill="none" ${stroke(c, 3.5)}/>`;
      if (expr === "panic") {
        const d = i === 0 ? 1 : -1;
        return `<path d="M${x - d * rx} ${y - ry * 0.6} L${x + d * rx * 0.7} ${y} L${x - d * rx} ${y + ry * 0.6}" fill="none" ${stroke(c, 3.5)}/>`;
      }
      const look = expr === "confused" ? -2 : 0;
      return `<ellipse cx="${x}" cy="${y}" rx="${rx}" ry="${ry}" fill="${c.navy}"/>
        <ellipse cx="${x}" cy="${y + ry * 0.38}" rx="${rx * 0.78}" ry="${ry * 0.5}" fill="${c.panel}" opacity=".85"/>
        <circle cx="${x - rx * 0.35 + look}" cy="${y - ry * 0.42 + look}" r="${rx * 0.45}" fill="#fff"/>
        <circle cx="${x + rx * 0.38}" cy="${y + ry * 0.42}" r="${rx * 0.18}" fill="#fff"/>`;
    }).join("");
  }

  function mouth(c, x, y, expr) {
    if (expr === "panic") return `<ellipse cx="${x}" cy="${y + 3}" rx="6.5" ry="8" fill="${c.ink}"/><ellipse cx="${x}" cy="${y + 7}" rx="4" ry="3" fill="${c.blush}"/>`;
    if (expr === "confused") return `<path d="M${x - 9} ${y + 2} q4.5 -5 9 0 t9 0" fill="none" ${stroke(c, 3)}/>`;
    if (expr === "sleepy") return `<ellipse cx="${x}" cy="${y + 2}" rx="3.2" ry="3.8" fill="${c.ink}"/>`;
    if (expr === "joy") return `<path d="M${x - 8} ${y - 1} Q${x} ${y + 12} ${x + 8} ${y - 1} Z" fill="${c.ink}"/>`;
    return `<path d="M${x - 7} ${y} Q${x} ${y + 7} ${x + 7} ${y}" fill="none" ${stroke(c, 3)}/>`;
  }

  const blush = (c, pts) => pts.map(([x, y]) => `<ellipse cx="${x}" cy="${y}" rx="8.5" ry="4.5" fill="${c.blush}" opacity=".75"/>`).join("");

  /* Little extras that carry the meaning of an expression at icon size. */
  function extras(c, expr, at) {
    const [x, y] = at;
    if (expr === "confused")
      return `<circle cx="${x}" cy="${y}" r="17" fill="#fff" ${stroke(c, 3)}/>
        <text x="${x}" y="${y + 8}" text-anchor="middle" font-family="system-ui,Segoe UI,sans-serif" font-weight="800" font-size="24" fill="${c.amberD}">?</text>
        <path d="M${x - 34} ${y + 34} q-6 9 0 13 q6 -4 0 -13 Z" fill="${c.drop}" ${stroke(c, 2)}/>`;
    if (expr === "panic")
      return `<path d="M${x - 8} ${y - 10} l4 16 M${x + 6} ${y - 12} l-1 17 M${x + 18} ${y - 6} l-6 14" ${stroke(c, 3.5)}/>`;
    if (expr === "sleepy")
      return `<text x="${x - 6}" y="${y + 10}" font-family="system-ui,Segoe UI,sans-serif" font-weight="800" font-size="18" fill="${c.ring}">z</text>
        <text x="${x + 6}" y="${y - 6}" font-family="system-ui,Segoe UI,sans-serif" font-weight="800" font-size="24" fill="${c.ring}">Z</text>`;
    if (expr === "joy")
      return `<path d="M${x} ${y - 12} L${x + 3} ${y - 3} L${x + 12} ${y} L${x + 3} ${y + 3} L${x} ${y + 12} L${x - 3} ${y + 3} L${x - 12} ${y} L${x - 3} ${y - 3} Z" fill="${c.amber}" ${stroke(c, 2)}/>`;
    return "";
  }

  const sparkle = (c, x, y, r = 12) =>
    `<path d="M${x} ${y - r} L${x + r * 0.25} ${y - r * 0.25} L${x + r} ${y} L${x + r * 0.25} ${y + r * 0.25} L${x} ${y + r} L${x - r * 0.25} ${y + r * 0.25} L${x - r} ${y} L${x - r * 0.25} ${y - r * 0.25} Z" fill="${c.amber}" ${stroke(c, 2.5)}/>`;

  const panel = (c, x, y, rot, w = 36, h = 24) =>
    `<g transform="translate(${x} ${y}) rotate(${rot})"><rect x="${-w / 2}" y="${-h / 2}" width="${w}" height="${h}" rx="3" fill="${c.panel}" ${stroke(c, 3)}/>
     <path d="M${-w / 6} ${-h / 2 + 2}V${h / 2 - 2}M${w / 6} ${-h / 2 + 2}V${h / 2 - 2}M${-w / 2 + 2} 0H${w / 2 - 2}" stroke="${c.panelL}" stroke-width="2"/></g>`;

  /* ---------- Ori, direction A: satellite sprite ---------- */
  function oriSprite(o = {}) {
    const c = PALETTES[o.palette || DEFAULT_PAL], e = o.expr || "happy", id = uid();
    const up = e === "panic", wave = e === "wave";
    const armL = up ? [40, 86, -35] : [38, 134, 25];
    const armR = up || wave ? [160, 86, 35] : [162, 134, -25];
    const ring = (front) => `<g transform="rotate(-10 100 132)">${front
      ? `<path d="M12 132 A88 20 0 0 0 188 132" fill="none" stroke="${c.ring}" stroke-width="5" stroke-linecap="round"/>`
      : `<ellipse cx="100" cy="132" rx="88" ry="20" fill="none" stroke="${c.ring}" stroke-width="5"/>`}</g>`;
    return svg("0 0 200 200", `
      <defs><linearGradient id="${id}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${c.amberL}"/><stop offset="1" stop-color="${c.amber}"/></linearGradient></defs>
      <ellipse cx="100" cy="188" rx="46" ry="7" fill="${c.navy}" opacity=".14"/>
      ${ring(false)}
      <ellipse cx="80" cy="172" rx="14" ry="9" fill="${c.amberD}" ${stroke(c)}/>
      <ellipse cx="120" cy="172" rx="14" ry="9" fill="${c.amberD}" ${stroke(c)}/>
      <ellipse cx="${armL[0]}" cy="${armL[1]}" rx="10" ry="13" transform="rotate(${armL[2]} ${armL[0]} ${armL[1]})" fill="${c.amber}" ${stroke(c)}/>
      <ellipse cx="${armR[0]}" cy="${armR[1]}" rx="10" ry="13" transform="rotate(${armR[2]} ${armR[0]} ${armR[1]})" fill="${c.amber}" ${stroke(c)}/>
      <path d="M44 70 L60 80 M156 70 L140 80" ${stroke(c, 3.5)}/>
      ${panel(c, 34, 62, -22)}${panel(c, 166, 62, 22)}
      <path d="M100 60 V44" ${stroke(c, 3.5)}/>
      ${sparkle(c, 100, 34, 12)}
      <ellipse cx="100" cy="116" rx="62" ry="58" fill="url(#${id})" ${stroke(c)}/>
      <ellipse cx="100" cy="142" rx="34" ry="18" fill="${c.cream}" opacity=".55"/>
      ${shade(`<ellipse cx="100" cy="116" rx="62" ry="58"/>`, `<ellipse cx="140" cy="152" rx="52" ry="46"/>`)}
      ${eyes(c, [[78, 108], [122, 108]], 11, 14, e)}
      ${blush(c, [[63, 126], [137, 126]])}
      ${mouth(c, 100, 126, e)}
      ${ring(true)}
      <circle cx="174" cy="144" r="7" fill="${c.white}" ${stroke(c, 2.5)}/>
      ${extras(c, e, e === "joy" ? [160, 34] : [162, 38])}`, "Ori, the Aether mascot");
  }

  /* ---------- Ori, direction B: chibi kid ---------- */
  function oriKid(o = {}) {
    const c = PALETTES[o.palette || DEFAULT_PAL], e = o.expr || "happy", id = uid();
    const up = e === "panic" || e === "wave";
    const handL = e === "panic" ? [52, 150] : [58, 188];
    const handR = up ? [148, 150] : [142, 188];
    return svg("0 0 200 240", `
      <defs><linearGradient id="${id}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${c.amberL}"/><stop offset="1" stop-color="${c.amber}"/></linearGradient></defs>
      <ellipse cx="100" cy="230" rx="44" ry="7" fill="${c.navy}" opacity=".14"/>
      <ellipse cx="100" cy="26" rx="40" ry="9" fill="none" stroke="${c.amber}" stroke-width="5"/>
      <circle cx="137" cy="22" r="5.5" fill="${c.white}" ${stroke(c, 2.5)}/>
      <path d="M40 100 C36 50 70 34 100 34 C130 34 164 50 160 100 L162 152 Q150 160 140 148 L140 112 L60 112 L60 148 Q50 160 38 152 Z" fill="${c.hair}" ${stroke(c)}/>
      <rect x="84" y="196" width="13" height="24" rx="5" fill="${c.navy}" ${stroke(c, 3)}/>
      <rect x="103" y="196" width="13" height="24" rx="5" fill="${c.navy}" ${stroke(c, 3)}/>
      <ellipse cx="88" cy="222" rx="11" ry="6.5" fill="${c.amberD}" ${stroke(c, 3)}/>
      <ellipse cx="112" cy="222" rx="11" ry="6.5" fill="${c.amberD}" ${stroke(c, 3)}/>
      <path d="M66 150 Q100 140 134 150 L146 204 Q100 214 54 204 Z" fill="url(#${id})" ${stroke(c)}/>
      ${shade(`<path d="M66 150 Q100 140 134 150 L146 204 Q100 214 54 204 Z"/>`, `<ellipse cx="146" cy="210" rx="52" ry="34"/>`)}
      <path d="M80 150 Q100 168 120 150" fill="${c.cream}" ${stroke(c, 2.5)}/>
      ${sparkle(c, 100, 186, 9)}
      <circle cx="${handL[0]}" cy="${handL[1]}" r="9" fill="${c.skin}" ${stroke(c, 3)}/>
      <circle cx="${handR[0]}" cy="${handR[1]}" r="9" fill="${c.skin}" ${stroke(c, 3)}/>
      <ellipse cx="100" cy="102" rx="56" ry="52" fill="${c.skin}" ${stroke(c)}/>
      <path d="M44 102 C40 58 72 42 100 42 C128 42 160 58 156 102 C151 90 146 82 140 78 L134 96 L122 74 L108 94 L100 72 L92 94 L78 74 L66 96 L60 78 C54 84 48 92 44 102 Z" fill="${c.hair}" ${stroke(c, 3)}/>
      <path d="M46 98 Q38 128 50 150 Q60 132 58 104 Z" fill="${c.hair}" ${stroke(c, 3)}/>
      <path d="M154 98 Q162 128 150 150 Q140 132 142 104 Z" fill="${c.hair}" ${stroke(c, 3)}/>
      ${panel(c, 56, 72, -30, 20, 13)}${panel(c, 144, 72, 30, 20, 13)}
      ${eyes(c, [[80, 114], [120, 114]], 10, 13, e)}
      ${blush(c, [[66, 130], [134, 130]])}
      ${mouth(c, 100, 132, e)}
      ${extras(c, e, [164, 54])}`, "Ori, the Aether mascot");
  }

  /* ---------- Ori, direction C: logo glyph ---------- */
  function oriGlyph(o = {}) {
    const c = PALETTES[o.palette || DEFAULT_PAL], e = o.expr || "happy";
    return svg("0 0 200 200", `
      <circle cx="100" cy="100" r="86" fill="${c.navy}"/>
      <g transform="rotate(-24 100 100)"><ellipse cx="100" cy="100" rx="74" ry="26" fill="none" stroke="${c.ring}" stroke-width="6"/></g>
      <circle cx="100" cy="100" r="38" fill="${c.amber}"/>
      <g transform="rotate(-24 100 100)"><path d="M26 100 A74 26 0 0 0 174 100" fill="none" stroke="${c.ring}" stroke-width="6" stroke-linecap="round"/></g>
      <circle cx="160" cy="62" r="11" fill="#E6E9EF"/>
      ${eyes({ ...c, ink: c.navy }, [[87, 96], [113, 96]], 6, 8, e)}
      <ellipse cx="78" cy="110" rx="6" ry="3.5" fill="${c.blush}" opacity=".8"/>
      <ellipse cx="122" cy="110" rx="6" ry="3.5" fill="${c.blush}" opacity=".8"/>
      <path d="M95 110 Q100 115 105 110" fill="none" stroke="${c.navy}" stroke-width="2.5" stroke-linecap="round"/>`, "Ori, the Aether mascot");
  }

  /* ---------- Pico: embedded ---------- */
  function pico(o = {}) {
    const c = PALETTES[o.palette || DEFAULT_PAL], e = o.expr || "happy";
    const pins = [];
    for (let i = 0; i < 4; i++) {
      const p = 80 + i * 14;
      pins.push(`<rect x="46" y="${p}" width="14" height="7" rx="2" fill="${c.steel}" ${stroke(c, 2.5)}/>`);
      pins.push(`<rect x="140" y="${p}" width="14" height="7" rx="2" fill="${c.steel}" ${stroke(c, 2.5)}/>`);
      pins.push(`<rect x="${77 + i * 14}" y="52" width="7" height="14" rx="2" fill="${c.steel}" ${stroke(c, 2.5)}/>`);
    }
    return svg("0 0 200 200", `
      <ellipse cx="100" cy="186" rx="40" ry="6" fill="${c.navy}" opacity=".14"/>
      ${pins.join("")}
      <rect x="78" y="140" width="8" height="34" rx="3" fill="${c.steel}" ${stroke(c, 2.5)}/>
      <rect x="114" y="140" width="8" height="34" rx="3" fill="${c.steel}" ${stroke(c, 2.5)}/>
      <ellipse cx="80" cy="176" rx="11" ry="6" fill="${c.amberD}" ${stroke(c, 3)}/>
      <ellipse cx="120" cy="176" rx="11" ry="6" fill="${c.amberD}" ${stroke(c, 3)}/>
      <rect x="58" y="62" width="84" height="84" rx="12" fill="${c.chip}" ${stroke(c)}/>
      <rect x="65" y="69" width="70" height="70" rx="8" fill="${c.chipL}"/>
      ${shade(`<rect x="58" y="62" width="84" height="84" rx="12"/>`, `<ellipse cx="152" cy="152" rx="58" ry="50"/>`)}
      <circle cx="74" cy="78" r="3.5" fill="${c.steel}"/>
      ${eyes(c, [[86, 102], [114, 102]], 9, 11, e)}
      ${blush(c, [[74, 118], [126, 118]])}
      ${mouth({ ...c, ink: c.white }, 100, 120, e)}
      ${extras(c, e, [158, 44])}`, "Pico, the embedded mascot");
  }

  /* ---------- Wisp: browser ---------- */
  function wisp(o = {}) {
    const c = PALETTES[o.palette || DEFAULT_PAL], e = o.expr || "happy";
    return svg("0 0 200 200", `
      <ellipse cx="100" cy="188" rx="30" ry="5" fill="${c.navy}" opacity=".10"/>
      <ellipse cx="40" cy="112" rx="9" ry="12" transform="rotate(30 40 112)" fill="${c.wisp}" ${stroke(c)}/>
      <ellipse cx="160" cy="${e === "wave" ? 84 : 112}" rx="9" ry="12" transform="rotate(-30 160 112)" fill="${c.wisp}" ${stroke(c)}/>
      <path d="M50 68 Q50 46 72 46 H128 Q150 46 150 68 V150 Q142 164 132 152 Q122 140 112 152 Q100 166 88 152 Q78 140 68 152 Q58 164 50 150 Z" fill="${c.wisp}" ${stroke(c)}/>
      ${shade(`<path d="M50 68 Q50 46 72 46 H128 Q150 46 150 68 V150 Q142 164 132 152 Q122 140 112 152 Q100 166 88 152 Q78 140 68 152 Q58 164 50 150 Z"/>`, `<ellipse cx="154" cy="150" rx="46" ry="54"/>`)}
      <path d="M52 68 Q52 48 72 48 H128 Q148 48 148 68 Z" fill="${c.panelL}"/>
      <path d="M50 68 H150" ${stroke(c, 3)}/>
      <circle cx="64" cy="58" r="3.5" fill="#fff"/><circle cx="75" cy="58" r="3.5" fill="#fff"/><circle cx="86" cy="58" r="3.5" fill="#fff"/>
      ${eyes(c, [[84, 102], [116, 102]], 9.5, 12.5, e)}
      ${blush(c, [[70, 120], [130, 120]])}
      ${mouth(c, 100, 120, e)}
      ${sparkle(c, 164, 40, 8)}
      ${extras(c, e, [160, 40])}`, "Wisp, the browser mascot");
  }

  /* ---------- Forge: native ---------- */
  function forge(o = {}) {
    const c = PALETTES[o.palette || DEFAULT_PAL], e = o.expr || "happy";
    const eyesOnScreen = e === "sleepy" || e === "joy" || e === "happy"
      ? `<path d="M80 ${e === "sleepy" ? 90 : 94} Q88 ${e === "sleepy" ? 96 : 84} 96 ${e === "sleepy" ? 90 : 94} M104 ${e === "sleepy" ? 90 : 94} Q112 ${e === "sleepy" ? 96 : 84} 120 ${e === "sleepy" ? 90 : 94}" fill="none" stroke="${c.mint}" stroke-width="4.5" stroke-linecap="round"/>`
      : `<rect x="82" y="84" width="9" height="15" rx="4" fill="${c.mint}"/><rect x="109" y="84" width="9" height="15" rx="4" fill="${c.mint}"/>`;
    return svg("0 0 200 200", `
      <ellipse cx="100" cy="188" rx="50" ry="7" fill="${c.navy}" opacity=".14"/>
      <path d="M100 58 V44" ${stroke(c, 3.5)}/><circle cx="100" cy="40" r="6" fill="${c.amber}" ${stroke(c, 2.5)}/>
      <rect x="38" y="${e === "wave" ? 70 : 96}" width="18" height="34" rx="9" fill="${c.steel}" ${stroke(c)}/>
      <rect x="144" y="${e === "wave" || e === "panic" ? 70 : 96}" width="18" height="34" rx="9" fill="${c.steel}" ${stroke(c)}/>
      <rect x="60" y="164" width="34" height="16" rx="8" fill="${c.navy}" ${stroke(c, 3)}/>
      <rect x="106" y="164" width="34" height="16" rx="8" fill="${c.navy}" ${stroke(c, 3)}/>
      <rect x="54" y="58" width="92" height="110" rx="16" fill="${c.steel}" ${stroke(c)}/>
      ${shade(`<rect x="54" y="58" width="92" height="110" rx="16"/>`, `<ellipse cx="160" cy="172" rx="56" ry="62"/>`)}
      <rect x="66" y="70" width="68" height="44" rx="9" fill="${c.navy}"/>
      ${eyesOnScreen}
      <circle cx="76" cy="106" r="4" fill="${c.blush}" opacity=".9"/><circle cx="124" cy="106" r="4" fill="${c.blush}" opacity=".9"/>
      <path d="M94 104 Q100 109 106 104" fill="none" stroke="${c.mint}" stroke-width="3" stroke-linecap="round"/>
      <rect x="66" y="124" width="68" height="9" rx="4" fill="${c.steelD}"/>
      <rect x="66" y="140" width="68" height="9" rx="4" fill="${c.steelD}"/>
      <circle cx="126" cy="128.5" r="3" fill="${c.mint}"/>
      ${extras(c, e, [166, 44])}`, "Forge, the native mascot");
  }

  const wrap = (f) => (o = {}) => { cur = { ...o, sid: uid() }; return f(o); };
  g.AetherMascots = {
    PALETTES, HANDS,
    oriSprite: wrap(oriSprite), oriKid: wrap(oriKid), oriGlyph: wrap(oriGlyph),
    pico: wrap(pico), wisp: wrap(wisp), forge: wrap(forge)
  };
})(typeof window !== "undefined" ? window : globalThis);
