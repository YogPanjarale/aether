// Runs `aether check` when an Aether file is opened or saved, and shows
// the errors as squiggles and in the Problems panel.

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

function check(doc) {
  const entry = doc.uri.fsPath;
  let compiler = vscode.workspace.getConfiguration("aether").get("path", "aether") || "aether";
  // Allow `~/...`: `execFile` doesn't go through a shell, so expand it here.
  if (compiler === "~" || compiler.startsWith("~/")) compiler = path.join(os.homedir(), compiler.slice(1));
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
