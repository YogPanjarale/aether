// Build-time syntax highlighting for the guide's code blocks.
// Languages: aether, diag (compiler output), sh, toml, text.

const esc = (s) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
const span = (cls, s) => `<span class="${cls}">${esc(s)}</span>`;

const KEYWORDS = new Set(`
  and as async await bound break comptime const continue deadline device board else ensures enum every extend
  false field fn for if impl import in invariant let loop match mode not or owns packet pool priority protocol pub raise reg
  requires return self Self shared state static struct supervise system task test trait true type unit uses var while channel
  quantity interrupt otherwise enter assume assert bus link message initial select from where
  extern topic network quote schema service rpc stream reserved params slot provides unsafe dyn par
`.trim().split(/\s+/));

const LITERAL_WORDS = new Set(["true", "false", "Some", "None", "Ok", "Err"]);

const UNIT = "(?:KiB|MiB|B|ms|us|ns|s|min|h|kHz|MHz|Hz|mV|V|mA|A|mW|W|degC|K|km|mm|m|rad|deg|bps|kbps|Mbps)";
const TOKEN = new RegExp(
  [
    "(\\/\\/[^\\n]*)", // 1 comment
    '((?:\\b[a-z][a-z0-9_]*)?"(?:[^"\\\\\\n]|\\\\.)*")', // 2 string, optionally tagged: url"..."
    "('(?:[^'\\\\\\n]|\\\\.)')", // 3 char
    "([@#][A-Za-z_]\\w*)", // 4 attribute or #macro
    `(\\b0x[0-9A-Fa-f_]+\\b|\\b0b[01_]+\\b|\\b\\d[\\d_]*(?:\\.\\d+)?(?:[ ]?${UNIT}\\b(?:\\/${UNIT}\\b)?)?)`, // 5 number (+unit)
    "(\\b[A-Za-z_]\\w*\\b)", // 6 identifier
    "([^\\s\\w])", // 7 punctuation
  ].join("|"),
  "g"
);

function aether(code) {
  let out = "";
  let last = 0;
  let m;
  TOKEN.lastIndex = 0;
  while ((m = TOKEN.exec(code))) {
    out += esc(code.slice(last, m.index));
    last = TOKEN.lastIndex;
    const [tok, comment, str, chr, attr, num, ident, punct] = m;
    if (comment) out += span(comment.startsWith("///") ? "c doc" : "c", comment);
    else if (str) {
      const q = str.indexOf('"');
      out += (q > 0 ? span("tl", str.slice(0, q)) : "") + span("s", str.slice(q));
    }
    else if (chr) out += span("s", chr);
    else if (attr) out += span(attr[0] === "#" ? "mac" : "at", attr);
    else if (num) out += span("n", num);
    else if (ident) {
      if (LITERAL_WORDS.has(ident)) out += span("lit", ident);
      else if (KEYWORDS.has(ident)) out += span("k", ident);
      else if (/^[A-Z]/.test(ident)) out += span("t", ident);
      else if (code[TOKEN.lastIndex] === "(") out += span("f", ident);
      else out += esc(ident);
    } else if (punct) out += /[=<>!+\-*/%&|?^~.:]/.test(punct) ? span("o", punct) : esc(punct);
    else out += esc(tok);
  }
  return out + esc(code.slice(last));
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

module.exports = { highlight };
