// Build-time syntax highlighting for the guide's code blocks.
// Languages: aether (via the editor grammar), diag (compiler output), sh, toml, text.

const esc = (s) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
const span = (cls, s) => `<span class="${cls}">${esc(s)}</span>`;

// Aether is highlighted with the VS Code extension's TextMate grammar
// (editors/vscode/syntaxes), so the guide and the editor always agree. The
// grammar's scopes map onto the site's token classes below.
const fs = require("fs");
const path = require("path");
const vsctm = require("vscode-textmate");
const oniguruma = require("vscode-oniguruma");

const GRAMMAR = path.join(__dirname, "..", "..", "editors", "vscode", "syntaxes", "aether.tmLanguage.json");
let grammar = null;

// Loads the grammar once; call before the first highlight().
async function init() {
  const wasm = fs.readFileSync(require.resolve("vscode-oniguruma/release/onig.wasm"));
  await oniguruma.loadWASM(wasm.buffer.slice(wasm.byteOffset, wasm.byteOffset + wasm.byteLength));
  const registry = new vsctm.Registry({
    onigLib: Promise.resolve({
      createOnigScanner: (patterns) => new oniguruma.OnigScanner(patterns),
      createOnigString: (s) => new oniguruma.OnigString(s),
    }),
    loadGrammar: async (scope) =>
      scope === "source.aether" ? vsctm.parseRawGrammar(fs.readFileSync(GRAMMAR, "utf8"), GRAMMAR) : null,
  });
  grammar = await registry.loadGrammar("source.aether");
}

// Scope prefix -> class, checked from the innermost scope outwards; the
// first scope with a match decides.
const SCOPE_CLASSES = [
  ["comment.line.documentation", "c doc"],
  ["comment", "c"],
  ["storage.type.string.tag", "tl"],
  ["string", "s"],
  ["constant.numeric", "n"],
  ["keyword.other.unit", "n"],
  ["entity.name.function.macro", "mac"],
  ["entity.other.attribute-name", "at"],
  ["punctuation.definition.attribute", "at"],
  ["constant.language", "lit"],
  ["support.constant.variant", "lit"],
  ["variable.language", "k"],
  ["keyword.operator.word", "k"],
  ["keyword.operator", "o"],
  ["keyword", "k"],
  ["storage.modifier.access", "k"],
  ["entity.name.function", "f"],
  ["entity.name.type", "t"],
  ["variable.other.constant", "t"],
  ["variable.other.enummember", "t"],
  ["punctuation.accessor", "o"],
];

function classFor(scopes, text) {
  if (text === ":" && scopes.some((s) => s.startsWith("punctuation.separator"))) return "o";
  for (let i = scopes.length - 1; i >= 0; i--) {
    for (const [prefix, cls] of SCOPE_CLASSES) {
      if (scopes[i] === prefix || scopes[i].startsWith(prefix + ".")) return cls;
    }
  }
  return null;
}

function aether(code) {
  if (!grammar) throw new Error("highlight.init() must run before highlighting Aether");
  let stack = vsctm.INITIAL;
  const lines = [];
  for (const line of code.split("\n")) {
    const result = grammar.tokenizeLine(line, stack);
    stack = result.ruleStack;
    // Merge neighbouring tokens with the same class into one span.
    let html = "";
    let cls = null;
    let text = "";
    const flush = () => {
      if (text) html += cls ? span(cls, text) : esc(text);
      text = "";
    };
    for (const t of result.tokens) {
      const piece = line.slice(t.startIndex, t.endIndex);
      const c = /^\s*$/.test(piece) && cls !== "c" && cls !== "c doc" && cls !== "s" ? cls : classFor(t.scopes, piece);
      if (c !== cls) {
        flush();
        cls = c;
      }
      text += piece;
    }
    flush();
    lines.push(html);
  }
  return lines.join("\n");
}

function diag(code) {
  return code
    .split("\n")
    .map((line) => {
      let m;
      if ((m = line.match(/^(error(?:\[\w+\])?)(:)(.*)$/))) return span("d-err", m[1]) + esc(m[2]) + span("d-msg", m[3]);
      if ((m = line.match(/^(warning(?:\[\w+\])?)(:)(.*)$/))) return span("d-warn", m[1]) + esc(m[2]) + span("d-msg", m[3]);
      if ((m = line.match(/^(\s*=?\s*)(note|help|assumption)(:)(.*)$/))) return esc(m[1]) + span(m[2] === "help" ? "d-help" : "d-note", m[2]) + esc(m[3]) + esc(m[4]);
      if ((m = line.match(/^(\s*-->)(.*)$/))) return span("d-dim", m[1]) + esc(m[2]);
      if ((m = line.match(/^(\s*\d*\s*\|)(.*)$/))) {
        const rest = m[2]
          .replace(/(\^+)([^\n]*)/, (_, a, b) => `\u0000${a}${b}\u0001`)
          .replace(/(?<![\^\-])(-{2,})([^\n\u0000]*)/, (_, a, b) => `\u0002${a}${b}\u0003`);
        return span("d-dim", m[1]) + esc(rest).replace(/\u0000([^\u0001]*)\u0001/, '<span class="d-err">$1</span>').replace(/\u0002([^\u0003]*)\u0003/, '<span class="d-sec">$1</span>');
      }
      if ((m = line.match(/^(\s*)(ok|PASS|passed)\b(.*)$/))) return esc(m[1]) + span("d-ok", m[2]) + esc(m[3]);
      if ((m = line.match(/^(\s*)(FAIL|failed)\b(.*)$/))) return esc(m[1]) + span("d-err", m[2]) + esc(m[3]);
      return esc(line);
    })
    .join("\n");
}

function sh(code) {
  return code
    .split("\n")
    .map((line) => {
      if (line.startsWith("$ ")) return span("p", "$ ") + span("cmd", line.slice(2));
      if (/^\s*#/.test(line)) return span("c", line);
      return diag(line);
    })
    .join("\n");
}

function toml(code) {
  return code
    .split("\n")
    .map((line) => {
      let m;
      if ((m = line.match(/^(\s*)(#.*)$/))) return esc(m[1]) + span("c", m[2]);
      if ((m = line.match(/^(\s*)(\[[^\]]+\])(.*)$/))) return esc(m[1]) + span("t", m[2]) + esc(m[3]);
      if ((m = line.match(/^(\s*)([\w.-]+)(\s*=\s*)(.*?)(\s*#.*)?$/))) {
        const val = m[4].replace(/("(?:[^"\\]|\\.)*")|(\b\d[\w.]*\b|\btrue\b|\bfalse\b)|([^"\d]+)/g, (t, s, n) => (s ? span("s", s) : n ? span("n", n) : esc(t)));
        return esc(m[1]) + span("k", m[2]) + esc(m[3]) + val + (m[5] ? span("c", m[5]) : "");
      }
      return esc(line);
    })
    .join("\n");
}

function highlight(code, lang) {
  switch (lang) {
    case "aether":
    case "ae":
      return aether(code);
    case "diag":
      return diag(code);
    case "sh":
    case "console":
      return sh(code);
    case "toml":
      return toml(code);
    default:
      return esc(code);
  }
}

module.exports = { highlight, init };
