// Runs `aether check` when an Aether file is opened or saved, and shows
// the errors as squiggles and in the Problems panel. Hover, go to
// definition, completion and the outline ask `aether query` about the
// text as it is in the editor.

"use strict";

const vscode = require("vscode");
const cp = require("child_process");
const fs = require("fs");
const os = require("os");
const path = require("path");
const { parseOutput, toEditorDiagnostics } = require("./diagnostics");

let collection;
let output;
let warnedMissing = false;
// Entry file -> the files its last check put diagnostics on.
const touched = new Map();
// Entry file -> number of the latest run, so stale results are dropped.
const runs = new Map();

function activate(context) {
  collection = vscode.languages.createDiagnosticCollection("aether");
  output = vscode.window.createOutputChannel("Aether");
  context.subscriptions.push(
    collection,
    output,
    vscode.workspace.onDidOpenTextDocument((doc) => maybeCheck(doc)),
    vscode.workspace.onDidSaveTextDocument((doc) => maybeCheck(doc)),
    vscode.workspace.onDidCloseTextDocument((doc) => {
      if (doc.languageId === "aether") clear(doc.uri.fsPath);
    }),
    vscode.languages.registerHoverProvider("aether", { provideHover: hover }),
    vscode.languages.registerDefinitionProvider("aether", { provideDefinition: definition }),
    vscode.languages.registerCompletionItemProvider("aether", { provideCompletionItems: complete }, "."),
    vscode.languages.registerDocumentSymbolProvider("aether", { provideDocumentSymbols: symbols }),
    vscode.languages.registerDocumentFormattingEditProvider("aether", { provideDocumentFormattingEdits: format }),
    vscode.commands.registerCommand("aether.checkFile", () => {
      const doc = vscode.window.activeTextEditor?.document;
      if (doc && doc.languageId === "aether") check(doc);
      else vscode.window.showInformationMessage("Aether: open an .ae file to check it.");
    }),
  );
  for (const doc of vscode.workspace.textDocuments) maybeCheck(doc);
}

function maybeCheck(doc) {
  if (doc.languageId !== "aether" || doc.uri.scheme !== "file") return;
  if (!vscode.workspace.getConfiguration("aether").get("checkOnSave", true)) return;
  check(doc);
}

function clear(entry) {
  for (const file of touched.get(entry) || []) collection.delete(vscode.Uri.file(file));
  touched.delete(entry);
}

function compilerPath() {
  let compiler = vscode.workspace.getConfiguration("aether").get("path", "aether") || "aether";
  // Allow `~/...`: `execFile` doesn't go through a shell, so expand it here.
  if (compiler === "~" || compiler.startsWith("~/")) compiler = path.join(os.homedir(), compiler.slice(1));
  return compiler;
}

// Asks `aether query <kind>` about `position`, giving it the editor's text,
// saved or not. Resolves to the parsed answer, or null.
function query(kind, doc, position, token) {
  if (doc.uri.scheme !== "file") return Promise.resolve(null);
  const text = doc.getText();
  // The compiler counts in bytes of UTF-8.
  const offset = Buffer.byteLength(text.slice(0, doc.offsetAt(position)), "utf8");
  return run(["query", kind, doc.uri.fsPath, String(offset), "--stdin"], doc, token);
}

// Runs the compiler with `args`, giving it the editor's text on standard
// input. Resolves to the parsed JSON it prints, or null.
// Runs the compiler on the editor's text, given on stdin: its answer as JSON
// (or as text with `json` false), or null if it fails.
function run(args, doc, token, json = true) {
  const text = doc.getText();
  const file = doc.uri.fsPath;
  return new Promise((resolve) => {
    const child = cp.execFile(
      compilerPath(),
      args,
      { cwd: path.dirname(file), maxBuffer: 4 * 1024 * 1024, timeout: 10000 },
      (error, stdout) => {
        if (error) return resolve(null);
        if (!json) return resolve(stdout);
        try {
          resolve(JSON.parse(stdout));
        } catch {
          resolve(null);
        }
      },
    );
    token?.onCancellationRequested(() => child.kill());
    child.stdin.end(text);
  });
}

function toRange(r) {
  return new vscode.Range(r.start[0] - 1, r.start[1] - 1, r.end[0] - 1, r.end[1] - 1);
}

// Format Document: `aether fmt --stdin`. A file with syntax errors is left
// as it is.
async function format(doc, _options, token) {
  if (doc.uri.scheme !== "file") return [];
  const text = doc.getText();
  const out = await run(["fmt", "--stdin"], doc, token, false);
  if (out === null || out === text) return [];
  const lines = text.split("\n");
  const all = new vscode.Range(0, 0, lines.length - 1, lines[lines.length - 1].length);
  return [vscode.TextEdit.replace(all, out)];
}

async function hover(doc, position, token) {
  const answer = await query("hover", doc, position, token);
  if (!answer) return null;
  return new vscode.Hover(new vscode.MarkdownString(answer.contents), toRange(answer.range));
}

