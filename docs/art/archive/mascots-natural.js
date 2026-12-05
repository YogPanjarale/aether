/* Aether mascots, second pass: drawn as an illustrator would, not as geometry.
   Organic outlines, coloured line art, soft volume shading with a cel shadow, a slight
   three-quarter turn, and anime eyes with lids and lashes. Every function returns an SVG string. */
(function (g) {
  "use strict";

  const C = {
    // Ori's body
    bodyHi: "#FFF3DC", body: "#FFD8A0", bodyLo: "#F3AE68", bodyLine: "#B9773A", cel: "#EE9F58",
    // eyes and face
    lid: "#2A2F57", irisTop: "#2A2F57", irisMid: "#4D63B8", irisLow: "#9DBDFF", pupil: "#1C2045",
    mouth: "#B84A5F", mouthLine: "#8E3A4A", tongue: "#FF9FB0", blush: "#FF9DB5",
    // skin and hair (chibi form)
    skinHi: "#FFF5EE", skin: "#FFE6D6", skinLine: "#C98F7A", skinCel: "#F7CDBD",
    hairHi: "#A9ADE0", hair: "#6A6FA8", hairLo: "#4C508E", hairLine: "#33365F",
    tights: "#3E4270",
    // details
    panelHi: "#B8CEFA", panel: "#6F92E2", panelLine: "#4F5FA6", strut: "#7C86B0",
    ringHi: "#FFFFFF", ring: "#C8CFEE", ringLo: "#A7B1DC", moonLine: "#9AA6D6",
    star: "#FFD36E", starLine: "#D9963A", glow: "#FFE7A8",
    drop: "#CFE6FF", dropLine: "#8DB3E6", ink: "#47507A",
    // sidekicks
    chipHi: "#8E98C2", chip: "#69739F", chipLo: "#4E5782", chipLine: "#363D63", pin: "#D5DBEC", pinLine: "#8E98B8",
    ghostHi: "#FFFFFF", ghost: "#EEF3FF", ghostLo: "#D3DDF7", ghostLine: "#7F8CC0", bar: "#BFD0FA",
    steelHi: "#E6EAF5", steel: "#C3CBE0", steelLo: "#97A2C2", steelLine: "#5F6A8E", screen: "#2E3658", mint: "#9FE3CF"
  };

  let n = 0;
  const uid = () => "o" + (++n);
  const svg = (vb, body, label) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${vb}" role="img" aria-label="${label}">${body}</svg>`;
  const ln = (col, w = 2.2) => `stroke="${col}" stroke-width="${w}" stroke-linejoin="round" stroke-linecap="round"`;
  const radial = (id, stops, cx = 0.38, cy = 0.3, r = 0.85) =>
    `<radialGradient id="${id}" cx="${cx}" cy="${cy}" r="${r}">${stops.map(([o, c, a = 1]) => `<stop offset="${o}" stop-color="${c}" stop-opacity="${a}"/>`).join("")}</radialGradient>`;
  const linear = (id, stops, x2 = 0, y2 = 1) =>
    `<linearGradient id="${id}" x1="0" y1="0" x2="${x2}" y2="${y2}">${stops.map(([o, c, a = 1]) => `<stop offset="${o}" stop-color="${c}" stop-opacity="${a}"/>`).join("")}</linearGradient>`;

  /* Shared defs for one drawing. */
  function defs(id) {
    return `<defs>
      ${linear(id + "iris", [[0, C.irisTop], [0.5, C.irisMid], [1, C.irisLow]])}
      ${radial(id + "blush", [[0, C.blush, 0.8], [1, C.blush, 0]], 0.5, 0.5, 0.5)}
      ${radial(id + "ground", [[0, "#2E3658", 0.2], [1, "#2E3658", 0]], 0.5, 0.5, 0.5)}
      ${radial(id + "glow", [[0, C.glow, 0.9], [1, C.glow, 0]], 0.5, 0.5, 0.5)}
      ${radial(id + "moon", [[0, "#FFFFFF"], [1, "#DCE2F6"]], 0.35, 0.3, 0.8)}
      ${linear(id + "panel", [[0, C.panelHi], [1, C.panel]], 1, 1)}
      ${linear(id + "ring", [[0, C.ringLo], [0.45, C.ringHi], [1, C.ring]], 1, 0)}
    </defs>`;
  }

  /* A four-pointed star with curved sides, as a pen would draw it. */
  const star = (x, y, r, fill = C.star) =>
    `<path d="M${x} ${y - r} C${x + r * 0.14} ${y - r * 0.36} ${x + r * 0.36} ${y - r * 0.14} ${x + r} ${y} C${x + r * 0.36} ${y + r * 0.14} ${x + r * 0.14} ${y + r * 0.36} ${x} ${y + r} C${x - r * 0.14} ${y + r * 0.36} ${x - r * 0.36} ${y + r * 0.14} ${x - r} ${y} C${x - r * 0.36} ${y - r * 0.14} ${x - r * 0.14} ${y - r * 0.36} ${x} ${y - r} Z" fill="${fill}" ${ln(C.starLine, 1.5)}/>`;

  /* One anime eye. side: -1 for the viewer's left eye, 1 for the right. */
  function eye(id, x, y, s, side, expr) {
    const L = C.lid;
    if (expr === "joy")
      return `<path d="M${x - 10 * s} ${y + 3 * s} Q${x} ${y - 10 * s} ${x + 10 * s} ${y + 3 * s}" fill="none" ${ln(L, 3.4)}/>`;
    if (expr === "sleepy")
      return `<path d="M${x - 10 * s} ${y + 1 * s} Q${x} ${y + 8 * s} ${x + 10 * s} ${y + 1 * s}" fill="none" ${ln(L, 3)}/>
        <path d="M${x + side * 10 * s} ${y + 1 * s} l${side * 3 * s} ${-1.5 * s}" ${ln(L, 2)}/>`;
    if (expr === "panic") {
      const d = -side;
      return `<path d="M${x - d * 9 * s} ${y - 8 * s} L${x + d * 7 * s} ${y} L${x - d * 9 * s} ${y + 8 * s}" fill="none" ${ln(L, 3.4)}/>
        <path d="M${x - 3 * s} ${y + 12 * s} q-3 6 0 9 q3 -3 0 -9 Z" fill="${C.drop}" ${ln(C.dropLine, 1)}/>`;
    }
    const look = expr === "confused" ? -2.2 * s : 0;
    return `<path d="M${x - 9.5 * s} ${y - 3 * s} C${x - 10 * s} ${y - 14 * s} ${x + 10 * s} ${y - 14 * s} ${x + 9.5 * s} ${y - 3 * s} L${x + 9.5 * s} ${y + 6 * s} C${x + 9.5 * s} ${y + 16 * s} ${x - 9.5 * s} ${y + 16 * s} ${x - 9.5 * s} ${y + 6 * s} Z" fill="url(#${id}iris)"/>
      <ellipse cx="${x + 1 * s}" cy="${y + 2.5 * s + look}" rx="${5 * s}" ry="${6.4 * s}" fill="${C.pupil}" opacity=".78"/>
      <path d="M${x - 12 * s} ${y - 7 * s} C${x - 6 * s} ${y - 16 * s} ${x + 7 * s} ${y - 16 * s} ${x + 12 * s} ${y - 8 * s}" fill="none" ${ln(L, 3.3)}/>
      <path d="M${x + side * 12 * s} ${y + (side < 0 ? -7 : -8) * s} l${side * 3.4 * s} ${-2.6 * s}" ${ln(L, 2.2)}/>
      <ellipse cx="${x - 3.6 * s}" cy="${y - 4.6 * s + look}" rx="${4 * s}" ry="${5.2 * s}" transform="rotate(-18 ${x - 3.6 * s} ${y - 4.6 * s})" fill="#fff"/>
      <circle cx="${x + 4.2 * s}" cy="${y + 7 * s}" r="${1.9 * s}" fill="#fff"/>
      <circle cx="${x + 5 * s}" cy="${y - 6 * s + look}" r="${1.1 * s}" fill="#fff" opacity=".9"/>`;
  }

  function mouth(x, y, expr, s = 1) {
    if (expr === "panic")
      return `<path d="M${x - 6 * s} ${y + 4 * s} C${x - 6 * s} ${y - 4 * s} ${x + 6 * s} ${y - 4 * s} ${x + 6 * s} ${y + 4 * s} C${x + 3 * s} ${y + 9 * s} ${x - 3 * s} ${y + 9 * s} ${x - 6 * s} ${y + 4 * s} Z" fill="${C.mouth}" ${ln(C.mouthLine, 1.3)}/>
        <ellipse cx="${x}" cy="${y + 5 * s}" rx="${3 * s}" ry="${1.6 * s}" fill="${C.tongue}"/>`;
    if (expr === "confused")
      return `<path d="M${x - 6 * s} ${y + 1 * s} C${x - 3 * s} ${y - 2 * s} ${x - 1 * s} ${y + 3 * s} ${x + 2 * s} ${y + 1 * s} C${x + 4 * s} ${y - 1 * s} ${x + 5 * s} ${y} ${x + 6 * s} ${y + 1 * s}" fill="none" ${ln(C.mouthLine, 2)}/>`;
    if (expr === "sleepy")
      return `<ellipse cx="${x}" cy="${y + 2 * s}" rx="${2.4 * s}" ry="${2.8 * s}" fill="${C.mouth}" ${ln(C.mouthLine, 1)}/>`;
    if (expr === "joy")
      return `<path d="M${x - 8 * s} ${y - 1 * s} C${x - 6 * s} ${y + 10 * s} ${x + 6 * s} ${y + 10 * s} ${x + 8 * s} ${y - 1 * s} C${x + 3 * s} ${y + 1 * s} ${x - 3 * s} ${y + 1 * s} ${x - 8 * s} ${y - 1 * s} Z" fill="${C.mouth}" ${ln(C.mouthLine, 1.3)}/>
        <ellipse cx="${x}" cy="${y + 5 * s}" rx="${3.6 * s}" ry="${2 * s}" fill="${C.tongue}"/>`;
    return `<path d="M${x - 6 * s} ${y - 1 * s} Q${x} ${y + 8 * s} ${x + 6 * s} ${y - 1.5 * s} Q${x} ${y + 2 * s} ${x - 6 * s} ${y - 1 * s} Z" fill="${C.mouth}" ${ln(C.mouthLine, 1.2)}/>
      <ellipse cx="${x + 0.5 * s}" cy="${y + 3 * s}" rx="${2.4 * s}" ry="${1.2 * s}" fill="${C.tongue}"/>`;
  }

  /* Soft blush with the little diagonal strokes anime uses for flushed cheeks. */
  const blush = (id, x, y, w) => `<ellipse cx="${x}" cy="${y}" rx="${w}" ry="${w * 0.55}" fill="url(#${id}blush)"/>
    <path d="M${x - w * 0.45} ${y + 2} l3 -4 M${x - w * 0.05} ${y + 2} l3 -4 M${x + w * 0.35} ${y + 2} l3 -4" ${ln("#EE8AA3", 1.2)} opacity=".65"/>`;

  /* Signs that carry an expression's meaning, placed near the head. */
  function signs(id, expr, x, y, dx = x - 20, dy = y + 40) {
    if (expr === "confused")
      return `<path d="M${x} ${y} C${x} ${y - 9} ${x + 15} ${y - 10} ${x + 15} ${y - 1} C${x + 15} ${y + 5} ${x + 7} ${y + 6} ${x + 7} ${y + 13}" fill="none" ${ln(C.starLine, 3.2)}/>
        <circle cx="${x + 7}" cy="${y + 20}" r="2.4" fill="${C.starLine}"/>
        <path d="M${dx} ${dy} C${dx - 6} ${dy + 10} ${dx - 4} ${dy + 16} ${dx + 1} ${dy + 16} C${dx + 6} ${dy + 16} ${dx + 7} ${dy + 10} ${dx} ${dy} Z" fill="${C.drop}" ${ln(C.dropLine, 1.2)}/>
        <ellipse cx="${dx - 1}" cy="${dy + 11}" rx="1.3" ry="2.2" fill="#fff"/>`;
    if (expr === "sleepy")
      return `<path d="M${x} ${y + 12} h8 l-8 8 h8 M${x + 13} ${y - 4} h11 l-11 11 h11" fill="none" ${ln("#8E9AC8", 2.4)}/>`;
    if (expr === "panic")
      return `<path d="M${x - 2} ${y + 4} q4 -8 2 -16 M${x + 8} ${y + 6} q6 -6 8 -15 M${x + 16} ${y + 12} q8 -4 12 -11" fill="none" ${ln(C.ink, 2.4)}/>`;
    if (expr === "joy")
      return `<circle cx="${x + 8}" cy="${y + 4}" r="11" fill="url(#${id}glow)"/>${star(x + 8, y + 4, 8)}${star(x + 24, y + 22, 5, "#FFF0C2")}`;
    return "";
  }

  /* ---------- Ori, sprite form ---------- */
  function oriSprite(o = {}) {
    const e = o.expr || "happy", id = uid();
    const ringT = "rotate(-10 110 132)";
    const armL = e === "panic"
      ? `M58 116 C48 102 38 92 31 96 C24 101 33 113 52 128 Z`
      : `M54 130 C41 132 35 144 39 152 C43 159 55 155 60 144 Z`;
    const armR = e === "wave" || e === "panic"
      ? `M162 114 C170 100 182 88 191 92 C198 97 192 109 170 128 Z`
      : `M164 132 C177 134 183 146 179 153 C175 160 163 155 160 144 Z`;
    return svg("0 0 220 220", `${defs(id)}
      <defs>${radial(id + "body", [[0, C.bodyHi], [0.42, C.body], [1, C.bodyLo]], 0.36, 0.28, 0.82)}</defs>
      <ellipse cx="108" cy="198" rx="56" ry="8" fill="url(#${id}ground)"/>
      <g transform="${ringT}"><ellipse cx="110" cy="132" rx="96" ry="20" fill="none" stroke="url(#${id}ring)" stroke-width="4.5" opacity=".9"/></g>
      <path d="M80 172 C71 172 65 178 67 184 C69 191 88 191 94 186 C98 182 95 173 80 172 Z" fill="${C.cel}" ${ln(C.bodyLine)}/>
      <path d="M126 174 C138 172 149 178 147 185 C145 192 127 192 121 187 C117 183 117 175 126 174 Z" fill="${C.cel}" ${ln(C.bodyLine)}/>
      <path d="${armL}" fill="${C.body}" ${ln(C.bodyLine)}/>
      <path d="${armR}" fill="${C.body}" ${ln(C.bodyLine)}/>
      ${e === "wave" ? `<path d="M198 80 Q205 89 201 99 M204 72 Q214 86 207 102" fill="none" ${ln(C.ringLo, 2)} opacity=".8"/>` : ""}
      <path d="M72 84 Q60 74 52 68" fill="none" ${ln(C.strut, 3)}/>
      <path d="M150 82 Q158 72 166 64" fill="none" ${ln(C.strut, 3)}/>
      <path d="M21 52 L54 43 L60 70 L27 79 Z" fill="url(#${id}panel)" ${ln(C.panelLine, 2)}/>
      <path d="M37.5 47.5 L43.5 74.5 M24 65.5 L57 56.5" ${ln("#DCE7FF", 1.3)} opacity=".9"/>
      <path d="M25 56 L36 53 L37 57 L26 60 Z" fill="#fff" opacity=".4"/>
      <path d="M161 40 L193 49 L186 75 L154 66 Z" fill="url(#${id}panel)" ${ln(C.panelLine, 2)}/>
      <path d="M177 44.5 L170 70.5 M157.5 53 L189.5 62" ${ln("#DCE7FF", 1.3)} opacity=".9"/>
      <path d="M163 45 L173 48 L172 52 L162 49 Z" fill="#fff" opacity=".4"/>
      <path d="M110 63 C110 51 113 42 118 34" fill="none" ${ln(C.bodyLine, 2.6)}/>
      <circle cx="119" cy="28" r="15" fill="url(#${id}glow)"/>
      ${star(119, 28, 11)}
      <path d="M108 62 C146 60 174 88 172 124 C170 158 144 180 107 179 C69 178 44 157 46 121 C48 87 72 64 108 62 Z" fill="url(#${id}body)" ${ln(C.bodyLine, 2.4)}/>
      <path d="M171 118 C169 154 143 178 107 178 C82 177 61 167 51 149 C71 163 101 166 127 158 C150 150 165 135 171 118 Z" fill="${C.cel}" opacity=".5"/>
      <ellipse cx="80" cy="86" rx="15" ry="7.5" transform="rotate(-36 80 86)" fill="#fff" opacity=".62"/>
      <ellipse cx="97" cy="73" rx="4" ry="2.4" transform="rotate(-15 97 73)" fill="#fff" opacity=".6"/>
      <path d="M165 100 C169 112 169 128 165 141" fill="none" stroke="#fff" stroke-width="2.6" stroke-linecap="round" opacity=".35"/>
      ${blush(id, 84, 134, 11)}${blush(id, 146, 133, 9)}
      ${eye(id, 95, 116, 1, -1, e)}${eye(id, 133, 115, 0.92, 1, e)}
      ${mouth(116, 136, e)}
      <g transform="${ringT}"><path d="M14 132 A96 20 0 0 0 206 132" fill="none" stroke="url(#${id}ring)" stroke-width="6" stroke-linecap="round"/></g>
      <circle cx="193" cy="127" r="8" fill="url(#${id}moon)" ${ln(C.moonLine, 1.2)}/>
      <circle cx="190" cy="125" r="1.6" fill="#C9D1EE"/><circle cx="195" cy="130" r="1.1" fill="#C9D1EE"/>
      ${signs(id, e, 138, 18, 158, 90)}`, "Ori, the Aether mascot");
  }

  /* ---------- Ori, chibi form ---------- */
  function oriKid(o = {}) {
    const e = o.expr || "happy", id = uid();
    const up = e === "wave" || e === "panic";
    const rightArm = up
      ? `<path d="M148 166 C158 152 166 138 170 128 C174 120 184 122 182 131 C178 146 168 162 156 176 Z" fill="url(#${id}poncho)" ${ln(C.bodyLine)}/>
         <path d="M171 124 C168 115 179 110 186 116 C191 122 183 131 176 129 Z" fill="${C.skin}" ${ln(C.skinLine, 1.8)}/>`
      : `<path d="M154 194 C148 198 150 208 158 209 C166 210 168 200 162 195 Z" fill="${C.skin}" ${ln(C.skinLine, 1.8)}/>`;
    const leftArm = e === "panic"
      ? `<path d="M74 166 C64 152 56 138 52 128 C48 120 38 122 40 131 C44 146 54 162 66 176 Z" fill="url(#${id}poncho)" ${ln(C.bodyLine)}/>
         <path d="M51 124 C54 115 43 110 36 116 C31 122 39 131 46 129 Z" fill="${C.skin}" ${ln(C.skinLine, 1.8)}/>`
      : `<path d="M66 194 C60 198 62 208 70 209 C78 210 80 200 74 195 Z" fill="${C.skin}" ${ln(C.skinLine, 1.8)}/>`;
    return svg("0 0 220 260", `${defs(id)}
      <defs>
        ${radial(id + "poncho", [[0, "#FFE9C8"], [0.5, "#FFC98A"], [1, "#F2A65A"]], 0.4, 0.2, 0.9)}
        ${radial(id + "skin", [[0, C.skinHi], [1, C.skin]], 0.4, 0.35, 0.7)}
        ${linear(id + "hair", [[0, C.hair], [1, C.hairLo]])}
        ${linear(id + "halo", [[0, "#F2B05E"], [0.5, "#FFF3C4"], [1, "#FFD36E"]], 1, 0)}
      </defs>
      <ellipse cx="110" cy="246" rx="50" ry="7" fill="url(#${id}ground)"/>
      <path d="M54 112 C48 62 80 34 112 34 C146 34 174 62 168 112 C167 140 171 160 176 176 C164 181 153 174 149 165 L149 128 L73 128 L73 165 C67 175 56 180 45 176 C51 160 55 140 54 112 Z" fill="url(#${id}hair)" ${ln(C.hairLine)}/>
      <path d="M96 212 L96 232 C96 236 104 236 104 232 L104 212 Z" fill="${C.tights}"/>
      <path d="M116 212 L116 232 C116 236 124 236 124 232 L124 212 Z" fill="${C.tights}"/>
      <path d="M89 233 C89 241 107 243 107 235 C107 230 92 228 89 233 Z" fill="${C.cel}" ${ln(C.bodyLine, 1.8)}/>
      <path d="M113 235 C113 243 131 241 131 233 C128 228 113 230 113 235 Z" fill="${C.cel}" ${ln(C.bodyLine, 1.8)}/>
      <path d="M70 160 C84 150 138 150 152 160 C160 178 166 196 170 212 C150 222 72 222 52 212 C56 196 62 178 70 160 Z" fill="url(#${id}poncho)" ${ln(C.bodyLine)}/>
      <path d="M152 160 C160 178 166 196 170 212 C160 216 150 218 140 219 C146 200 146 180 140 162 Z" fill="${C.cel}" opacity=".45"/>
      <path d="M90 178 C88 190 86 202 84 214 M134 178 C136 190 138 202 140 214" fill="none" ${ln("#E29A55", 1.5)} opacity=".7"/>
      ${star(111, 194, 9, "#FFF3C4")}
      ${leftArm}${rightArm}
      ${e === "wave" ? `<path d="M192 108 Q199 116 196 126 M198 100 Q208 114 202 130" fill="none" ${ln(C.ringLo, 2)} opacity=".8"/>` : ""}
      <path d="M101 146 L101 157 C106 160 116 160 121 157 L121 146 Z" fill="${C.skinCel}"/>
      <path d="M82 156 C90 170 106 173 111 165 C116 173 132 170 140 156 C126 162 96 162 82 156 Z" fill="#FFF6E8" ${ln(C.bodyLine, 1.6)}/>
      <path d="M66 104 C66 74 86 58 111 58 C137 58 156 74 156 104 C156 130 138 150 111 151 C85 151 66 131 66 104 Z" fill="url(#${id}skin)" ${ln(C.skinLine, 2)}/>
      <path d="M70 98 C82 88 100 84 112 86 C126 84 142 88 153 98 C150 84 140 74 112 74 C84 74 72 84 70 98 Z" fill="${C.skinCel}" opacity=".7"/>
      ${blush(id, 82, 130, 12)}${blush(id, 142, 129, 10)}
      ${eye(id, 92, 114, 1.12, -1, e)}${eye(id, 131, 113, 1.04, 1, e)}
      ${mouth(112, 134, e, 0.9)}
      <path d="M62 104 C56 66 82 40 112 40 C144 40 166 64 160 104 C156 92 150 84 144 80 C146 90 144 98 140 104 C136 90 128 82 120 78 C122 88 118 96 112 102 C110 90 104 82 96 80 C96 90 92 98 86 104 C84 94 80 88 74 84 C74 92 70 98 62 104 Z" fill="url(#${id}hair)" ${ln(C.hairLine)}/>
      <path d="M80 58 C92 50 104 48 116 49 C110 52 100 55 90 61 Z" fill="${C.hairHi}" opacity=".75"/>
      <path d="M126 50 C135 51 143 55 149 61 C141 58 133 56 127 55 Z" fill="${C.hairHi}" opacity=".75"/>
      <path d="M66 100 C58 122 58 146 66 168 C72 162 76 150 76 136 C76 124 74 112 72 104 Z" fill="url(#${id}hair)" ${ln(C.hairLine)}/>
      <path d="M155 100 C165 124 165 148 157 166 C151 160 147 148 147 134 C147 122 149 110 151 104 Z" fill="url(#${id}hair)" ${ln(C.hairLine)}/>
      <path d="M69 120 C67 136 67 150 69 160 M154 122 C156 136 156 148 154 158" fill="none" ${ln(C.hairLo, 1.4)}/>
      <path d="M112 41 C106 28 114 18 126 20 C118 24 115 31 116 41 Z" fill="url(#${id}hair)" ${ln(C.hairLine, 1.8)}/>
      <path d="M64 86 L79 80 L82 89 L67 95 Z" fill="url(#${id}panel)" ${ln(C.panelLine, 1.6)}/>
      <path d="M143 80 L158 85 L155 94 L140 89 Z" fill="url(#${id}panel)" ${ln(C.panelLine, 1.6)}/>
      <ellipse cx="112" cy="27" rx="46" ry="10" transform="rotate(-6 112 27)" fill="none" stroke="${C.glow}" stroke-width="9" opacity=".35"/>
      <ellipse cx="112" cy="27" rx="46" ry="10" transform="rotate(-6 112 27)" fill="none" stroke="url(#${id}halo)" stroke-width="4"/>
      <circle cx="157" cy="21" r="5.5" fill="url(#${id}moon)" ${ln(C.moonLine, 1.1)}/>
      ${signs(id, e, 172, 40, 150, 96)}`, "Ori, the Aether mascot");
  }

  /* ---------- Sidekicks: same rendering, kept simple ---------- */
  function pico(o = {}) {
    const e = o.expr || "happy", id = uid();
    const pin = (x, y, w, h) => `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="2" fill="${C.pin}" ${ln(C.pinLine, 1.3)}/>`;
    const pins = [0, 1, 2, 3].map((i) => pin(44, 80 + i * 14, 14, 7) + pin(162, 80 + i * 14, 14, 7) + pin(79 + i * 16, 50, 7, 14)).join("");
    return svg("0 0 220 220", `${defs(id)}
      <defs>${radial(id + "chip", [[0, C.chipHi], [0.55, C.chip], [1, C.chipLo]], 0.35, 0.25, 0.9)}</defs>
      <ellipse cx="110" cy="200" rx="46" ry="7" fill="url(#${id}ground)"/>
      ${pins}
      <path d="M86 146 C86 160 85 172 84 182 M134 146 C134 160 135 172 136 182" fill="none" ${ln(C.pinLine, 6)}/>
      <path d="M86 146 C86 160 85 172 84 182 M134 146 C134 160 135 172 136 182" fill="none" ${ln(C.pin, 3.5)}/>
      <path d="M74 182 C72 190 92 192 94 186 C95 181 78 178 74 182 Z M126 186 C128 192 148 190 146 182 C142 178 125 181 126 186 Z" fill="${C.cel}" ${ln(C.bodyLine, 1.6)}/>
      <path d="M72 60 C96 56 126 56 150 60 C156 62 160 66 160 72 C162 96 162 124 160 144 C159 150 154 154 148 154 C124 157 96 157 72 154 C66 153 61 149 61 143 C59 120 59 96 61 72 C61 65 65 61 72 60 Z" fill="url(#${id}chip)" ${ln(C.chipLine, 2.2)}/>
      <path d="M160 92 C162 116 161 136 159 146 C150 150 130 152 110 152 C134 144 152 124 160 92 Z" fill="${C.chipLo}" opacity=".5"/>
      <circle cx="76" cy="74" r="4" fill="${C.pin}" opacity=".8"/>
      <ellipse cx="88" cy="68" rx="12" ry="4" transform="rotate(-8 88 68)" fill="#fff" opacity=".25"/>
      ${blush(id, 80, 124, 9)}${blush(id, 140, 123, 8)}
      ${eye(id, 94, 104, 0.92, -1, e)}${eye(id, 127, 103, 0.86, 1, e)}
      ${mouth(110, 124, e, 0.85)}
      ${signs(id, e, 170, 36)}`, "Pico, the embedded mascot");
  }

  function wisp(o = {}) {
    const e = o.expr || "happy", id = uid();
    return svg("0 0 220 220", `${defs(id)}
      <defs>${radial(id + "ghost", [[0, C.ghostHi], [0.6, C.ghost], [1, C.ghostLo]], 0.35, 0.3, 0.9)}</defs>
      <ellipse cx="110" cy="200" rx="32" ry="5" fill="url(#${id}ground)"/>
      <path d="M50 116 C38 112 32 120 36 128 C40 134 50 130 56 124 Z" fill="${C.ghost}" ${ln(C.ghostLine, 2)}/>
      <path d="${e === "wave" ? "M164 108 C172 94 182 86 188 90 C194 96 186 106 170 120 Z" : "M164 116 C176 112 182 120 178 128 C174 134 164 130 158 124 Z"}" fill="${C.ghost}" ${ln(C.ghostLine, 2)}/>
      <path d="M58 74 C58 56 70 48 86 48 L136 48 C152 48 164 56 164 74 L164 150 C160 162 150 164 142 154 C136 146 128 146 122 156 C116 166 104 166 98 156 C92 146 84 146 78 154 C70 164 60 162 58 150 Z" fill="url(#${id}ghost)" ${ln(C.ghostLine, 2.2)}/>
      <path d="M60 72 C60 57 71 50 86 50 L136 50 C151 50 162 57 162 72 Z" fill="${C.bar}"/>
      <path d="M58 72 L164 72" ${ln(C.ghostLine, 1.8)}/>
      <circle cx="72" cy="61" r="3.2" fill="#fff"/><circle cx="83" cy="61" r="3.2" fill="#fff"/><circle cx="94" cy="61" r="3.2" fill="#fff"/>
      <path d="M162 90 C164 116 164 134 162 148 C156 156 148 156 142 150 C152 132 158 112 162 90 Z" fill="${C.ghostLo}" opacity=".55"/>
      ${blush(id, 80, 122, 9)}${blush(id, 140, 121, 8)}
      ${eye(id, 94, 104, 0.92, -1, e)}${eye(id, 127, 103, 0.86, 1, e)}
      ${mouth(110, 122, e, 0.85)}
      ${star(176, 40, 7)}
      ${signs(id, e, 168, 34)}`, "Wisp, the browser mascot");
  }

  function forge(o = {}) {
    const e = o.expr || "happy", id = uid();
    const eyesOn = e === "sleepy"
      ? `<path d="M84 92 Q92 98 100 92 M120 92 Q128 98 136 92" fill="none" ${ln(C.mint, 4)}/>`
      : e === "confused" || e === "panic"
        ? `<path d="M86 84 L96 92 L86 100 M134 84 L124 92 L134 100" fill="none" ${ln(C.mint, 4)}/>`
        : `<path d="M84 96 Q92 84 100 96 M120 96 Q128 84 136 96" fill="none" ${ln(C.mint, 4)}/>`;
    return svg("0 0 220 220", `${defs(id)}
      <defs>${radial(id + "steel", [[0, C.steelHi], [0.5, C.steel], [1, C.steelLo]], 0.35, 0.25, 0.9)}${linear(id + "scr", [[0, "#3C4672"], [1, C.screen]])}</defs>
      <ellipse cx="110" cy="200" rx="56" ry="8" fill="url(#${id}ground)"/>
      <path d="M110 58 C110 48 112 42 116 36" fill="none" ${ln(C.steelLine, 2.6)}/>
      <circle cx="117" cy="32" r="12" fill="url(#${id}glow)"/><circle cx="117" cy="32" r="5.5" fill="${C.star}" ${ln(C.starLine, 1.4)}/>
      <path d="M50 102 C40 104 38 126 46 134 C52 138 60 132 60 124 Z" fill="url(#${id}steel)" ${ln(C.steelLine, 2)}/>
      <path d="${e === "wave" ? "M160 100 C166 84 176 74 184 78 C190 84 182 98 166 116 Z" : "M170 102 C180 104 182 126 174 134 C168 138 160 132 160 124 Z"}" fill="url(#${id}steel)" ${ln(C.steelLine, 2)}/>
      <path d="M66 172 C66 166 92 166 94 172 L94 184 C92 190 68 190 66 184 Z M126 172 C128 166 154 166 154 172 L154 184 C152 190 128 190 126 184 Z" fill="#3E4270" ${ln(C.steelLine, 1.8)}/>
      <path d="M70 58 C96 54 124 54 150 58 C158 60 164 66 164 74 L164 160 C164 168 158 174 150 174 C124 177 96 177 70 174 C62 174 56 168 56 160 L56 74 C56 66 62 60 70 58 Z" fill="url(#${id}steel)" ${ln(C.steelLine, 2.2)}/>
      <path d="M164 96 L164 160 C164 168 158 174 150 174 C136 175 124 176 112 176 C138 162 158 134 164 96 Z" fill="${C.steelLo}" opacity=".45"/>
      <path d="M72 76 C72 70 76 68 82 68 L138 68 C144 68 148 70 148 76 L148 108 C148 114 144 116 138 116 L82 116 C76 116 72 114 72 108 Z" fill="url(#${id}scr)" ${ln(C.steelLine, 1.8)}/>
      <path d="M78 74 L104 74 L92 84 L78 84 Z" fill="#fff" opacity=".12"/>
      ${eyesOn}
      <circle cx="82" cy="108" r="4" fill="${C.blush}" opacity=".8"/><circle cx="138" cy="108" r="4" fill="${C.blush}" opacity=".8"/>
      <path d="M103 104 Q110 110 117 104" fill="none" ${ln(C.mint, 3)}/>
      <path d="M74 128 C96 126 124 126 146 128 M74 144 C96 142 124 142 146 144" fill="none" ${ln(C.steelLo, 6)}/>
      <circle cx="140" cy="128" r="2.6" fill="${C.mint}"/>
      ${signs(id, e, 170, 40)}`, "Forge, the native mascot");
  }

  g.AetherMascots = { oriSprite, oriKid, pico, wisp, forge, COLORS: C };
})(typeof window !== "undefined" ? window : globalThis);
