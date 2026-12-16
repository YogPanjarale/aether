// Appends 20,000 records of 64 bytes to `appendlog.dat`, syncing the file
// to disk after every 100 (group commit), then prints the record count and
// the file's size. The file is removed first, so every run starts empty.
const fs = require("fs");

const RECORDS = 20000;
const BATCH = 100;

fs.rmSync("appendlog.dat", { force: true });
const fd = fs.openSync("appendlog.dat", "a");
const record = Buffer.alloc(64);
let i = 0;
while (i < RECORDS) {
  record[0] = i & 255;
  record[1] = (i >> 8) & 255;
  fs.writeSync(fd, record);
  i++;
  if (i % BATCH === 0) fs.fsyncSync(fd);
}
const size = fs.fstatSync(fd).size;
fs.closeSync(fd);
console.log(`${i} ${size}`);
