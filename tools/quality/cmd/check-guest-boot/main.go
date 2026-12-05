// check-guest-boot validates the serial output of a completed instrumented boot.
package main

import (
	"fmt"
	"os"

	"scarlett-rs/quality/internal/guestboot"
)

func main() {
	outcomes := os.Args[1:]
	if len(outcomes) == 0 {
		fmt.Fprintln(os.Stderr, "usage: check-guest-boot EXPECTED-OUTCOME [...] < serial.log")
		os.Exit(2)
	}
	if err := guestboot.Check(os.Stdin, outcomes, nil); err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
	for _, line := range outcomes {
		fmt.Println(line)
	}
	fmt.Println(guestboot.PowerDown)
}
