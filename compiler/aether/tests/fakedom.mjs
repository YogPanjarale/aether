// A tiny stand-in for the DOM, enough for `web.dom` in Node. The tests in
// `build.rs` copy it beside the program they run.
class El {
  constructor(tag, id) { this.tag = tag; this.id = id; this.children = []; this.parent = null; this.attrs = {}; this.classes = new Set(); this.listeners = {}; this._text = ""; this.value = ""; }
  get textContent() { return this._text + this.children.map((c) => c.textContent).join(""); }
  set textContent(t) { this._text = String(t); this.children = []; }
  setAttribute(n, v) { this.attrs[n] = v; if (n === "id") this.id = v; }
  get classList() { const s = this.classes; return { toggle: (n, on) => (on ? s.add(n) : s.delete(n)) }; }
  appendChild(c) { c.remove(); c.parent = this; this.children.push(c); return c; }
  remove() { if (this.parent) { this.parent.children = this.parent.children.filter((x) => x !== this); this.parent = null; } }
  replaceChildren() { this.children = []; this._text = ""; }
  addEventListener(name, f) { (this.listeners[name] ??= []).push(f); }
  dispatch(name) { for (const f of this.listeners[name] ?? []) f({ preventDefault() {} }); }
  html() { const inner = this._text + this.children.map((c) => c.html()).join(""); return `<${this.tag}${this.id ? ` id="${this.id}"` : ""}${this.classes.size ? ` class="${[...this.classes].join(" ")}"` : ""}>${inner}</${this.tag}>`; }
}
const body = new El("body");
const all = (e) => [e, ...e.children.flatMap(all)];
export const document = {
  body,
  createElement: (tag) => new El(tag),
  querySelector: (sel) => all(body).find((e) => sel.startsWith("#") && e.id === sel.slice(1)) ?? null,
};
export function element(tag, id, parent = body) { const e = new El(tag, id); parent.appendChild(e); return e; }
