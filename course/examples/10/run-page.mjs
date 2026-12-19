// Runs a web-page program in Node, without a browser: loads the module
// `aether build` wrote, starts it, and stops it after some milliseconds.
//   node run-page.mjs build/clock.js 3500
import { readFile } from "node:fs/promises";
import { pathToFileURL } from "node:url";
const [loaderPath, ms] = process.argv.slice(2);
const loader = await import(pathToFileURL(loaderPath).href);
const wasm = await readFile(loaderPath.replace(/\.js$/, ".wasm"));
const t0 = Date.now();
const running = await loader.start({ wasm, output: (line) => console.log(line) });
setTimeout(() => { running.stop(); console.log(`(stopped after ${Date.now() - t0 >= Number(ms) ? ms : "?"} ms)`); process.exit(0); }, Number(ms));
