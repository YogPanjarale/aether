// Runs a page in a headless Chromium for the tests, over the DevTools
// protocol, with no packages.
//
//   node browser.mjs <browser> <root> <page> <ms> <expression>
//
// Serves <root> over HTTP on a free port, opens <page> (a path under it),
// waits <ms>, then evaluates <expression> (which may be a promise) in the
// page and prints `result: <JSON>`. Console messages and uncaught
// exceptions are printed as they happen.

import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { extname, join, normalize } from "node:path";

const [browser, root, page, ms, expression] = process.argv.slice(2);
const sleep = (t) => new Promise((r) => setTimeout(r, t));
const types = {
  ".html": "text/html",
  ".css": "text/css",
  ".js": "text/javascript",
  ".mjs": "text/javascript",
  ".json": "application/json",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".wasm": "application/wasm",
};

const server = createServer((req, res) => {
  const path = normalize(decodeURIComponent(new URL(req.url, "http://x").pathname));
  let file = join(root, path);
  if (file.endsWith("/")) file += "index.html";
  try {
    const body = readFileSync(file);
    res.writeHead(200, { "content-type": types[extname(file)] ?? "application/octet-stream" });
    res.end(body);
  } catch {
    res.writeHead(404);
    res.end();
  }
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const url = `http://127.0.0.1:${server.address().port}${page}`;

// Port 0: the browser picks one and writes it to DevToolsActivePort.
const profile = mkdtempSync(join(tmpdir(), "aether-browser-"));
// `--headless` is for an ordinary Chrome; the headless shell always is.
const flags = ["--headless", "--no-sandbox", "--remote-debugging-port=0", `--user-data-dir=${profile}`];
const chrome = spawn(browser, [...flags, "about:blank"], {
  stdio: "ignore",
});
const done = (code) => {
  chrome.kill();
  server.close();
  setTimeout(() => {
    rmSync(profile, { recursive: true, force: true });
    process.exit(code);
  }, 200);
};
let port;
for (let i = 0; i < 100 && !port; i++) {
  try {
    port = readFileSync(join(profile, "DevToolsActivePort"), "utf8").split("\n")[0];
  } catch {
    await sleep(100);
  }
}
if (!port) {
  console.log("error: the browser didn't start");
  done(1);
}
let targets = [];
for (let i = 0; i < 50 && !targets.some((t) => t.type === "page"); i++) {
  try {
    targets = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
  } catch {
    await sleep(100);
  }
}
const ws = new WebSocket(targets.find((t) => t.type === "page").webSocketDebuggerUrl);
await new Promise((r) => ws.addEventListener("open", r));
let id = 0;
const waiting = new Map();
const send = (method, params = {}) =>
  new Promise((r) => {
    waiting.set(++id, r);
    ws.send(JSON.stringify({ id, method, params }));
  });
ws.addEventListener("message", (e) => {
  const m = JSON.parse(e.data);
  if (m.id && waiting.has(m.id)) {
    waiting.get(m.id)(m.result ?? { error: m.error });
    waiting.delete(m.id);
  }
  if (m.method === "Runtime.consoleAPICalled") {
    console.log(`console.${m.params.type}: ${m.params.args.map((a) => a.value ?? a.description).join(" ")}`);
  }
  if (m.method === "Runtime.exceptionThrown") {
    const d = m.params.exceptionDetails;
    console.log(`exception: ${d.exception?.description ?? d.text}`);
  }
});
await send("Runtime.enable");
await send("Emulation.setDeviceMetricsOverride", { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
await send("Page.navigate", { url });
// The time to wait counts from when the page has loaded: on a loaded machine
// that can take longer than `ms`, and `expression` needs the page's scripts.
const loaded = `location.href === ${JSON.stringify(url)} && document.readyState === "complete"`;
for (let i = 0; i < 300; i++) {
  const state = await send("Runtime.evaluate", { expression: loaded, returnByValue: true });
  if (state.result?.value === true) break;
  await sleep(50);
}
await sleep(Number(ms));
const r = await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
if (r.exceptionDetails) {
  console.log(`exception: ${r.exceptionDetails.exception?.description ?? r.exceptionDetails.text}`);
}
console.log(`result: ${JSON.stringify(r.result?.value)}`);
// AETHER_SCREENSHOT=<file.png>: also saves what the page shows, for a person
// to look at.
if (process.env.AETHER_SCREENSHOT) {
  const shot = await send("Page.captureScreenshot", { format: "png" });
  writeFileSync(process.env.AETHER_SCREENSHOT, Buffer.from(shot.data, "base64"));
}
done(0);
