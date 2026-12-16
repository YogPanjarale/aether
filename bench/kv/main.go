// The `kv` benchmark's server: a key-value store on port 7312 for one
// connection, with fixed-size binary requests (see `client.rs`), kept in
// a built-in map.
package main

import (
	"encoding/binary"
	"net"
)

func main() {
	l, err := net.Listen("tcp", ":7312")
	if err != nil {
		panic(err)
	}
	c, err := l.Accept()
	if err != nil {
		panic(err)
	}
	m := make(map[uint64]uint64)
	pending := make([]byte, 4096+16)
	out := make([]byte, 0, 2056)
	have := 0
	for {
		n, err := c.Read(pending[have : have+4096])
		if n == 0 || err != nil {
			break
		}
		have += n
		at := 0
		out = out[:0]
		for ; at+16 <= have; at += 16 {
			key := binary.LittleEndian.Uint64(pending[at:])
			value := binary.LittleEndian.Uint64(pending[at+8:])
			reply := m[key]
			if value != 0 {
				m[key] = value
			}
			out = binary.LittleEndian.AppendUint64(out, reply)
		}
		copy(pending, pending[at:have])
		have -= at
		if _, err := c.Write(out); err != nil {
			break
		}
	}
	c.Close()
	l.Close()
}
