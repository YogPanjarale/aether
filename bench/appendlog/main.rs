// Appends 20,000 records of 64 bytes to `appendlog.dat`, syncing the file
// to disk after every 100 (group commit), then prints the record count and
// the file's size. The file is removed first, so every run starts empty.
use std::fs::{self, OpenOptions};
use std::io::Write;

const RECORDS: u32 = 20000;
const BATCH: u32 = 100;

fn main() {
    let _ = fs::remove_file("appendlog.dat");
    let mut file = OpenOptions::new().create(true).append(true).open("appendlog.dat").unwrap();
    let mut record = [0u8; 64];
    let mut i = 0;
    while i < RECORDS {
        record[0] = (i & 255) as u8;
        record[1] = ((i >> 8) & 255) as u8;
        file.write_all(&record).unwrap();
        i += 1;
        if i % BATCH == 0 {
            file.sync_all().unwrap(); // fsync
        }
    }
    let size = file.metadata().unwrap().len();
    println!("{i} {size}");
}
