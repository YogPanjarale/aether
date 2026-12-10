// The game's screen, keyboard and trigonometry, for `src/main.ae`.
// Aether works out what to draw; these functions only put it on a canvas.

const canvas = document.getElementById("screen");
const ctx = canvas.getContext("2d");
const held = new Set();
const keys = { forward: ["ArrowUp", "KeyW"], back: ["ArrowDown", "KeyS"], left: ["ArrowLeft", "KeyA"], right: ["ArrowRight", "KeyD"] };
const order = [keys.forward, keys.back, keys.left, keys.right];
addEventListener("keydown", (e) => {
  if (order.flat().includes(e.code)) {
    held.add(e.code);
    e.preventDefault();
  }
});
addEventListener("keyup", (e) => held.delete(e.code));
addEventListener("blur", () => held.clear());
// On-screen buttons, for touch screens: `data-key="0"` is forward, and so on.
for (const b of document.querySelectorAll("[data-key]")) {
  const code = order[Number(b.dataset.key)][0];
  b.addEventListener("pointerdown", () => held.add(code));
  for (const ev of ["pointerup", "pointerleave", "pointercancel"]) b.addEventListener(ev, () => held.delete(code));
}

// 0 forward, 1 back, 2 turn left, 3 turn right.
export function held_key(k) {
  return order[k]?.some((c) => held.has(c)) ? 1 : 0;
}

export function sin(x) {
  return Math.sin(x);
}

export function cos(x) {
  return Math.cos(x);
}

// The sky and the floor, before the walls.
export function begin(columns) {
  const w = canvas.width / columns;
  ctx.fillStyle = "#11131c";
  ctx.fillRect(0, 0, canvas.width, canvas.height / 2);
  ctx.fillStyle = "#2a2622";
  ctx.fillRect(0, canvas.height / 2, canvas.width, canvas.height / 2);
  canvas.dataset.w = w;
}

// One column of wall: `height` in hundredths of the screen's height,
// `light` from 0 to 100, `kind` the wall's material.
const colours = [
  [150, 160, 175], // hull plating
  [190, 120, 70], // service panels
  [70, 220, 120], // the beacon
];
export function column(x, height, light, kind) {
  const w = Number(canvas.dataset.w);
  const h = (Math.min(height, 400) / 100) * canvas.height;
  const [r, g, b] = colours[kind] ?? colours[0];
  const f = light / 100;
  ctx.fillStyle = `rgb(${r * f | 0},${g * f | 0},${b * f | 0})`;
  ctx.fillRect(Math.floor(x * w), (canvas.height - h) / 2, Math.ceil(w), h);
}

export function status(text) {
  document.getElementById("status").textContent = text;
}
