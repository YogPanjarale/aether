// Runs src/extension.js against a stand-in for the `vscode` module and a
// fake compiler, to check the glue between them: run on save, show the
// diagnostics, clear old ones, warn once when the compiler is missing, and
// ask `aether query` for hovers, definitions, completion and the outline
// with the editor's text, and `aether fmt` for Format Document.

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
if (process.argv[2] === "fmt") {
  // Upper case stands for the layout; a broken file fails.
  const text = fs.readFileSync(0, "utf8");
  if (text.includes("BROKEN")) process.exit(1);
  process.stdout.write(text.toUpperCase());
  process.exit(0);
}
if (process.argv[2] === "query") {
  // Echo what was asked: the kind, the byte offset and the text on stdin.
  const [kind, file, offset] = process.argv.slice(3, 6);
  const text = fs.readFileSync(0, "utf8");
  const range = { start: [1, 2], end: [1, 5] };
  if (kind === "hover") console.log(JSON.stringify({ contents: offset + ":" + text, range }));
  else if (kind === "symbols") {
    // No offset: \`--stdin\` follows the file.
    const field = { name: "raw", kind: "field", detail: "Int32", range, selection: range, children: [] };
    const task = { name: "sample", kind: "task", detail: offset + " " + text.length, range, selection: range, children: [] };
    console.log(
      JSON.stringify([
        { name: "Reading", kind: "struct", detail: "", range, selection: range, children: [field] },
        { name: "Obc", kind: "system", detail: "", range, selection: range, children: [task] },
      ]),
    );
  }
  else if (kind === "complete")
    console.log(
      JSON.stringify([
        { label: "raw", kind: "field", detail: "Int32", docs: "The reading.", group: 0 },
        { label: "every", kind: "keyword", detail: "", docs: "", group: 3 },
      ]),
    );
  else console.log(JSON.stringify({ file: "other.ae", range }));
  process.exit(0);
}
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
  Location: class {
    constructor(uri, range) {
      Object.assign(this, { uri, range });
    }
  },
  Hover: class {
    constructor(contents, range) {
      Object.assign(this, { contents, range });
    }
  },
  CompletionItem: class {
    constructor(label, kind) {
      Object.assign(this, { label, kind });
    }
  },
  CompletionItemKind: { Field: 5, Keyword: 14, Text: 1 },
  DocumentSymbol: class {
    constructor(name, detail, kind, range, selection) {
      Object.assign(this, { name, detail, kind, range, selection, children: [] });
    }
  },
  TextEdit: { replace: (range, text) => ({ range, text }) },
  SymbolKind: { Module: 1, Struct: 22, Field: 7, Event: 23, Variable: 12 },
  MarkdownString: class {
    constructor(value) {
      this.value = value;
    }
  },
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
    registerHoverProvider: (_, p) => (state.hover = p),
    registerDefinitionProvider: (_, p) => (state.definition = p),
    registerCompletionItemProvider: (_, p, ...triggers) => {
      state.completion = p;
      state.triggers = triggers;
    },
    registerDocumentSymbolProvider: (_, p) => (state.symbols = p),
    registerDocumentFormattingEditProvider: (_, p) => (state.format = p),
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

test("hover sends the unsaved text and a byte offset", async () => {
  // `é` is two bytes in UTF-8: character 3 of `é = 1` is byte 4.
  const text = "é = 1\n";
  const unsaved = { ...doc, getText: () => text, offsetAt: (p) => p.character };
  const h = await state.hover.provideHover(unsaved, { line: 0, character: 3 });
  assert.equal(h.contents.value, "4:" + text);
  assert.deepEqual([h.range.l1, h.range.c1, h.range.l2, h.range.c2], [0, 1, 0, 4]);
});

test("definition opens the file next to the one being edited", async () => {
  const d = { ...doc, offsetAt: () => 0 };
  const loc = await state.definition.provideDefinition(d, { line: 0, character: 0 });
  assert.equal(loc.uri.fsPath, path.join(dir, "other.ae"));
  assert.deepEqual([loc.range.l1, loc.range.c1], [0, 1]);
});

test("completion turns the compiler's list into items, triggered by a dot", async () => {
  assert.deepEqual(state.triggers, ["."]);
  const d = { ...doc, offsetAt: () => 0 };
  const items = await state.completion.provideCompletionItems(d, { line: 0, character: 0 });
  assert.deepEqual(
    items.map((i) => [i.label, i.kind, i.detail, i.documentation && i.documentation.value, i.sortText]),
    [
      ["raw", 5, "Int32", "The reading.", "0raw"],
      ["every", 14, undefined, undefined, "3every"],
    ],
  );
});

test("the outline turns the compiler's tree into symbols", async () => {
  const symbols = await state.symbols.provideDocumentSymbols(doc);
  const show = (s) => [s.name, s.kind, s.detail, s.children.map(show)];
  assert.deepEqual(symbols.map(show), [
    ["Reading", 22, "", [["raw", 7, "Int32", []]]],
    ["Obc", 1, "", [["sample", 23, `--stdin ${fs.readFileSync(main, "utf8").length}`, []]]],
  ]);
});

test("Format Document replaces the text with the compiler's layout", async () => {
  const text = fs.readFileSync(main, "utf8");
  const edits = await state.format.provideDocumentFormattingEdits(doc);
  assert.equal(edits.length, 1);
  assert.equal(edits[0].text, text.toUpperCase());
  const lines = text.split("\n");
  assert.deepEqual(edits[0].range, new Range(0, 0, lines.length - 1, lines[lines.length - 1].length));

  const broken = { ...doc, getText: () => "fn BROKEN(" };
  assert.deepEqual(await state.format.provideDocumentFormattingEdits(broken), []);
});
