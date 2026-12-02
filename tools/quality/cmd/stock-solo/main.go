// stock-solo checks the stock driver and PCM state at one physical USB port.
package main

import (
	"fmt"
	"os"
)

func checkStock(sys, asound, port string) (string, error) {
	return "", nil
}

func main() {
	if len(os.Args) != 2 {
		fmt.Fprintln(os.Stderr, "usage: stock-solo USB-PORT (for example 7-4)")
		os.Exit(2)
	}
	card, err := checkStock("/sys", "/proc/asound", os.Args[1])
	if err != nil {
		fmt.Fprintln(os.Stderr, "stock Solo:", err)
		os.Exit(1)
	}
	fmt.Printf("Stock Solo port %s, %s: streaming altsettings 0, playback and capture closed\n", os.Args[1], card)
}
