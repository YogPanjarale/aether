// The `conns` benchmark's server: accepts 100 connections on port 7313 and
// serves each in a goroutine, sending back whatever it's sent until the
// client closes it; exits when all 100 have closed.
package main

import (
	"net"
	"sync"
)

func main() {
	l, err := net.Listen("tcp", ":7313")
	if err != nil {
		panic(err)
	}
	var wg sync.WaitGroup
	for i := 0; i < 100; i++ {
		c, err := l.Accept()
		if err != nil {
			panic(err)
		}
		wg.Add(1)
		go func(c net.Conn) {
			defer wg.Done()
			buf := make([]byte, 4096)
			for {
				n, err := c.Read(buf)
				if n == 0 || err != nil {
					break
				}
				if _, err := c.Write(buf[:n]); err != nil {
					break
				}
			}
			c.Close()
		}(c)
	}
	l.Close()
	wg.Wait()
}