async function definition(doc, position, token) {
  const answer = await query("definition", doc, position, token);
  if (!answer) return null;
  const file = path.isAbsolute(answer.file) ? answer.file : path.join(path.dirname(doc.uri.fsPath), answer.file);
  return new vscode.Location(vscode.Uri.file(file), toRange(answer.range));
}

// `aether query complete` kinds, as VS Code's.
const KINDS = {
  field: "Field",
  method: "Method",
  function: "Function",
  variable: "Variable",
  constant: "Constant",
  struct: "Struct",
  enum: "Enum",
  enumMember: "EnumMember",
  interface: "Interface",
  module: "Module",
  keyword: "Keyword",
  typeParameter: "TypeParameter",
  value: "Value",
};

async function complete(doc, position, token) {
  const answer = await query("complete", doc, position, token);
  if (!Array.isArray(answer)) return [];
  return answer.map((c) => {
    const item = new vscode.CompletionItem(c.label, vscode.CompletionItemKind[KINDS[c.kind] || "Text"]);
    if (c.detail) item.detail = c.detail;
    if (c.docs) item.documentation = new vscode.MarkdownString(c.docs);
    // Locals first, then items, built-ins and keywords, each by name.
    item.sortText = `${c.group}${c.label}`;
    return item;
  });
}

// `aether query symbols` kinds, as VS Code's.
const SYMBOL_KINDS = {
  function: "Function",
  method: "Method",
  struct: "Struct",
  field: "Field",
  enum: "Enum",
  variant: "EnumMember",
  constant: "Constant",
  type: "Class",
  trait: "Interface",
  extend: "Namespace",
  system: "Module",
  task: "Event",
  channel: "Variable",
  pool: "Variable",
  heap: "Variable",
  executor: "Object",
  device: "Class",
  register: "Property",
  board: "Module",
  peripheral: "Property",
  packet: "Struct",
};

function toSymbol(s) {
  const kind = vscode.SymbolKind[SYMBOL_KINDS[s.kind] || "Variable"];
  const symbol = new vscode.DocumentSymbol(s.name, s.detail, kind, toRange(s.range), toRange(s.selection));
  symbol.children = s.children.map(toSymbol);
  return symbol;
}

// The outline: the file's items, a system's members and tasks, a struct's
// fields, an `extend` block's methods.
async function symbols(doc, token) {
  if (doc.uri.scheme !== "file") return [];
  const answer = await run(["query", "symbols", doc.uri.fsPath, "--stdin"], doc, token);
  return Array.isArray(answer) ? answer.map(toSymbol) : [];
}

function check(doc) {
  const entry = doc.uri.fsPath;
  const compiler = compilerPath();
  const cwd = path.dirname(entry);
  const run = (runs.get(entry) || 0) + 1;
  runs.set(entry, run);

  cp.execFile(
    compiler,
    ["check", "--message-format", "json", entry],
    { cwd, maxBuffer: 16 * 1024 * 1024 },
    (error, stdout, stderr) => {
      if (runs.get(entry) !== run) return; // a newer check started
      if (error && error.code === "ENOENT") {
        if (!warnedMissing) {
          warnedMissing = true;
          vscode.window.showWarningMessage(
            `Aether: can't run the compiler \`${compiler}\`. Set \`aether.path\` to the \`aether\` binary.`,
          );
        }
        return;
      }
      const { diagnostics, other } = parseOutput(stdout);
      const extra = other.join("\n") + (stderr || "");
      if (extra.trim()) output.appendLine(extra.trim());
      show(entry, cwd, diagnostics);
    },
  );
}

function lineReader() {
  const cache = new Map();
  return (file, line) => {
    if (!cache.has(file)) {
      const open = vscode.workspace.textDocuments.find((d) => d.uri.fsPath === file);
      let lines;
      if (open) lines = open.getText().split(/\r?\n/);
      else {
        try {
          lines = fs.readFileSync(file, "utf8").split(/\r?\n/);
        } catch {
          lines = [];
        }
      }
      cache.set(file, lines);
    }
    return cache.get(file)[line - 1];
  };
}

function show(entry, cwd, diagnostics) {
  clear(entry);
  const byFile = toEditorDiagnostics(diagnostics, cwd, lineReader());
  for (const [file, list] of byFile) {
    const uri = vscode.Uri.file(file);
    const items = list.map((d) => {
      const range = new vscode.Range(d.range.line, d.range.start, d.range.line, d.range.end);
      const severity =
        d.severity === "warning" ? vscode.DiagnosticSeverity.Warning : vscode.DiagnosticSeverity.Error;
      const diag = new vscode.Diagnostic(range, d.message, severity);
      diag.source = "aether";
      if (d.code) diag.code = d.code;
      diag.relatedInformation = d.related.map(
        (r) =>
          new vscode.DiagnosticRelatedInformation(
            new vscode.Location(
              vscode.Uri.file(r.file),
              new vscode.Range(r.range.line, r.range.start, r.range.line, r.range.end),
            ),
            r.message,
          ),
      );
      return diag;
    });
    collection.set(uri, items);
  }
  touched.set(entry, [...byFile.keys()]);
}

function deactivate() {}

module.exports = { activate, deactivate };
