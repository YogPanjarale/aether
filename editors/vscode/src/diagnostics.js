// Turns `aether check --message-format json` output into editor
// diagnostics. Plain JavaScript with no VS Code imports, so it can be
// tested with `node --test`.

"use strict";

const path = require("path");

// Codes that aren't about the user's code ("not implemented yet").
const HIDDEN_CODES = new Set(["E0001"]);

/** Parses JSON lines. Lines that aren't JSON objects are returned in `other`. */
function parseOutput(stdout) {
  const diagnostics = [];
  const other = [];
  for (const line of stdout.split(/\r?\n/)) {
    if (!line.trim()) continue;
    try {
      const value = JSON.parse(line);
      if (value && typeof value === "object" && "message" in value) diagnostics.push(value);
      else other.push(line);
    } catch {
      other.push(line);
    }
  }
  return { diagnostics, other };
}

/**
 * Converts a 1-based character column into a 0-based UTF-16 offset in
 * `lineText`. The compiler counts characters; VS Code counts UTF-16 units,
 * which differ for characters outside the Basic Multilingual Plane.
 */
function utf16Offset(lineText, column) {
  if (lineText === undefined) return column - 1;
  let offset = 0;
  let chars = 0;
  for (const ch of lineText) {
    if (chars === column - 1) break;
    offset += ch.length;
    chars += 1;
  }
  return offset + Math.max(0, column - 1 - chars);
}

function labelRange(label, lineText) {
  const text = lineText(label.line);
  const start = utf16Offset(text, label.column);
  const end = utf16Offset(text, label.column + Math.max(1, label.width));
  return { line: label.line - 1, start, end };
}

/**
 * Groups diagnostics by absolute file path.
 *
 * - `cwd`: the directory the compiler ran in, for relative file names.
 * - `lineText(file, line)`: the text of a 1-based line, or undefined.
 *
 * Returns a Map from path to a list of
 * `{ range, message, severity, code, related: [{ file, range, message }] }`,
 * where a range is `{ line, start, end }`, 0-based.
 */
function toEditorDiagnostics(diagnostics, cwd, lineText = () => undefined) {
  const byFile = new Map();
  for (const d of diagnostics) {
    if (HIDDEN_CODES.has(d.code) || !d.file) continue;
    const primary = (d.labels || []).find((l) => l.primary);
    if (!primary) continue;
    const file = path.resolve(cwd, d.file);
    const lines = (n) => lineText(file, n);

    let message = d.message;
    if (primary.text) message += `\n${primary.text}`;
    for (const note of d.notes || []) message += `\nnote: ${note}`;
    for (const help of d.help || []) message += `\nhelp: ${help}`;

    const related = (d.labels || [])
      .filter((l) => !l.primary)
      .map((l) => ({ file, range: labelRange(l, lines), message: l.text || d.message }));

    if (!byFile.has(file)) byFile.set(file, []);
    byFile.get(file).push({
      range: labelRange(primary, lines),
      message,
      severity: d.severity === "warning" ? "warning" : "error",
      code: d.code || undefined,
      related,
    });
  }
  return byFile;
}

module.exports = { parseOutput, toEditorDiagnostics, utf16Offset };
