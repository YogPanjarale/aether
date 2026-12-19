// Calls the exported checksum from Node.
import { readFile } from "node:fs/promises";
import { start, checksum } from "./build/ex1-checksum.js";
const wasm = await readFile("build/ex1-checksum.wasm");
const running = await start({ wasm, output: (line) => console.log(line) });
const bytes = new TextEncoder().encode("hello");
console.log(`checksum("hello") = ${checksum(bytes)}`);
console.log(`checksum([255, 255, 2]) = ${checksum(new Uint8Array([255, 255, 2]))}`);
running.stop();
