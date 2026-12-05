// Tests for src/diagnostics.js: run with `node --test tests/`.

"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const path = require("path");
const { parseOutput, toEditorDiagnostics, utf16Offset } = require("../src/diagnostics");

const sample = [
  '{"severity":"error","code":"E0111","message":"cannot find `totl` in this scope","file":"src/main.ae","labels":[{"line":3,"column":5,"width":4,"text":"not found","primary":true}],"notes":[],"help":["a similar name exists: `total`"]}',
  '{"severity":"error","code":"E0113","message":"the name `f` is defined more than once","file":"/abs/util.ae","labels":[{"line":1,"column":4,"width":1,"text":"first defined here","primary":false},{"line":2,"column":4,"width":1,"text":"defined again here","primary":true}],"notes":[],"help":[]}',
  '{"severity":"error","code":"E0001","message":"type checking is not implemented yet","file":"src/main.ae","labels":[],"notes":[],"help":[]}',
  "error: too many errors; stopping after 20",
  "",
].join("\n");

test("parseOutput separates JSON diagnostics from other lines", () => {
  const { diagnostics, other } = parseOutput(sample);
  assert.equal(diagnostics.length, 3);
  assert.deepEqual(other, ["error: too many errors; stopping after 20"]);
});

test("diagnostics are grouped by absolute file, and E0001 is hidden", () => {
  const { diagnostics } = parseOutput(sample);
  const byFile = toEditorDiagnostics(diagnostics, "/work");
  assert.deepEqual([...byFile.keys()], [path.resolve("/work/src/main.ae"), path.resolve("/abs/util.ae")]);
  const [main] = byFile.get(path.resolve("/work/src/main.ae"));
  assert.deepEqual(main.range, { line: 2, start: 4, end: 8 });
  assert.equal(main.message, "cannot find `totl` in this scope\nnot found\nhelp: a similar name exists: `total`");
  assert.equal(main.code, "E0111");
  assert.equal(main.severity, "error");
});

test("secondary labels become related information", () => {
  const { diagnostics } = parseOutput(sample);
  const [dup] = toEditorDiagnostics(diagnostics, "/work").get(path.resolve("/abs/util.ae"));
  assert.deepEqual(dup.range, { line: 1, start: 3, end: 4 });
  assert.deepEqual(dup.related, [
    { file: path.resolve("/abs/util.ae"), range: { line: 0, start: 3, end: 4 }, message: "first defined here" },
  ]);
});

test("columns count characters; ranges count UTF-16 units", () => {
  // `°` is one UTF-16 unit, `😀` is two.
  assert.equal(utf16Offset("a°b", 3), 2);
  assert.equal(utf16Offset("😀x", 2), 2);
  assert.equal(utf16Offset(undefined, 5), 4);
  // Past the end of the line, extra columns count one each.
  assert.equal(utf16Offset("ab", 5), 4);
  const d = {
    severity: "error",
    code: "E0111",
    message: "m",
    file: "f.ae",
    labels: [{ line: 1, column: 3, width: 2, text: "", primary: true }],
  };
  const [only] = toEditorDiagnostics([d], "/w", () => "😀 xy").get(path.resolve("/w/f.ae"));
  assert.deepEqual(only.range, { line: 0, start: 3, end: 5 });
  assert.equal(only.message, "m");
});
