// Provides `show` on globalThis, where the loader looks for it.
import { readFile } from "node:fs/promises";
import { start } from "./build/ex2-quantity.js";
globalThis.show = (mv) => console.log(`show: ${mv.toFixed(1)} mV`);
const wasm = await readFile("build/ex2-quantity.wasm");
const running = await start({ wasm });
setTimeout(() => { running.stop(); process.exit(0); }, 1500);
