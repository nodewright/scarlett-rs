// check-guest-boot validates the serial output of a completed instrumented boot.
package main

import (
	"bufio"
	"fmt"
	"io"
	"os"
	"strings"
)

const powerDown = "reboot: Power down"

func checkBoot(serial io.Reader, outcomes []string) error {
	found := make(map[string]bool)
	log := bufio.NewScanner(serial)
	for log.Scan() {
		found[strings.TrimSuffix(log.Text(), "\r")] = true
	}
	if err := log.Err(); err != nil {
		return err
	}
	for _, line := range outcomes {
		if !found[line] {
			return fmt.Errorf("missing guest outcome: %s", line)
		}
	}
	if !found[powerDown] {
		return fmt.Errorf("missing %s", powerDown)
	}
	if strings.HasPrefix(outcomes[0], "guest check:") &&
		(found["SCARLETT_NO_DEVICE_BOOT_OK"] || found["SCARLETT_STOCK_MODULE_ROUNDTRIP_OK"]) {
		return fmt.Errorf("guest accepted the negative control")
	}
	return nil
}

func main() {
	outcomes := os.Args[1:]
	if len(outcomes) == 0 {
		fmt.Fprintln(os.Stderr, "usage: check-guest-boot EXPECTED-OUTCOME [...] < serial.log")
		os.Exit(2)
	}
	if err := checkBoot(os.Stdin, outcomes); err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
	for _, line := range outcomes {
		fmt.Println(line)
	}
	fmt.Println(powerDown)
}
