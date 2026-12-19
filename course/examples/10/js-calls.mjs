// Drives js-calls.ae from Node: provides `draw`, calls the exports.
import { readFile } from "node:fs/promises";
import { start, fahrenheit, mean } from "./build/js-calls.js";
const wasm = await readFile("build/js-calls.wasm");
const running = await start({
  wasm,
  output: (line) => console.log(line),
  js: { draw: (label, c) => console.log(`draw: ${label} ${c.toFixed(1)} °C`) },
});
console.log(`fahrenheit(100) = ${fahrenheit(100)}`);
console.log(`mean([19, 21, 22, 20], 4) = ${mean(new Int32Array([19, 21, 22, 20]), 4)}`);
try {
  mean(new Int32Array([]), 0);
} catch (e) {
  console.log(`mean of nothing threw ${e.name}: ${e.message}`);
}
setTimeout(() => { running.stop(); process.exit(0); }, 1200);
