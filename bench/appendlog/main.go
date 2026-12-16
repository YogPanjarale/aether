// Appends 20,000 records of 64 bytes to `appendlog.dat`, syncing the file
// to disk after every 100 (group commit), then prints the record count and
// the file's size. The file is removed first, so every run starts empty.
package main

import (
	"fmt"
	"os"
)

const records = 20000
const batch = 100

func main() {
	os.Remove("appendlog.dat")
	f, err := os.OpenFile("appendlog.dat", os.O_WRONLY|os.O_CREATE|os.O_APPEND, 0644)
	if err != nil {
		panic(err)
	}
	record := make([]byte, 64)
	i := 0
	for i < records {
		record[0] = byte(i & 255)
		record[1] = byte((i >> 8) & 255)
		if _, err := f.Write(record); err != nil {
			panic(err)
		}
		i++
		if i%batch == 0 {
			if err := f.Sync(); err != nil { // fsync
				panic(err)
			}
		}
	}
	st, _ := f.Stat()
	f.Close()
	fmt.Println(i, st.Size())
}
