// The `echo` benchmark's server: accepts one connection on port 7311,
// sends back whatever it's sent until the client closes it, then exits.
package main

import "net"

func main() {
	l, err := net.Listen("tcp", ":7311")
	if err != nil {
		panic(err)
	}
	c, err := l.Accept()
	if err != nil {
		panic(err)
	}
	buf := make([]byte, 4096)
	for {
		n, err := c.Read(buf)
		if n > 0 {
			if _, werr := c.Write(buf[:n]); werr != nil {
				break
			}
		}
		if err != nil {
			break
		}
	}
	c.Close()
	l.Close()
}
