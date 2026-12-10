// Records the satellite demo's housekeeping packets for the dashboard's
// replay: runs `aether sim --bridge` on examples/obc with the eclipse
// script and saves each packet, as sent, with its time.
//
//   node record.mjs            (AETHER names the compiler if it isn't on PATH)
//
// Writes eclipse.json beside this file: [[milliseconds, [bytes]], ...].

import { spawn } from "node:child_process";
import { writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const here = (p) => fileURLToPath(new URL(p, import.meta.url));
const port = 47990;
const sim = spawn(process.env.AETHER ?? "aether", ["sim", "--for", "11s", "--bridge", String(port), "--script", "test/eclipse.sim"], {
  cwd: here("../../../examples/obc"),
  stdio: ["ignore", "ignore", "inherit"],
});
const packets = [];
let t0;
const connect = () => {
  const w = new WebSocket(`ws://127.0.0.1:${port}/`);
  w.binaryType = "arraybuffer";
  w.onmessage = (e) => {
    t0 ??= Date.now();
    packets.push([Date.now() - t0, [...new Uint8Array(e.data)]]);
  };
  w.onerror = () => setTimeout(connect, 100);
};
setTimeout(connect, 200);
sim.on("exit", (code) => {
  if (code !== 0 || packets.length === 0) {
    console.error(`the simulator exited with ${code} after ${packets.length} packets`);
    process.exit(1);
  }
  writeFileSync(here("./eclipse.json"), "[\n" + packets.map((p) => "  " + JSON.stringify(p)).join(",\n") + "\n]\n");
  console.log(`recorded ${packets.length} packets`);
});
