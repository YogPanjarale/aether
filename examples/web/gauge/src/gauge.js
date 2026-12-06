// The JavaScript side of `main.ae`'s `extern "js"` block. In a page these
// draw into the document; in Node they print.

const page = globalThis.document;

export function draw(label, celsius) {
  const text = `${label}: ${celsius.toFixed(1)} °C`;
  if (page) page.getElementById("reading").textContent = text;
  else console.log(text);
}

export function warn(text) {
  if (page) page.getElementById("warning").textContent = text;
  else console.log(`warning: ${text}`);
}
