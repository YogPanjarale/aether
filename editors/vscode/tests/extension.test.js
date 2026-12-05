// Runs src/extension.js against a stand-in for the `vscode` module and a
// fake compiler, to check the glue between them: run on save, show the
// diagnostics, clear old ones, warn once when the compiler is missing.

"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const Module = require("module");
const fs = require("fs");
const os = require("os");
const path = require("path");

const dir = fs.mkdtempSync(path.join(os.tmpdir(), "aether-ext-"));
const main = path.join(dir, "main.ae");
fs.writeFileSync(main, "fn f() {\n    totl\n}\n");
// A fake `aether` that reports one error while `FAIL` exists, and E0001 otherwise.
const fake = path.join(dir, "fake-aether.js");
fs.writeFileSync(
  fake,
  `#!/usr/bin/env node
const fs = require("fs");
const file = process.argv[process.argv.length - 1];
if (fs.existsSync(${JSON.stringify(path.join(dir, "FAIL"))}))
  console.log(JSON.stringify({severity:"error",code:"E0111",message:"cannot find \`totl\` in this scope",file,labels:[{line:2,column:5,width:4,text:"not found",primary:true}],notes:[],help:[]}));
else
  console.log(JSON.stringify({severity:"error",code:"E0001",message:"type checking is not implemented yet",file,labels:[],notes:[],help:[]}));
process.exit(1);
`,
);
fs.chmodSync(fake, 0o755);

// ---- a minimal `vscode` ------------------------------------------------------
const state = { sets: new Map(), warnings: [], handlers: {}, config: { path: fake, checkOnSave: true } };
class Range {
  constructor(l1, c1, l2, c2) {
    Object.assign(this, { l1, c1, l2, c2 });
  }
}
const vscode = {
  Range,
  Location: class {},
  DiagnosticRelatedInformation: class {},
  DiagnosticSeverity: { Error: 0, Warning: 1 },
  Diagnostic: class {
    constructor(range, message, severity) {
      Object.assign(this, { range, message, severity });
    }
  },
  Uri: { file: (p) => ({ fsPath: p, scheme: "file", toString: () => p }) },
  languages: {
    createDiagnosticCollection: () => ({
      set: (uri, items) => state.sets.set(uri.fsPath, items),
      delete: (uri) => state.sets.delete(uri.fsPath),
      dispose() {},
    }),
  },
  window: {
    createOutputChannel: () => ({ appendLine() {}, dispose() {} }),
    showWarningMessage: (m) => state.warnings.push(m),
    showInformationMessage() {},
  },
  workspace: {
    textDocuments: [],
    getConfiguration: () => ({ get: (k, d) => (k in state.config ? state.config[k] : d) }),
    onDidOpenTextDocument: (f) => (state.handlers.open = f),
    onDidSaveTextDocument: (f) => (state.handlers.save = f),
    onDidCloseTextDocument: (f) => (state.handlers.close = f),
  },
  commands: { registerCommand: () => ({}) },
};
const resolve = Module._resolveFilename;
Module._resolveFilename = function (request, ...rest) {
  return request === "vscode" ? "vscode" : resolve.call(this, request, ...rest);
};
require.cache.vscode = { id: "vscode", filename: "vscode", loaded: true, exports: vscode };

const ext = require("../src/extension");
ext.activate({ subscriptions: [] });
const doc = { languageId: "aether", uri: vscode.Uri.file(main), getText: () => fs.readFileSync(main, "utf8") };

const settle = () => new Promise((r) => setTimeout(r, 400));

test("an error appears on save and disappears when fixed", async () => {
  fs.writeFileSync(path.join(dir, "FAIL"), "");
  state.handlers.save(doc);
  await settle();
  const items = state.sets.get(main);
  assert.equal(items.length, 1);
  assert.equal(items[0].message, "cannot find `totl` in this scope\nnot found");
  assert.deepEqual([items[0].range.l1, items[0].range.c1, items[0].range.c2], [1, 4, 8]);
  assert.equal(items[0].code, "E0111");

  fs.rmSync(path.join(dir, "FAIL"));
  state.handlers.save(doc);
  await settle();
  assert.equal(state.sets.has(main), false, "E0001 alone shows nothing");
});

test("a missing compiler gives one warning", async () => {
  state.config.path = path.join(dir, "no-such-aether");
  state.handlers.save(doc);
  state.handlers.save(doc);
  await settle();
  assert.equal(state.warnings.length, 1);
  assert.match(state.warnings[0], /aether\.path/);
  state.config.path = fake;
});

test("other languages are ignored", async () => {
  state.sets.clear();
  state.handlers.save({ ...doc, languageId: "markdown" });
  await settle();
  assert.equal(state.sets.size, 0);
});
